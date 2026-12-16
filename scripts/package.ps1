#Requires -Version 5.1
[CmdletBinding(DefaultParameterSetName='Development')]
param(
    [Parameter(Mandatory,ParameterSetName='Development')][switch]$Development,
    [Parameter(Mandatory,ParameterSetName='Unsigned')][switch]$Unsigned,
    [Parameter(ParameterSetName='Unsigned')]
    [Parameter(Mandatory,ParameterSetName='Release')][string]$Tag,
    [Parameter(ParameterSetName='Release')][string]$TimestampServer='http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
$cert = $null
$originalEngine = $env:ANSIBOX_ENGINE
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([0-9.]+)"').Matches[0].Groups[1].Value
    if ($Tag -and $Tag -cne "v$version") { throw 'Git tag must match Cargo.toml.' }
    $output = 'dist'
    if ($Development) {
        $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=AnsiBox Development' -CertStoreLocation Cert:\CurrentUser\My
    } elseif ($Unsigned) {
        $output = 'dist/unsigned'
    } else {
        if (-not $env:ANSIBOX_PFX -or -not $env:ANSIBOX_PASSWORD) { throw 'Missing release signing credentials.' }
        $cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new(
            [Convert]::FromBase64String($env:ANSIBOX_PFX), $env:ANSIBOX_PASSWORD)
        $env:ANSIBOX_PFX = $null
        $env:ANSIBOX_PASSWORD = $null
    }
    function Set-ReleaseSignature($Path) {
        $options = @{FilePath=$Path; Certificate=$cert; HashAlgorithm='SHA256'}
        if (-not $Development) { $options.TimestampServer = $TimestampServer }
        $signature = Set-AuthenticodeSignature @options
        if ($signature.SignerCertificate.Thumbprint -ne $cert.Thumbprint) { throw "Signing failed for $Path" }
        if (-not $Development -and ($signature.Status -ne 'Valid' -or -not $signature.TimeStamperCertificate)) {
            throw "Invalid or missing timestamped signature on $Path. $($signature.StatusMessage)"
        }
    }

    New-Item -ItemType Directory -Force -Path $output | Out-Null
    Copy-Item ansibox.ps1,scripts/Expand-LabNat.ps1,LICENSE -Destination $output
    $files = @("$output/ansibox.exe", "$output/ansibox.ps1", "$output/Expand-LabNat.ps1", "$output/LICENSE")
    if (-not $Unsigned) {
        Set-ReleaseSignature "$output/ansibox.ps1"
        Set-ReleaseSignature "$output/Expand-LabNat.ps1"
    }
    # Embed exactly the engine distributed with this build.
    $env:ANSIBOX_ENGINE = (Resolve-Path "$output/ansibox.ps1").Path
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'Cargo build failed.' }
    $exe = "$output/ansibox.exe"
    Copy-Item target/release/ansibox.exe $exe
    $info = (Get-Item $exe).VersionInfo
    if ($info.ProductName -cne 'AnsiBox' -or $info.ProductVersion -cne $version -or $info.FileVersion -cne $version) {
        throw 'Windows product metadata must match Cargo.toml.'
    }
    if ((& $exe --version) -cne "AnsiBox $version" -or $LASTEXITCODE) { throw 'Unexpected executable version.' }
    if ($Unsigned) {
        if ((Get-AuthenticodeSignature $exe).Status -ne 'NotSigned') { throw 'Expected an unsigned executable.' }
    } else {
        Set-ReleaseSignature $exe
        $hash = (Get-FileHash $exe -Algorithm SHA256).Hash
        $launcher = (Get-Content run.ps1 -Raw).Replace('__SIGNER_THUMBPRINT__',$cert.Thumbprint).Replace('__EXE_SHA256__',$hash).Replace('__RELEASE_VERSION__',$version)
        Set-Content "$output/run.ps1" -Value $launcher -Encoding Ascii
        Set-ReleaseSignature "$output/run.ps1"
        $files += "$output/run.ps1"
    }
    Get-FileHash -LiteralPath $files -Algorithm SHA256 |
        ForEach-Object { "$($_.Hash)  $(Split-Path $_.Path -Leaf)" } |
        Set-Content "$output/SHA256SUMS" -Encoding Ascii
} finally {
    if ($Development -and $cert) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey }
    $env:ANSIBOX_ENGINE = $originalEngine
    Pop-Location
}
