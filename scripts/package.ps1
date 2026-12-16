#Requires -Version 5.1
[CmdletBinding(DefaultParameterSetName='Development')]
param(
    [Parameter(Mandatory,ParameterSetName='Development')][switch]$Development,
    [Parameter(Mandatory,ParameterSetName='Release')][string]$Tag,
    [Parameter(ParameterSetName='Release')][string]$TimestampServer='http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
$cert = $null
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([0-9.]+)"').Matches[0].Groups[1].Value
    if ($Development) {
        $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=AnsiBox Development' -CertStoreLocation Cert:\CurrentUser\My
    } else {
        if ($Tag -cne "v$version") { throw 'Git tag must match Cargo.toml.' }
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

    New-Item -ItemType Directory -Force -Path dist | Out-Null
    Copy-Item ansibox.ps1 dist/ansibox.ps1
    Set-ReleaseSignature dist/ansibox.ps1
    Copy-Item scripts/Expand-LabNat.ps1 dist/Expand-LabNat.ps1
    Set-ReleaseSignature dist/Expand-LabNat.ps1
    # Build against the signed copy, leaving the source tree untouched.
    $env:ANSIBOX_ENGINE = (Resolve-Path dist/ansibox.ps1).Path
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'Cargo build failed.' }
    Copy-Item target/release/ansibox.exe dist/ansibox.exe
    Set-ReleaseSignature dist/ansibox.exe
    $hash = (Get-FileHash dist/ansibox.exe -Algorithm SHA256).Hash
    $launcher = (Get-Content run.ps1 -Raw).Replace('__SIGNER_THUMBPRINT__',$cert.Thumbprint).Replace('__EXE_SHA256__',$hash).Replace('__RELEASE_VERSION__',$version)
    Set-Content dist/run.ps1 -Value $launcher -Encoding Ascii
    Set-ReleaseSignature dist/run.ps1
    Get-FileHash dist/ansibox.exe,dist/ansibox.ps1,dist/run.ps1,dist/Expand-LabNat.ps1 -Algorithm SHA256 |
        ForEach-Object { "$($_.Hash)  $(Split-Path $_.Path -Leaf)" } |
        Set-Content dist/SHA256SUMS -Encoding Ascii
} finally {
    if ($Development -and $cert) { Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey }
    Remove-Item Env:ANSIBOX_ENGINE -ErrorAction SilentlyContinue
    Pop-Location
}
