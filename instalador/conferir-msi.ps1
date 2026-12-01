#Requires -Version 5.1
<#
.SYNOPSIS
  Confere, sem instalar, se o MSI remove a versão antiga DENTRO da própria transação.

.DESCRIPTION
  Abre o MSI em modo somente leitura (COM WindowsInstaller.Installer, OpenDatabase modo 0)
  e falha (exceção) se:
   - RemoveExistingProducts não vier logo depois de InstallInitialize (nenhuma ação entre
     as duas, para não haver script de instalação antes da remoção), antes de InstallFiles,
     InstallExecute(Again) e InstallFinalize, sem condição e sem outra ação com o mesmo
     número de sequência;
   - FindRelatedProducts ou InstallInitialize tiverem condição;
   - não houver tratamento da versão antiga: FindRelatedProducts antes da remoção e, na
     tabela Upgrade, uma linha do UpgradeCode do pacote que remove (não só detecta) toda
     versão menor, no idioma do pacote, e não ignora falha da remoção;
   - o MSI desligar o rollback (DISABLEROLLBACK, DisableRollback), não fixar
     PROMPTROLLBACKCOST=F (maiúsculas contam) ou tiver ação tipo 51 que defina uma das
     duas propriedades.
  Fora da transação, uma atualização que falha deixa o PC sem nenhuma versão.

.PARAMETER Msi
  Caminho do MSI.
#>
[CmdletBinding()]
param([Parameter(Mandatory = $true)][string]$Msi)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# O COM do Windows Installer é só IDispatch: chamada tardia funciona no PS 5.1 e no 7.
function Invoke-Com {
    param($Objeto, [string]$Membro, [string]$Tipo, [object[]]$Valores = @())
    # Desembrulha PSObject: o COM recusa o invólucro (DISP_E_TYPEMISMATCH).
    $crus = New-Object object[] $Valores.Count
    for ($i = 0; $i -lt $Valores.Count; $i++) { $crus[$i] = $Valores[$i].PSObject.BaseObject }
    [System.__ComObject].InvokeMember($Membro, [System.Reflection.BindingFlags]$Tipo, $null, $Objeto, $crus)
}

function Get-LinhasMsi {
    param($Banco, [string]$Sql, [int]$Colunas)
    $vista = Invoke-Com $Banco 'OpenView' 'InvokeMethod' @($Sql)
    try {
        [void](Invoke-Com $vista 'Execute' 'InvokeMethod')
        while ($true) {
            $registro = Invoke-Com $vista 'Fetch' 'InvokeMethod'
            if ($null -eq $registro) { break }
            try {
                $campos = @(1..$Colunas | ForEach-Object { [string](Invoke-Com $registro 'StringData' 'GetProperty' @($_)) })
                , $campos
            }
            finally { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($registro) }
        }
        [void](Invoke-Com $vista 'Close' 'InvokeMethod')
    }
    finally { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($vista) }
}

$caminho = (Resolve-Path -LiteralPath $Msi).ProviderPath
$instaladorCom = New-Object -ComObject WindowsInstaller.Installer
$banco = $null
try {
    $banco = Invoke-Com $instaladorCom 'OpenDatabase' 'InvokeMethod' @($caminho, 0)   # 0 = somente leitura

    # Tabela Upgrade é opcional: sem ela, a consulta SQL falharia com erro genérico.
    $tabelas = @(Get-LinhasMsi $banco 'SELECT `Name` FROM `_Tables`' 1 | ForEach-Object { $_[0] })
    $sequencia = @(Get-LinhasMsi $banco 'SELECT `Action`, `Sequence`, `Condition` FROM `InstallExecuteSequence` ORDER BY `Sequence`' 3)
    $propriedades = New-Object System.Collections.Hashtable ([StringComparer]::Ordinal)   # nomes diferenciam maiúsculas
    foreach ($p in @(Get-LinhasMsi $banco 'SELECT `Property`, `Value` FROM `Property`' 2)) { $propriedades[$p[0]] = $p[1] }
    $upgrade = @()
    if ($tabelas -contains 'Upgrade') {
        $upgrade = @(Get-LinhasMsi $banco 'SELECT `UpgradeCode`, `VersionMin`, `VersionMax`, `Attributes`, `ActionProperty`, `Remove`, `Language` FROM `Upgrade`' 7)
    }
    $acoes = @()
    if ($tabelas -contains 'CustomAction') {
        $acoes = @(Get-LinhasMsi $banco 'SELECT `Action`, `Type`, `Source` FROM `CustomAction`' 3)
    }
}
finally {
    if ($null -ne $banco) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($banco) }
    [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($instaladorCom)
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
}

$erros = New-Object System.Collections.Generic.List[string]
$pos = @{}
$condicao = @{}
foreach ($l in $sequencia) {
    $pos[$l[0]] = [int]$l[1]
    $condicao[$l[0]] = $l[2]
}

foreach ($obrigatoria in 'FindRelatedProducts', 'InstallInitialize', 'RemoveExistingProducts', 'InstallFiles', 'InstallFinalize') {
    if (-not $pos.ContainsKey($obrigatoria)) { $erros.Add("InstallExecuteSequence sem $obrigatoria.") }
}
foreach ($semCondicao in 'FindRelatedProducts', 'InstallInitialize') {
    if ($pos.ContainsKey($semCondicao) -and $condicao[$semCondicao] -ne '') {
        $erros.Add("$semCondicao condicionada ('$($condicao[$semCondicao])').")
    }
}
if ($pos.ContainsKey('RemoveExistingProducts')) {
    $rep = $pos['RemoveExistingProducts']
    if ($condicao['RemoveExistingProducts'] -ne '') {
        $erros.Add("RemoveExistingProducts condicionada ('$($condicao['RemoveExistingProducts'])').")
    }
    if ($pos.ContainsKey('FindRelatedProducts') -and $pos['FindRelatedProducts'] -ge $rep) {
        $erros.Add('FindRelatedProducts não vem antes de RemoveExistingProducts.')
    }
    # Empate: o Windows Installer não define qual roda primeiro.
    $empate = @($sequencia | Where-Object { $_[0] -ne 'RemoveExistingProducts' -and [int]$_[1] -eq $rep } | ForEach-Object { $_[0] })
    if ($empate.Count -gt 0) {
        $erros.Add("Ação com a mesma sequência de RemoveExistingProducts ($rep): $($empate -join ', ').")
    }
    if ($pos.ContainsKey('InstallInitialize')) {
        $ini = $pos['InstallInitialize']
        if ($rep -le $ini) {
            $erros.Add("RemoveExistingProducts ($rep) não vem depois de InstallInitialize ($ini): a versão antiga sai fora da transação e o rollback não a traz de volta.")
        }
        else {
            $entre = @($sequencia | Where-Object { [int]$_[1] -gt $ini -and [int]$_[1] -lt $rep } | ForEach-Object { $_[0] })
            if ($entre.Count -gt 0) {
                $erros.Add("Ação entre InstallInitialize e RemoveExistingProducts: $($entre -join ', ').")
            }
        }
    }
    foreach ($depois in 'InstallFiles', 'InstallExecute', 'InstallExecuteAgain', 'InstallFinalize') {
        if ($pos.ContainsKey($depois) -and $rep -ge $pos[$depois]) {
            $erros.Add("RemoveExistingProducts ($rep) não vem antes de $depois ($($pos[$depois])).")
        }
    }
}

# Atributos da tabela Upgrade (SDK): 2 = só detecta, 4 = ignora falha da remoção,
# 1024 = os idiomas listados são excluídos. Idioma vazio = todos.
$versao = $propriedades['ProductVersion']
$codigo = $propriedades['UpgradeCode']
$idioma = $propriedades['ProductLanguage']
$remove = @($upgrade | Where-Object {
        $_[0] -eq $codigo -and ([int]$_[3] -band 2) -eq 0 -and $_[2] -eq $versao -and
        ($_[1] -eq '' -or $_[1] -match '^0(\.0)*$') -and ($_[5] -eq '' -or $_[5] -eq 'ALL') -and
        ($_[6] -eq '' -or ((@($_[6] -split '\s*,\s*') -contains $idioma) -ne (([int]$_[3] -band 1024) -ne 0)))
    })
if ($remove.Count -eq 0) {
    $erros.Add("Sem tratamento da versão antiga: nenhuma linha da tabela Upgrade remove as versões menores que $versao do UpgradeCode $codigo no idioma $idioma.")
}
foreach ($l in $remove) {
    if (([int]$l[3] -band 4) -ne 0) { $erros.Add("A linha $($l[4]) da tabela Upgrade ignora falha ao remover a versão antiga.") }
}

if ($propriedades.ContainsKey('DISABLEROLLBACK')) { $erros.Add('Property DISABLEROLLBACK desliga o rollback.') }
if ($pos.ContainsKey('DisableRollback')) { $erros.Add('A ação DisableRollback desliga o rollback.') }
if ($propriedades['PROMPTROLLBACKCOST'] -cne 'F') { $erros.Add('Property PROMPTROLLBACKCOST não é F.') }
foreach ($a in $acoes) {
    if (([int]$a[1] -band 0x3F) -eq 51 -and $a[2] -in 'DISABLEROLLBACK', 'PROMPTROLLBACKCOST') {
        $erros.Add("A ação $($a[0]) (tipo 51) define $($a[2]).")
    }
}

if ($erros.Count -gt 0) {
    throw "MSI reprovado (atualização sem rollback seguro): $caminho`n - $($erros -join "`n - ")"
}
Write-Host "Rollback conferido: InstallInitialize=$($pos['InstallInitialize']) RemoveExistingProducts=$($pos['RemoveExistingProducts']) InstallFiles=$($pos['InstallFiles']) InstallFinalize=$($pos['InstallFinalize'])"
