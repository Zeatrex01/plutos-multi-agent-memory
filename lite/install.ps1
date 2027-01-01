# Installs or updates Plutos for this user. The program always lives at ~\.local\share\plutos\bin\plutos.exe,
# so PATH, MCP settings and hooks keep working after an update. No administrator rights; no change to agent
# settings. PATH is changed only when you ask: $env:PLUTOS_PATH = '1'. $env:PLUTOS_VERSION = '1.0.1'
# installs that release instead of this one.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    # Use the candidate only with an explicit distribution URL.
    $version = '1.3.1-rc.2'
    if (-not $env:PLUTOS_DOWNLOAD) { $version = '1.3.0' }
    if ($env:PLUTOS_VERSION) { $version = $env:PLUTOS_VERSION }
    if ($version -cne '1.3.1-rc.2' -and $version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'PLUTOS_VERSION takes a version such as 1.1.0' }
    if ($env:PLUTOS_LANG -and $env:PLUTOS_LANG -cnotmatch '^[a-z]+$') { throw 'PLUTOS_LANG takes a language code such as tr' }
    $url = if ($env:PLUTOS_DOWNLOAD) { $env:PLUTOS_DOWNLOAD } else { "https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/download/v$version" }
    $name = 'plutos-windows-x64.zip'
    $base = Join-Path $HOME '.local\share\plutos'
    $dest = Join-Path $base 'bin'
    $exe = Join-Path $dest 'plutos.exe'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        Invoke-WebRequest "$url/$name" -UseBasicParsing -OutFile "$tmp/$name"
        Invoke-WebRequest "$url/SHA256SUMS" -UseBasicParsing -OutFile "$tmp/SHA256SUMS"
        $expected = (Get-Content "$tmp/SHA256SUMS" | Where-Object { $_.EndsWith("  $name") }) -split ' '
        if (!$expected -or (Get-FileHash "$tmp/$name").Hash -ne $expected[0]) { throw 'Checksum mismatch' }
        Expand-Archive -LiteralPath "$tmp/$name" -DestinationPath "$tmp/verified"
        $new = Join-Path $tmp 'verified\plutos.exe'
        $answer = & $new --version
        if ($LASTEXITCODE -or $answer -ne "plutos $version") { throw "The download is not Plutos $version" }
        New-Item -ItemType Directory -Force -Path $dest | Out-Null
        # A program set aside by an earlier update, see below.
        Get-ChildItem -LiteralPath $dest -Filter '*.old' -File -Force | ForEach-Object {
            try { Remove-Item -LiteralPath $_.FullName -Force } catch { }
        }
        if ((Test-Path -LiteralPath $exe) -and (Get-FileHash $exe).Hash -eq (Get-FileHash $new).Hash) {
            Write-Output "Already installed: $exe (plutos $version)"
        } else {
            $before = ''
            Get-ChildItem -LiteralPath "$tmp\verified" | Where-Object { $_.Name -ne 'plutos.exe' } | ForEach-Object {
                $target = Join-Path $dest $_.Name
                if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target -Recurse -Force }
                Copy-Item -LiteralPath $_.FullName -Destination $target -Recurse
            }
            if (Test-Path -LiteralPath $exe) {
                try { $before = & $exe --version } catch { }
                # Windows cannot overwrite a program that is running, but it can rename one. A session that
                # is running the old program keeps it; the file is removed here if it is free, else by the
                # next start of Plutos or the next run of this installer.
                $aside = Join-Path $dest 'plutos.old'
                if (Test-Path -LiteralPath $aside) { $aside = Join-Path $dest "plutos-$([guid]::NewGuid().ToString('N')).old" }
                Move-Item -LiteralPath $exe -Destination $aside
                try { Copy-Item -LiteralPath $new -Destination $exe } catch { Move-Item -LiteralPath $aside -Destination $exe; throw }
                try { Remove-Item -LiteralPath $aside -Force } catch { }
            } else {
                Copy-Item -LiteralPath $new -Destination $exe
            }
            if ($before) { Write-Output "Updated: $exe ($before -> plutos $version)" } else { Write-Output "Installed: $exe (plutos $version)" }
        }
        # Words of another language, for example $env:PLUTOS_LANG = 'tr'. They sit one folder above the program.
        if ($env:PLUTOS_LANG) {
            $words = "words-$($env:PLUTOS_LANG).txt"
            Invoke-WebRequest "$url/$words" -UseBasicParsing -OutFile "$tmp/$words"
            $expected = (Get-Content "$tmp/SHA256SUMS" | Where-Object { $_.EndsWith("  $words") }) -split ' '
            if (!$expected -or (Get-FileHash "$tmp/$words").Hash -ne $expected[0]) { throw 'Checksum mismatch' }
            Copy-Item -LiteralPath "$tmp/$words" -Destination (Join-Path $base $words) -Force
            Write-Output "Added: $(Join-Path $base $words)"
        }
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force
    }
    $answer = & $exe --version
    if ($LASTEXITCODE -or $answer -ne "plutos $version") { throw 'The installed program does not start' }

    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    $userPath = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    # Releases before 1.1 lived in a folder per version. Such a folder is removed once nothing names it:
    # PATH, the agent settings of this user and those of the folder this runs in are searched for its name.
    $places = @('.claude.json', '.claude\settings.json', '.claude\settings.local.json', '.codex\config.toml',
        '.codex\hooks.json', '.cursor\mcp.json', '.gemini\settings.json') | ForEach-Object { Join-Path $HOME $_ }
    $places += @('.mcp.json', '.claude\settings.json', '.claude\settings.local.json', '.codex\config.toml',
        '.codex\hooks.json', '.cursor\mcp.json', '.gemini\settings.json') | ForEach-Object { Join-Path (Get-Location).Path $_ }
    Get-ChildItem -LiteralPath $base -Directory | Where-Object { $_.Name -match '^v[0-9]' -and (Test-Path -LiteralPath (Join-Path $_.FullName 'plutos.exe')) } | ForEach-Object {
        $old = $_.FullName
        $folder = 'plutos[\\/]+' + [regex]::Escape($_.Name)
        $users = @($places | Select-Object -Unique | Where-Object { (Test-Path -LiteralPath $_ -PathType Leaf) -and (Select-String -LiteralPath $_ -Pattern ($folder + '[\\/]') -Quiet) })
        if ("$userPath;$env:Path;" -match ($folder + '[\\/]*;')) { $users += 'PATH' }
        if ($users) {
            Write-Output "Kept the old version folder $old, because these still name it:"
            $users | ForEach-Object { Write-Output "  $_" }
            Write-Output "Put $exe there instead, then run this again."
        } else {
            try {
                Remove-Item -LiteralPath $old -Recurse -Force
                Write-Output "Removed the old version folder $old (nothing found that names it)."
            } catch {
                Write-Output "Could not remove the old version folder $old yet; a program in it is still running. Run this again later."
            }
        }
    }
    $onPath = @($userPath -split ';' | ForEach-Object { $_.TrimEnd('\') }) -contains $dest
    if (!$onPath -and $env:PLUTOS_PATH -eq '1') {
        $kind = if ($userPath) { $key.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
        $key.SetValue('Path', ($userPath.TrimEnd(';') + ';' + $dest).TrimStart(';'), $kind)
        # Setting any user variable tells running programs that the environment changed.
        [Environment]::SetEnvironmentVariable('PLUTOS_PATH_ADDED', $null, 'User')
        $env:Path = $env:Path.TrimEnd(';') + ';' + $dest
        $onPath = $true
        Write-Output "Added to your PATH: $dest (new terminals see it)"
    }
    $key.Close()
    if ($onPath) {
        Write-Output 'Next, in your project folder: plutos init'
    } else {
        Write-Output "Next, in your project folder: & `"$exe`" init"
        Write-Output "To type plutos alone, run this installer again after `$env:PLUTOS_PATH = '1'"
    }
}
