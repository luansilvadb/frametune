# Monta título e notas de uma release: template + seção "## [X.Y.Z]" do CHANGELOG.md.
# Usado pelo release.yml e para regenerar releases já publicadas.
# Escreve as notas em -Saida e imprime o título na saída padrão.
param(
  [Parameter(Mandatory)] [string] $Tag,
  [Parameter(Mandatory)] [string] $Repo,
  [Parameter(Mandatory)] [string] $MsiNome,
  [Parameter(Mandatory)] [string] $Sha256,
  [Parameter(Mandatory)] [string] $Saida
)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$versao = $Tag -replace '^v', ''

# Seção da versão: do cabeçalho até o próximo "## " ou as referências de link.
$linhas = @(Get-Content -Encoding UTF8 (Join-Path $raiz 'CHANGELOG.md'))
$cab = '^## \[' + [regex]::Escape($versao) + '\]'
$ini = -1
for ($i = 0; $i -lt $linhas.Count; $i++) { if ($linhas[$i] -match $cab) { $ini = $i; break } }
if ($ini -lt 0) { throw "CHANGELOG.md não tem a seção '## [$versao]'. Adicione as novidades da versão antes de criar a tag $Tag." }
$secao = New-Object System.Collections.Generic.List[string]
for ($i = $ini + 1; $i -lt $linhas.Count; $i++) {
  if ($linhas[$i] -match '^## ' -or $linhas[$i] -match '^\[[^\]]+\]:\s') { break }
  $secao.Add($linhas[$i])
}
while ($secao.Count -gt 0 -and $secao[0].Trim() -eq '') { $secao.RemoveAt(0) }
while ($secao.Count -gt 0 -and $secao[$secao.Count - 1].Trim() -eq '') { $secao.RemoveAt($secao.Count - 1) }

# Resumo opcional: primeira linha da seção em itálico (*Texto*) vira subtítulo do título.
$resumo = ''
if ($secao.Count -gt 0 -and $secao[0] -match '^\*([^*].*[^*])\*$') {
  $resumo = $Matches[1].Trim().TrimEnd('.')
  $secao.RemoveAt(0)
  while ($secao.Count -gt 0 -and $secao[0].Trim() -eq '') { $secao.RemoveAt(0) }
}
if ($secao.Count -eq 0) { throw "A seção '## [$versao]' do CHANGELOG.md está vazia." }
# Subtítulos do Keep a Changelog descem um nível, abaixo de "## Novidades".
$novidades = ($secao | ForEach-Object { $_ -replace '^### ', '#### ' }) -join "`n"

# Tag anterior: a maior versão abaixo da atual.
$tags = @(git -C $raiz tag --list 'v*' --sort=-v:refname)
$pos = [array]::IndexOf($tags, $Tag)
$anterior = if ($pos -ge 0 -and $pos + 1 -lt $tags.Count) { $tags[$pos + 1] } else { '' }

$t = (Get-Content -Raw -Encoding UTF8 (Join-Path $raiz '.github/release-notes-template.md')) -replace "`r`n", "`n"
if ($anterior) {
  $t = $t.Replace('{{TAG_ANTERIOR}}', $anterior)
} else {
  # Primeira versão: sem "Atualizando da..." e changelog apontando para os commits.
  $t = [regex]::Replace($t, '(?m)^Atualizando da \{\{TAG_ANTERIOR\}\}\?.*\n\n', '')
  $t = [regex]::Replace($t, '(?m)^\[Changelog completo\]\(.*\)$', "[Changelog completo](https://github.com/$Repo/commits/$Tag)")
}
$t = $t.Replace('{{REPO}}', $Repo).Replace('{{TAG}}', $Tag).Replace('{{VERSAO}}', $versao)
$t = $t.Replace('{{MSI}}', $MsiNome).Replace('{{SHA256}}', $Sha256).Replace('{{NOVIDADES}}', $novidades)
if ($t -match '\{\{[A-Z_]+\}\}') { throw "Marcador não preenchido no template: $($Matches[0])" }

[IO.File]::WriteAllText($Saida, $t, (New-Object System.Text.UTF8Encoding $false))
if ($resumo) { "nv-tuner $Tag — $resumo" } else { "nv-tuner $Tag" }
