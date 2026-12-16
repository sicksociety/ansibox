# Offline bootstrap checks. The executable is a test fixture and never runs.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) "ansibox-cache-$([guid]::NewGuid())"
$original = $env:LOCALAPPDATA
$arch = $env:PROCESSOR_ARCHITECTURE
$publisher = 'A' * 40
$script:downloads = 0
$script:starts = 0
function Invoke-WebRequest($Uri,$OutFile,[switch]$UseBasicParsing) {
    $script:downloads++
    [IO.File]::WriteAllText($OutFile,'fixture')
}
function Get-AuthenticodeSignature($LiteralPath) {
    [pscustomobject]@{ Status='Valid'; SignerCertificate=@{Thumbprint=$script:signer} }
}
try {
    $env:LOCALAPPDATA = $root
    $env:PROCESSOR_ARCHITECTURE = 'AMD64'
    $script:signer = $publisher
    New-Item -ItemType Directory -Path $root | Out-Null
    $fixture = Join-Path $root 'fixture'
    [IO.File]::WriteAllText($fixture,'fixture')
    $hash = (Get-FileHash $fixture).Hash
    $source = Get-Content (Join-Path (Split-Path $PSScriptRoot) 'run.ps1') -Raw
    $source = $source.Replace('__SIGNER_THUMBPRINT__',$publisher).Replace('__RELEASE_VERSION__','2.1.0').Replace('__EXE_SHA256__',$hash)
    $bootstrap = [scriptblock]::Create($source.Replace('& $exe','$script:starts++'))
    & $bootstrap
    & $bootstrap
    if ($script:downloads -ne 1 -or $script:starts -ne 2) { throw 'Cache reuse failed.' }
    $script:signer = 'B' * 40
    try { & $bootstrap; throw 'Wrong signer accepted.' } catch { if ($_ -notmatch 'publisher') { throw } }
    $script:signer = $publisher
    Set-Content (Join-Path $root 'AnsiBox/2.1.0/ansibox.exe') 'tampered'
    try { & $bootstrap; throw 'Corrupt file accepted.' } catch { if ($_ -notmatch 'checksum mismatch') { throw } }
    Write-Host 'Launcher checks passed.'
} finally {
    $env:LOCALAPPDATA = $original
    $env:PROCESSOR_ARCHITECTURE = $arch
    Remove-Item -LiteralPath $root -Recurse -Force
}
