#Requires -Version 5.1
# One-time host migration. Keep both /24 switches and widen only the WinNAT prefix.
[CmdletBinding(SupportsShouldProcess, ConfirmImpact='High')]
param(
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9_.-]+$')][string]$Name,
    [Parameter(Mandatory)][string]$LabSubnet
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-PrefixRange([string]$Cidr) {
    if ($Cidr -notmatch '^([0-9]+\.[0-9]+\.[0-9]+\.[0-9]+)/(\d+)$') { throw "Invalid IPv4 prefix '$Cidr'." }
    $address = [Net.IPAddress]::Parse($Matches[1])
    $bits = [int]$Matches[2]
    if ($bits -gt 32) { throw "Invalid prefix length in '$Cidr'." }
    $bytes = $address.GetAddressBytes()
    [array]::Reverse($bytes)
    $first = [int64][BitConverter]::ToUInt32($bytes, 0)
    $size = [int64]1 -shl (32 - $bits)
    if ($first % $size) { throw "Expected a network address in '$Cidr'." }
    [pscustomobject]@{ First=$first; Last=$first+$size-1; Bits=$bits }
}

function Set-NatPrefix([string]$Prefix, [hashtable]$Settings) {
    New-NetNat -Name $Name -InternalIPInterfaceAddressPrefix $Prefix | Out-Null
    Set-NetNat -Name $Name @Settings -Confirm:$false
    $updated = Get-NetNat -Name $Name
    if (-not $updated.Active -or $updated.InternalIPInterfaceAddressPrefix -ne $Prefix) {
        throw "NAT '$Name' did not activate on $Prefix."
    }
    foreach ($key in $Settings.Keys) {
        if ([string]$updated.$key -ne [string]$Settings[$key]) { throw "Failed to preserve $key." }
    }
}

function Expand-LabNat {
    $nats = @(Get-NetNat)
    if ($nats.Count -ne 1 -or $nats[0].Name -ne $Name) { throw "Expected a single NAT named '$Name'." }
    $nat = $nats[0]
    $original = $nat.InternalIPInterfaceAddressPrefix
    $current = Get-PrefixRange $original
    $lab = Get-PrefixRange $LabSubnet
    if ($lab.Bits -ne 24) { throw 'The lab must have a /24 subnet.' }
    if ($current.Bits -lt 24 -and $current.First -le $lab.First -and $current.Last -ge $lab.Last) {
        Write-Host "$Name already covers $LabSubnet ($original)."
        return
    }
    if ($current.Bits -ne 24 -or $lab.First -eq $current.First) { throw 'Expected two distinct /24 networks.' }

    $bits = 24
    $size = 256
    while (($current.First -band (-$size)) -ne ($lab.First -band (-$size))) {
        $bits--
        $size *= 2
        if ($bits -lt 16) { throw 'The /24 networks must share the first two octets.' }
    }
    $first = $lab.First -band (-$size)
    $bytes = [BitConverter]::GetBytes([uint32]$first)
    [array]::Reverse($bytes)
    $target = "$($bytes -join '.')/$bits"
    if ($target -notmatch '^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)') { throw 'Expected private IPv4 networks.' }
    foreach ($route in Get-NetRoute -AddressFamily IPv4) {
        if ($route.DestinationPrefix -eq '0.0.0.0/0') { continue }
        $range = Get-PrefixRange $route.DestinationPrefix
        if ($range.Last -lt $first -or $range.First -ge ($first + $size)) { continue }
        if ($route.NextHop -eq '0.0.0.0' -and $range.Bits -ge 24 -and
            (($range.First -band -256) -in @($lab.First,$current.First))) { continue }
        throw "Route $($route.DestinationPrefix) on $($route.InterfaceAlias) overlaps $target."
    }
    if ($nat.ExternalIPInterfaceAddressPrefix -or [guid]$nat.InternalRoutingDomainId -ne [guid]::Empty -or
        (Get-NetNatStaticMapping | Where-Object NatName -eq $Name)) {
        throw 'Custom external prefixes, routing domains or static mappings require manual migration.'
    }
    $settings = @{}
    foreach ($key in @('IcmpQueryTimeout','TcpEstablishedConnectionTimeout','TcpTransientConnectionTimeout',
                        'TcpFilteringBehavior','UdpFilteringBehavior','UdpIdleSessionTimeout','UdpInboundRefresh')) {
        $settings[$key] = $nat.$key
    }
    if (-not $PSCmdlet.ShouldProcess($Name, "Replace $original with $target, interrupting active connections")) { return }
    $backup = Join-Path $env:ProgramData "AnsiBox-$Name-$([guid]::NewGuid()).xml"
    $nat | Export-Clixml -LiteralPath $backup -NoClobber
    Write-Host "Backup: $backup"
    Remove-NetNat -Name $Name -Confirm:$false
    try {
        Set-NatPrefix $target $settings
    } catch {
        $failure = $_.Exception.Message
        try {
            $replacement = Get-NetNat | Where-Object Name -eq $Name
            if ($replacement) {
                if ($replacement.InternalIPInterfaceAddressPrefix -ne $target) { throw 'NAT changed concurrently.' }
                Remove-NetNat -Name $Name -Confirm:$false
            }
            Set-NatPrefix $original $settings
        } catch {
            throw "Migration failed: $failure. Rollback failed: $_. Original settings: $backup"
        }
        throw "Migration failed: $failure. Restored $original."
    }
    Write-Host "$Name now covers $target. Both switches keep their /24 addresses."
}

$mutex = [Threading.Mutex]::new($false, 'Global\AnsiBox.Provisioning')
$acquired = $false
try {
    try { $acquired = $mutex.WaitOne(0) }
    catch [Threading.AbandonedMutexException] { $acquired = $true }
    if (-not $acquired) { throw 'Another AnsiBox operation is running.' }
    Expand-LabNat
} finally {
    if ($acquired) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
