# The release build pins the publisher before signing this bootstrapper.
& {
    $ErrorActionPreference = 'Stop'
    $publisher = '__SIGNER_THUMBPRINT__'
    if ($publisher -notmatch '^[0-9a-f]{40}$') { throw 'Use the signed launcher from a published AnsiBox release.' }
    if (-not [Environment]::Is64BitOperatingSystem -or
        ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64' -and $env:PROCESSOR_ARCHITEW6432 -ne 'AMD64')) {
        throw 'This release requires Windows x64.'
    }

    function Assert-ReleaseFile($Path, $Hash) {
        if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Hash) { throw 'AnsiBox checksum mismatch.' }
        $signature = Get-AuthenticodeSignature -LiteralPath $Path
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $publisher) {
            throw 'The AnsiBox signature or publisher could not be verified.'
        }
    }

    $version = '__RELEASE_VERSION__'
    $base = "https://github.com/sicksociety/ansibox/releases/download/v$version"
    $cache = Join-Path $env:LOCALAPPDATA "AnsiBox\$version"
    $exe = Join-Path $cache 'ansibox.exe'
    $hash = '__EXE_SHA256__'
    if (Test-Path -LiteralPath $exe) {
        try { Assert-ReleaseFile $exe $hash }
        catch { throw "Cached AnsiBox failed verification. Remove '$exe' and retry. $_" }
    } else {
        New-Item -ItemType Directory -Path $cache -Force | Out-Null
        $temp = Join-Path $cache "$([guid]::NewGuid()).exe"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri "$base/ansibox.exe" -OutFile $temp
            Assert-ReleaseFile $temp $hash
            if (-not (Test-Path -LiteralPath $exe)) { [IO.File]::Move($temp,$exe) }
        } finally {
            Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
        }
        Assert-ReleaseFile $exe $hash
    }
    & $exe
}
