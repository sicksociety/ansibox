#Requires -Version 5.1
# Run with: pwsh -NoProfile -File tests/provisioning.ps1
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

# Replace the Hyper-V and SSH boundaries in a temporary copy. Run its real CLI in
# fresh processes so exit codes, argument parsing and persisted settings are exercised.
$mocks = @'
function Test-IsAdministrator { return ($env:ANSIBOX_TEST_FAILURE -ne 'non-admin') }
function Assert-HyperVAccess {
    if ($env:ANSIBOX_TEST_FAILURE -in @('relay','cancel')) { Request-Elevation 'mock access check' }
}
function Start-Process($FilePath, $ArgumentList, $Verb, $PassThru, $WindowStyle) {
    if ($Verb -ne 'RunAs' -or $WindowStyle -ne 'Hidden') { throw 'Missing UAC options.' }
    if ($env:ANSIBOX_TEST_FAILURE -eq 'cancel') { throw 'mock cancellation' }
    if ($ArgumentList -notmatch '--no-elevate') { throw 'Missing recursion guard.' }
    $env:LAB_HOME = Join-Path $LabPath 'other account'
    Microsoft.PowerShell.Management\Start-Process -FilePath $FilePath -ArgumentList $ArgumentList -PassThru -NoNewWindow
}
function Assert-HyperV {}
function Test-HasHyperVAccess {
    if ($env:ANSIBOX_TEST_FAILURE -eq 'doctor-relay') { return $Flags.ContainsKey('relay') }
    return $env:ANSIBOX_TEST_FAILURE -notin @('denied','cancel')
}
function qemu-img {}
function Test-Prerequisites {}
function Test-LabCapacity {}
function Stop-VM($VM) {
    $VM.State = 'Off'
    Write-MockVm $VM
}
function Get-VMSnapshot($VM) {
    if ($VM.PSObject.Properties['Checkpoint']) { [pscustomobject]@{ Name = $VM.Checkpoint; VM = $VM } }
}
function Checkpoint-VM($VM, $SnapshotName) {
    $VM | Add-Member -NotePropertyName Checkpoint -NotePropertyValue $SnapshotName
    Write-MockVm $VM
}
function Restore-VMSnapshot($VMSnapshot, $Confirm) {
    Set-Content -LiteralPath (Join-Path $LabPath "$($VMSnapshot.VM.Name).restored") -Value $VMSnapshot.Name
}
function Test-LabNetworkHealthy { return $true }
function Initialize-LabNetwork {}
function Remove-LabNetwork {}
function Get-VMSwitch {}
function Get-NetNat {
    if ($env:ANSIBOX_TEST_FAILURE -eq 'nat') {
        [pscustomobject]@{ Name = 'existing-nat'; InternalIPInterfaceAddressPrefix = '172.16.20.0/24' }
    }
}
function Initialize-BaseDisk {}
function Clear-KnownHost {}
function Initialize-SshKey {
    Set-Content -LiteralPath $KeyPath -Value 'mock private key'
    Set-Content -LiteralPath "$KeyPath.pub" -Value 'mock public key'
}
function New-SeedIso($Dir, $UserData, $MetaData, $NetworkConfig) {
    $path = Join-Path $Dir 'seed.iso'
    Set-Content -LiteralPath $path -Value $NetworkConfig
    return $path
}
function New-VHD($Path, $ParentPath, [switch]$Differencing) {
    Set-Content -LiteralPath $Path -Value 'mock disk'
}
function Write-MockVm($Vm) {
    $Vm | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $LabPath "$($Vm.Name).vm.json")
}
function Get-VM {
    [CmdletBinding()]
    param($Name)
    Get-ChildItem -LiteralPath $LabPath -Filter '*.vm.json' | ForEach-Object {
        $vm = Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json
        if ($vm.Name -like $Name) { $vm }
    }
}
function New-VM($Name, $Generation, $MemoryStartupBytes, $VHDPath, $SwitchName, $Path) {
    $vm = [pscustomobject]@{
        Name = $Name; State = 'Off'; Disk = $VHDPath; Dvd = ''; SwitchName = $SwitchName
        MemoryStartup = $MemoryStartupBytes; ProcessorCount = 0; Dynamic = $false
    }
    Write-MockVm $vm
    return $vm
}
function Start-VM {
    param([Parameter(ValueFromPipeline)]$Vm, $Name)
    process {
        if ($Name) { $Vm = Get-VM -Name $Name }
        $Vm.State = 'Running'
        Write-MockVm $Vm
    }
}
function Get-VMNetworkAdapter($VMName) { Get-VM -Name $VMName }
function Set-VMNetworkAdapter($VMName, $StaticMacAddress) {}
function Get-VMHardDiskDrive($VMName) { [pscustomobject]@{ Path = (Get-VM -Name $VMName).Disk } }
function Set-VM($Name, $ProcessorCount, $AutomaticStopAction) {
    $vm = Get-VM -Name $Name
    $vm.ProcessorCount = $ProcessorCount
    Write-MockVm $vm
}
function Set-VMMemory($VMName, $DynamicMemoryEnabled, $MinimumBytes, $StartupBytes, $MaximumBytes) {
    $vm = Get-VM -Name $VMName
    $vm.Dynamic = $DynamicMemoryEnabled
    Write-MockVm $vm
}
function Get-VMDvdDrive($VMName) { [pscustomobject]@{ Path = (Get-VM -Name $VMName).Dvd } }
function Add-VMDvdDrive($VMName, $Path) {
    $vm = Get-VM -Name $VMName
    if ($vm.Dvd) { throw "$VMName already has a seed drive" }
    $vm.Dvd = $Path
    Write-MockVm $vm
}
function Set-VMFirmware($VMName, $EnableSecureBoot, $FirstBootDevice) {
    if ($FirstBootDevice -and $VMName -eq 'demo-node1' -and $env:ANSIBOX_TEST_FAILURE -eq 'vm') {
        throw 'Mock VM configuration interruption'
    }
}
function ssh {
    $remote = Join-Path $LabPath 'guest'
    $global:LASTEXITCODE = 0
    switch -Regex ($args[-1]) {
        '^true$' { break }
        '^timeout .*cloud-init' {
            if ($args[-2] -like '*.3' -and $env:ANSIBOX_TEST_FAILURE -eq 'cloud') { $global:LASTEXITCODE = 124 }
            if ($args[-2] -like '*.3' -and $env:ANSIBOX_TEST_FAILURE -eq 'warning') { $global:LASTEXITCODE = 2 }
            break
        }
        '^command -v (.*)$' {
            if ($Matches[1] -eq 'ansible' -and $env:ANSIBOX_TEST_FAILURE -eq 'ansible') { $global:LASTEXITCODE = 1 }
            break
        }
        '^mkdir ' {
            New-Item -ItemType Directory -Force -Path (Join-Path $remote 'lab'), (Join-Path $remote '.ssh') | Out-Null
            break
        }
        '^test -e (\S+)' {
            if (-not (Test-Path -LiteralPath (Join-Path $remote $Matches[1]))) { $global:LASTEXITCODE = 1 }
            break
        }
        '^sha256sum -- (\S+)$' {
            $path = Join-Path $remote $Matches[1]
            "$( (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash )  $($Matches[1])"
            break
        }
        '^mktemp -- (\S+)\.XXXXXXXX$' {
            $file = "$($Matches[1]).aBc123Xy"
            New-Item -ItemType File -Path (Join-Path $remote $file) | Out-Null
            $file
            break
        }
        '(?:ln -T|mv -fT) -- (\S+) (\S+)$' {
            $source = Join-Path $remote $Matches[1]
            $dest = Join-Path $remote $Matches[2]
            if ($args[-1] -like 'ln *' -and (Test-Path -LiteralPath $dest)) { throw "Clobbered $dest" }
            Move-Item -LiteralPath $source -Destination $dest -Force
            break
        }
        '^rm -f -- (\S+)$' {
            $path = Join-Path $remote $Matches[1]
            if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
            break
        }
        default { throw "Unexpected mock SSH command: $($args[-1])" }
    }
}
function scp {
    $remote = $args[-1] -replace '^[^:]+:', ''
    $dest = Join-Path (Join-Path $LabPath 'guest') $remote
    if ($env:ANSIBOX_TEST_FAILURE -eq 'upload' -and $remote -like 'lab/*') {
        Set-Content -LiteralPath $dest -Value 'incomplete upload'
        $global:LASTEXITCODE = 1
    } else {
        Copy-Item -LiteralPath $args[-2] -Destination $dest -Force
        $global:LASTEXITCODE = 0
    }
}
'@

function Assert-That($Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Invoke-Fixture([int]$ExitCode, [string]$Expected, [string[]]$Arguments, [string]$Failure = '') {
    $env:ANSIBOX_TEST_FAILURE = $Failure
    $output = & $engine -NoProfile -File $fixture @Arguments 2>&1 | Out-String
    $actual = $LASTEXITCODE
    Assert-That ($actual -eq $ExitCode -and $output -match $Expected) "Expected exit $ExitCode and '$Expected'. Got exit ${actual}.`n$output"
    if ($ExitCode -ne 0) { Assert-That ($output -notmatch 'Lab is ready') $output }
}

$engine = (Get-Process -Id $PID).Path
$root = Join-Path ([IO.Path]::GetTempPath()) "ansibox test $([guid]::NewGuid().ToString('N'))"
$fixture = Join-Path $root 'ansibox.ps1'
$originalCI = $env:CI
$originalHome = $env:LAB_HOME
$originalFailure = $env:ANSIBOX_TEST_FAILURE
New-Item -ItemType Directory -Path $root | Out-Null
try {
    $source = Get-Content -Raw -LiteralPath (Join-Path (Split-Path -Parent $PSScriptRoot) 'ansibox.ps1')
    # Keep fixture processes mutually exclusive without contending with a live lab.
    $testMutex = "AnsiBox.Test.$([guid]::NewGuid().ToString('N'))"
    $source = $source.Replace('Global\AnsiBox.Provisioning', $testMutex)
    $entry = $source.LastIndexOf('$CommandTimer.Start()')
    [IO.File]::WriteAllText($fixture, $source.Insert($entry, "`n$mocks`n"))

    $env:LAB_HOME = $root
    $pendingPath = Join-Path $root 'demo.pending.json'
    $marker = Join-Path $root 'vms/demo-node1/.configuring'
    $retry = @('start', '--profile', 'demo')
    $first = $retry + @('--nodes', '4', '--distro', 'rhel', '--subnet', '10.77.5.0/24', '--dns', '9.9.9.9',
                        '--cpus', '4', '--memory', '2g', '--memory-mode', 'dynamic', '--disk-size', '18g')

    Invoke-Fixture 1 'demo-node1: VM configuration failed' $first 'vm'
    Invoke-Fixture 1 'Provisioning is pending.*before running Ansible ping' @('ping','--profile','demo','--events')
    Assert-That (Test-Path -LiteralPath $marker) 'The partially configured VM did not leave a marker.'
    $savedText = Get-Content -LiteralPath $pendingPath -Raw
    $saved = $savedText | ConvertFrom-Json
    Assert-That ($saved.nodes -eq 4 -and $saved.distro -eq 'rhel' -and $saved.'disk-size' -eq 18) 'Pending settings are incorrect.'
    Assert-That (-not (Test-Path -LiteralPath (Join-Path $root 'demo-node2.vm.json'))) 'The interrupted build created extra VMs.'
    Invoke-Fixture 1 'Pending build uses --nodes' ($retry + @('--nodes', '3'))
    Invoke-Fixture 1 'demo-node1: cloud-init timed out' $retry 'cloud'
    Assert-That (-not (Test-Path -LiteralPath $marker)) 'VM configuration did not finish on retry.'
    $worker = Get-Content -LiteralPath (Join-Path $root 'demo-node3.vm.json') -Raw | ConvertFrom-Json
    Assert-That ($worker.ProcessorCount -eq 4 -and $worker.MemoryStartup -eq 2GB -and $worker.Dynamic) 'Retry used default VM settings.'
    $seed = Get-Content -LiteralPath $worker.Dvd -Raw
    Assert-That ($seed -match '10\.77\.5\.5/24' -and $seed -match '9\.9\.9\.9') 'Retry used default networking.'
    Invoke-Fixture 1 'demo-control: checking for ansible failed' $retry 'ansible'
    Invoke-Fixture 1 'Uploading lab/inventory.ini failed' $retry 'upload'
    Assert-That (-not (Test-Path -LiteralPath (Join-Path $root 'guest/lab/inventory.ini'))) 'A failed upload published a partial file.'
    Assert-That ((Get-Content -LiteralPath $pendingPath -Raw) -eq $savedText) 'A retry rewrote the saved build settings.'
    Invoke-Fixture 0 '(?s)demo-node1: cloud-init completed with warnings.*Lab is ready' $retry 'warning'
    Assert-That (-not (Test-Path -LiteralPath $pendingPath)) 'Successful provisioning left the pending record behind.'

    $status = & $engine -NoProfile -File $fixture status --profile demo --json | ConvertFrom-Json
    Assert-That ($status.nodes.Count -eq 4 -and $status.nodes[0].IP -eq '10.77.5.2') 'Status lost the custom subnet.'
    $events = @(& $engine -NoProfile -File $fixture status --profile demo --events | ForEach-Object { $_ | ConvertFrom-Json })
    Assert-That ($events[-1].type -eq 'status' -and $events[-1].data.nodes.Count -eq 4) 'Invalid status event.'
    if ($env:OS -eq 'Windows_NT') {
        $env:CI = $null
        Invoke-Fixture 0 '10\.77\.5\.2' @('status','--profile','demo','--events','--uac') 'relay'
        Invoke-Fixture 1 'mock cancellation' @('status','--profile','demo','--events','--uac') 'cancel'
        Invoke-Fixture 0 'Hyper-V access OK' @('doctor','--profile','demo','--events','--uac') 'doctor-relay'
        Invoke-Fixture 1 'mock cancellation' @('doctor','--events','--uac') 'cancel'
        $env:CI = $originalCI
    }
    Invoke-Fixture 0 'stop completed' @('stop','--node','node1','--profile','demo')
    Invoke-Fixture 0 'start completed' @('start','--node','node1','--profile','demo')
    Invoke-Fixture 1 'Invalid VM name' @('stop','--node','*','--profile','demo')
    Invoke-Fixture 0 'demo-control complete' @('snapshot','--profile','demo')
    Invoke-Fixture 1 'already exists' @('snapshot','--profile','demo')
    Invoke-Fixture 0 'demo-control complete' @('restore','--profile','demo','--force')
    Assert-That (@(Get-ChildItem -LiteralPath $root -Filter '*.restored').Count -eq 4) 'Incomplete restore.'
    $inventory = Join-Path $root 'guest/lab/inventory.ini'
    Set-Content -LiteralPath $inventory -Value '# custom inventory'
    Invoke-Fixture 0 'Started\.' ($retry + @('--subnet', '10.77.5.0/24')) 'non-admin'
    Invoke-Fixture 0 'inventory\.ini\.new' ($retry + @('--nodes', '5', '--subnet', '10.77.5.0/24'))
    Assert-That ((Get-Content -LiteralPath $inventory) -eq '# custom inventory') 'Expansion overwrote the edited inventory.'
    Assert-That ((Get-Content -LiteralPath "$inventory.new" -Raw) -match 'demo-node4 ansible_host=10\.77\.5\.6') 'Expansion did not publish a replacement inventory.'

    $legacy = Join-Path $root 'legacy'
    New-Item -ItemType Directory -Path $legacy | Out-Null
    Set-Content -LiteralPath (Join-Path $legacy 'lab-control.vm.json') -Value '{"Name":"lab-control","State":"Off"}'
    $env:LAB_HOME = $legacy
    Invoke-Fixture 0 'Started\.' @('start') 'non-admin'

    $empty = Join-Path $root 'empty'
    New-Item -ItemType Directory -Path $empty | Out-Null
    $env:LAB_HOME = $empty
    Set-Content -LiteralPath (Join-Path $empty 'lab.pending.json') -Value 'invalid'
    Invoke-Fixture 1 'Cannot read pending build' @('start')
    $lock = [Threading.Mutex]::new($false, $testMutex)
    $locked = $false
    try {
        $locked = $lock.WaitOne(0)
        Assert-That $locked 'Could not set up the mutex test.'
        Invoke-Fixture 1 'Another AnsiBox start or delete' @('delete', '--force')
    } finally {
        if ($locked) { $lock.ReleaseMutex() }
        $lock.Dispose()
    }
    Invoke-Fixture 0 'Done\.' @('delete', '--force')
    Assert-That (-not (Test-Path -LiteralPath (Join-Path $empty 'lab.pending.json'))) 'Delete did not clear the pending record.'
    Invoke-Fixture 1 'Cannot inspect the network without Hyper-V access' @('doctor','--events') 'denied'
    Invoke-Fixture 1 'existing-nat' @('doctor','--events') 'nat'
    Invoke-Fixture 1 'existing-nat' @('start','--template','small','--events') 'nat'
    Assert-That (-not (Test-Path (Join-Path $empty 'lab.pending.json'))) 'NAT conflict left a pending build.'
    Assert-That (-not (Test-Path (Join-Path $empty 'lab_key'))) 'NAT conflict created an SSH key.'
    Invoke-Fixture 0 'Lab is ready' @('start','--template','small','--events')
    $profileData = Get-Content -LiteralPath (Join-Path $empty 'lab.profile.json') -Raw | ConvertFrom-Json
    Assert-That ($profileData.nodes -eq 2 -and $profileData.cpus -eq 1) 'Template was ignored.'
    Write-Host 'Provisioning checks passed.'
} finally {
    $env:CI = $originalCI
    $env:LAB_HOME = $originalHome
    $env:ANSIBOX_TEST_FAILURE = $originalFailure
    Remove-Item -LiteralPath $root -Recurse -Force
}
