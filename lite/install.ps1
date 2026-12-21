# Run from the target project. No administrator access or persistent PATH edits.
& {
    $ErrorActionPreference = 'Stop'
    $url = 'https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/download/rust-v1.0.0'
    $name = 'plutos-windows-x64.zip'
    $dest = Join-Path $HOME '.local/share/plutos/rust-v1.0.0'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    Invoke-WebRequest "$url/$name" -UseBasicParsing -OutFile "$tmp/$name"
    Invoke-WebRequest "$url/SHA256SUMS" -UseBasicParsing -OutFile "$tmp/SHA256SUMS"
    $expected = (Get-Content "$tmp/SHA256SUMS" | Where-Object { $_.EndsWith("  $name") }) -split ' '
    if (!$expected -or (Get-FileHash "$tmp/$name").Hash -ne $expected[0]) { throw 'Checksum mismatch' }
    Expand-Archive -LiteralPath "$tmp/$name" -DestinationPath "$tmp/verified"
    if (!(Test-Path -LiteralPath $dest)) {
        New-Item -ItemType Directory -Force -Path (Split-Path $dest) | Out-Null
        Copy-Item -LiteralPath "$tmp/verified" -Destination $dest -Recurse
    }
    if ((Get-FileHash "$dest/plutos.exe").Hash -ne (Get-FileHash "$tmp/verified/plutos.exe").Hash) { throw 'Different local executable exists' }
    $env:Path = "$dest;$env:Path"
    & "$dest/plutos.exe" init
    if ($LASTEXITCODE) { throw 'Project initialization failed' }
    Write-Output "Installed in $dest. Add this directory to PATH for future shells if desired."
}
