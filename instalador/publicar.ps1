#Requires -Version 5.1
<#
.SYNOPSIS
  Testa, compila, gera o MSI e publica a release do FrameTune.

.DESCRIPTION
  Rode na main, com a árvore limpa e igual a origin/main, depois de subir a versão no
  Cargo.toml e escrever a seção dela no CHANGELOG.md. Requisitos: os do build-msi.ps1,
  o git e o gh autenticado com permissão de escrita no repositório.

  A release leva três arquivos: nv-tuner-X.Y.Z-x64.msi (o que o atualizador baixa),
  FrameTune-X.Y.Z-x64.msi (mesmos bytes, para quem baixa pela página) e
  atualizacao.json. Ela nasce como rascunho e só vira Latest com os três anexados.

.PARAMETER SemPublicar
  Faz tudo menos publicar; as conferências de git e GitHub viram avisos.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File instalador\publicar.ps1
#>
[CmdletBinding()]
param([switch]$SemPublicar)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$Repo = 'luansilvadb/frametune'   # o mesmo de URL_REPOSITORIO no app
$Raiz = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Raiz 'target\dist'

function Invoke-Nativo {
    param([string]$Exe, [string[]]$Argumentos)
    & $Exe @Argumentos
    if ($LASTEXITCODE -ne 0) {
        throw "Falhou (código $LASTEXITCODE): $Exe $($Argumentos -join ' ')"
    }
}

# Conferência de git ou GitHub: impede a publicação; com -SemPublicar, só avisa.
function Confirm-Publicavel {
    param([string]$Falha, [scriptblock]$Teste)
    try { if (& $Teste) { return } }
    catch { $Falha = "$Falha ($_)" }
    if (-not $SemPublicar) { throw $Falha }
    Write-Warning $Falha
}

function Add-Tempo {
    param([string]$Etapa)
    $tempos[$Etapa] = $relogio.Elapsed.TotalSeconds
    $relogio.Restart()
}

$tempos = [ordered]@{}
$total = [System.Diagnostics.Stopwatch]::StartNew()
$relogio = [System.Diagnostics.Stopwatch]::StartNew()

Push-Location $Raiz
try {
    Write-Host '==> Conferências'
    $toml = Get-Content -Raw -Encoding UTF8 'Cargo.toml'
    $m = [regex]::Match($toml, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"(\d+\.\d+\.\d+)"')
    if (-not $m.Success) { throw 'Versão X.Y.Z não encontrada em [workspace.package] do Cargo.toml.' }
    $versao = $m.Groups[1].Value
    $tag = "v$versao"
    $sha = Invoke-Nativo git @('rev-parse', 'HEAD')

    Confirm-Publicavel 'O branch atual não é a main.' {
        (Invoke-Nativo git @('branch', '--show-current')) -eq 'main'
    }
    Confirm-Publicavel 'Há alterações sem commit.' {
        -not (Invoke-Nativo git @('status', '--porcelain'))
    }
    Confirm-Publicavel 'HEAD é diferente de origin/main.' {
        Invoke-Nativo git @('fetch', '--quiet', 'origin', 'main') | Out-Null
        $sha -eq (Invoke-Nativo git @('rev-parse', 'origin/main'))
    }
    Confirm-Publicavel "A versão $versao não é maior que a da release Latest." {
        $latest = Invoke-Nativo gh @('release', 'view', '--repo', $Repo, '--json', 'tagName', '--jq', '.tagName')
        [version]$versao -gt [version]($latest -replace '^v', '')
    }
    Confirm-Publicavel "A tag $tag já existe no remoto." {
        -not (Invoke-Nativo git @('ls-remote', '--tags', 'origin', "refs/tags/$tag"))
    }
    # Rascunho não cria tag: sem isto, sobraria mais de uma release com a mesma.
    Confirm-Publicavel "Já existe uma release $tag (talvez um rascunho)." {
        @(Invoke-Nativo gh @('release', 'list', '--repo', $Repo, '--limit', '100', '--json', 'tagName', '--jq', '.[].tagName')) -notcontains $tag
    }

    # Falha aqui, antes de compilar, se o CHANGELOG não tiver a seção da versão.
    $notas = Join-Path ([System.IO.Path]::GetTempPath()) "frametune-notas-$tag.md"
    $titulo = & '.\.github\scripts\notas-release.ps1' -Tag $tag -Repo $Repo -Saida $notas
    Write-Host "$titulo; notas em $notas"
    Add-Tempo 'Conferências'

    Write-Host '==> cargo test'
    Invoke-Nativo cargo @('test', '--workspace', '--locked')
    Add-Tempo 'Testes'

    Write-Host '==> cargo build --release'
    $flagsAnteriores = $env:CARGO_ENCODED_RUSTFLAGS
    try {
        # O executável não pode levar o nome do usuário do Windows. O separador é 0x1f
        # porque os caminhos podem ter espaços; entre regras que casam, vale a última.
        $env:CARGO_ENCODED_RUSTFLAGS = @(
            "--remap-path-prefix=$env:USERPROFILE=~"
            "--remap-path-prefix=$Raiz=."
        ) -join [char]0x1f
        Invoke-Nativo cargo @('build', '--release', '--locked', '-p', 'nv-tuner')
    }
    finally { $env:CARGO_ENCODED_RUSTFLAGS = $flagsAnteriores }

    # Latin-1 leva cada byte a um caractere, então a busca vale para qualquer posição.
    $latin1 = [System.Text.Encoding]::GetEncoding(28591)
    $exe = $latin1.GetString([System.IO.File]::ReadAllBytes((Join-Path $Raiz 'target\release\nv-tuner.exe')))
    $usuario = Split-Path -Leaf $env:USERPROFILE
    foreach ($codificacao in [System.Text.Encoding]::UTF8, [System.Text.Encoding]::Unicode) {
        $procurado = $latin1.GetString($codificacao.GetBytes("\Users\$usuario"))
        if ($exe.IndexOf($procurado, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw "O nv-tuner.exe contém '\Users\$usuario' ($($codificacao.WebName)); nada é empacotado."
        }
    }
    Add-Tempo 'Compilação'

    & (Join-Path $PSScriptRoot 'build-msi.ps1') -SemCompilar
    Add-Tempo 'MSI'

    Write-Host '==> atualizacao.json e cópia do MSI'
    $msi = Join-Path $Dist "nv-tuner-$versao-x64.msi"
    $copia = Join-Path $Dist "FrameTune-$versao-x64.msi"
    $json = Join-Path $Dist 'atualizacao.json'
    Invoke-Nativo cargo @('run', '--locked', '--quiet', '-p', 'nvt-atualizacao', '--example', 'manifesto', '--', $msi, $versao)
    Copy-Item -LiteralPath $msi -Destination $copia -Force
    Add-Tempo 'Manifesto e cópia'

    if ($SemPublicar) {
        Write-Host "Nada foi publicado (-SemPublicar). Arquivos em ${Dist}:"
        $msi, $copia, $json | ForEach-Object { Write-Host "  $(Split-Path -Leaf $_)" }
    }
    else {
        Write-Host "==> Publicação de $tag"
        try {
            Invoke-Nativo gh @('release', 'create', $tag, $msi, $copia, $json, '--repo', $Repo,
                '--draft', '--target', $sha, '--title', $titulo, '--notes-file', $notas)
            Invoke-Nativo gh @('release', 'edit', $tag, '--repo', $Repo, '--draft=false', '--latest')
        }
        catch {
            throw ("$_`nConfira https://github.com/$Repo/releases. Se sobrou um rascunho (Draft) $tag, " +
                "apague-o antes de tentar de novo: gh release delete $tag --repo $Repo --yes")
        }
        Add-Tempo 'Publicação'
    }
}
finally { Pop-Location }

Write-Host ''
foreach ($t in $tempos.GetEnumerator()) { Write-Host ('{0,-18} {1,7:N1} s' -f $t.Key, $t.Value) }
Write-Host ('{0,-18} {1,7:N1} s' -f 'Total', $total.Elapsed.TotalSeconds)
