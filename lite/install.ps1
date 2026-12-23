# Installs Plutos for this user. No administrator rights; no change to PATH or agent settings.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $version = '1.1.0'
    if ($env:PLUTOS_LANG -and $env:PLUTOS_LANG -cnotmatch '^[a-z]+$') { throw 'PLUTOS_LANG takes a language code such as tr' }
    $url = if ($env:PLUTOS_DOWNLOAD) { $env:PLUTOS_DOWNLOAD } else { "https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/download/v$version" }
    $name = 'plutos-windows-x64.zip'
    $dest = Join-Path $HOME ".local\share\plutos\v$version"
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        Invoke-WebRequest "$url/$name" -UseBasicParsing -OutFile "$tmp/$name"
        Invoke-WebRequest "$url/SHA256SUMS" -UseBasicParsing -OutFile "$tmp/SHA256SUMS"
        $expected = (Get-Content "$tmp/SHA256SUMS" | Where-Object { $_.EndsWith("  $name") }) -split ' '
        if (!$expected -or (Get-FileHash "$tmp/$name").Hash -ne $expected[0]) { throw 'Checksum mismatch' }
        Expand-Archive -LiteralPath "$tmp/$name" -DestinationPath "$tmp/verified"
        if (!(Test-Path -LiteralPath $dest)) {
            New-Item -ItemType Directory -Force -Path (Split-Path $dest) | Out-Null
            Copy-Item -LiteralPath "$tmp/verified" -Destination $dest -Recurse
        }
        if ((Get-FileHash "$dest/plutos.exe").Hash -ne (Get-FileHash "$tmp/verified/plutos.exe").Hash) { throw "$dest holds a different build. Move that folder away and run this again." }
        # Words of another language, for example $env:PLUTOS_LANG = 'tr'. They sit beside the versions, so an update keeps them.
        if ($env:PLUTOS_LANG) {
            $words = "words-$($env:PLUTOS_LANG).txt"
            Invoke-WebRequest "$url/$words" -UseBasicParsing -OutFile "$tmp/$words"
            $expected = (Get-Content "$tmp/SHA256SUMS" | Where-Object { $_.EndsWith("  $words") }) -split ' '
            if (!$expected -or (Get-FileHash "$tmp/$words").Hash -ne $expected[0]) { throw 'Checksum mismatch' }
            Copy-Item -LiteralPath "$tmp/$words" -Destination (Join-Path (Split-Path $dest) $words) -Force
            Write-Output "Added: $(Join-Path (Split-Path $dest) $words)"
        }
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force
    }
    & "$dest\plutos.exe" --version | Out-Null
    if ($LASTEXITCODE) { throw 'The installed program does not start' }
    Write-Output "Installed: $dest\plutos.exe"
    Write-Output "Next, in your project folder: & `"$dest\plutos.exe`" init"
}
