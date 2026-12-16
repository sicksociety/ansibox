#Requires -Version 5.1
# Exercise the production network functions with in-memory NetNat and Hyper-V commands.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$engine = Get-Content -LiteralPath (Join-Path $repo 'ansibox.ps1') -Raw
$start = $engine.IndexOf('function Test-SharedNatPrefix')
$end = $engine.IndexOf('function Get-QemuImg')
. ([scriptblock]::Create($engine.Substring($start, $end - $start)))
$Subnet = '172.16.10'
$NetPrefix = 24
$NatName = 'lab-nat'
$SwitchName = 'lab-net'
$GatewayIp = '172.16.10.1'
$script:nat = [pscustomobject]@{
    Name='existing-nat'; InternalIPInterfaceAddressPrefix='172.16.20.0/24'; Active=$true
    InternalRoutingDomainId=[guid]::Empty; ExternalIPInterfaceAddressPrefix=''
    IcmpQueryTimeout=30; TcpEstablishedConnectionTimeout=1800; TcpTransientConnectionTimeout=120
    TcpFilteringBehavior='AddressDependentFiltering'; UdpFilteringBehavior='AddressDependentFiltering'
    UdpIdleSessionTimeout=120; UdpInboundRefresh=$false
}
$script:backup = $null
$script:failMigration = $true
$script:removed = 0
$script:overlap = $true
function Get-NetNat($Name) {
    if ($script:nat -and (-not $Name -or $Name -eq $script:nat.Name)) { $script:nat }
}
function Get-NetRoute($AddressFamily) {
    if ($script:overlap) { [pscustomobject]@{DestinationPrefix='172.16.12.0/24'; NextHop='0.0.0.0'; InterfaceAlias='vpn'} }
}
function Get-NetNatStaticMapping {}
function Export-Clixml($LiteralPath,[switch]$NoClobber) { $script:backup = $input | Select-Object -First 1 }
function Remove-NetNat($Name,$Confirm) {
    if (-not $script:backup -or $Name -ne 'existing-nat') { throw 'Unexpected removal.' }
    $script:removed++
    $script:nat = $null
}
function New-NetNat($Name,$InternalIPInterfaceAddressPrefix) {
    $script:nat = $script:backup.PSObject.Copy()
    $script:nat.InternalIPInterfaceAddressPrefix = $InternalIPInterfaceAddressPrefix
}
function Set-NetNat($Name,$Confirm) {
    if ($script:failMigration -and $script:nat.InternalIPInterfaceAddressPrefix -eq '172.16.0.0/19') { throw 'Simulated settings failure' }
}
function Get-VMSwitch($Name) { [pscustomobject]@{ Name=$Name; SwitchType='Internal' } }
function Get-NetAdapter($Name) { $Name }
function Get-NetIPAddress($InterfaceAlias,$AddressFamily) { [pscustomobject]@{IPAddress=$GatewayIp; InterfaceAlias='vEthernet (lab-net)'; PrefixLength=24} }
function Remove-VMSwitch($Name,[switch]$Force) { if ($Name -ne 'lab-net') { throw 'Wrong switch.' } }
function Write-Step($Message) {}
function Write-Ok($Message) {}

$source = Get-Content (Join-Path $repo 'scripts/Expand-LabNat.ps1') -Raw
$migration = [scriptblock]::Create($source.Replace('Global\AnsiBox.Provisioning', [guid]::NewGuid().ToString()))
$parameters = @{Name='existing-nat'; LabSubnet='172.16.10.0/24'; Confirm=$false}
$originalData = $env:ProgramData
try {
    $env:ProgramData = [IO.Path]::GetTempPath()
    try { & $migration @parameters; throw 'Conflict accepted.' } catch { if ($_ -notmatch 'overlaps') { throw } }
    if ($script:removed) { throw 'Changed NAT before checking routes.' }
    $script:overlap = $false
    try { & $migration @parameters; throw 'Expected a rollback.' } catch { if ($_ -notmatch 'Restored 172.16.20.0/24') { throw } }
    if ($script:nat.InternalIPInterfaceAddressPrefix -ne '172.16.20.0/24') { throw 'Rollback failed.' }
    $script:failMigration = $false
    & $migration @parameters
    $count = $script:removed
    & $migration @parameters
    if ($script:nat.InternalIPInterfaceAddressPrefix -ne '172.16.0.0/19') { throw 'Wrong common prefix.' }
    Initialize-LabNetwork
    if (-not (Test-LabNetworkHealthy)) { throw 'Shared NAT rejected.' }
    Remove-LabNetwork
    $script:nat.Name = 'lab-nat'
    Remove-LabNetwork
    if ($script:removed -ne $count) { throw 'Shared NAT removed.' }
    foreach ($Subnet in @('172.16.0','172.16.31')) {
        if (-not (Test-SharedNatPrefix '172.16.0.0/19')) { throw 'Boundary /24 rejected.' }
    }
    $Subnet = '172.16.32'
    if (Test-SharedNatPrefix '172.16.0.0/19') { throw 'Outside subnet accepted.' }
    if (Test-SharedNatPrefix '172.16.32.0/24') { throw 'Identical subnet treated as shared.' }
    Write-Host 'Shared network checks passed.'
} finally { $env:ProgramData = $originalData }
