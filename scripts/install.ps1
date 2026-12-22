# SPDX-License-Identifier: Apache-2.0
# lowlvl-cli installer for Windows (PowerShell 5.1+ or PowerShell 7). No admin rights needed.
#
#   irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
#
# Everything goes into one folder, <Developer>\lowlvl-cli\:
#   bin\ config\ themes\ arduino-data\ sketches\ logs\
# C:\Developer is used when it exists; otherwise you are asked whether to create
# it (default yes) or which folder to use instead.
#
# What it installs (skipping whatever is already there):
#   required  lowlvl-cli, arduino-cli, arduino-fwuploader (bin\), an arduino-cli
#             config that keeps cores in arduino-data\, and a C/C++ toolchain:
#             WinLibs (GCC + LLVM/Clang: gcc, g++, clang, clangd, clang-format,
#             clang-tidy, gdb), about 420 MB, unpacked into tools\mingw64
#   optional  cppcheck, OpenOCD, PlatformIO Core, starter board cores, lowlvl
#             (the Learning Roadmap) (a menu)
# Nothing needs administrator rights, except cppcheck's own installer (winget
# may show a UAC prompt; decline it to skip).
#
# Or, to pass options, save the script and run it:
#   .\install.ps1 [-Yes] [-AllOptional] [-InstallDir <root>] [-Version 0.3.0]
#                 [-ArchiveDir <dir>] [-NoExtras] [-NoDeps] [-NoPathUpdate]
#   -Yes           ask nothing: required components only
#   -AllOptional   also install every optional add-on
#   -NoExtras      skip the optional add-ons (no menu)
#   -NoDeps        only lowlvl-cli and the folder layout (offline use)
#   -NoPathUpdate  leave your user PATH and LOWLVL_HOME alone
#   -WithToolchain install WinLibs even if another C/C++ toolchain is found
#   -WithLearn     also install lowlvl (exercises of the Learning Roadmap)
#   -DesktopIcon   also create Desktop and Start Menu shortcuts (asked otherwise)
# With `irm | iex`, use environment variables instead: LOWLVL_YES=1,
# LOWLVL_HOME=<root>, LOWLVL_ALL_OPTIONAL=1, LOWLVL_NO_DEPS=1, LOWLVL_DESKTOP_ICON=1,
# LOWLVL_WITH_LEARN=1.
#
# The zip's SHA-256 must match checksums.txt from the same release. If
# minisign.exe is on PATH, checksums.txt.minisig is verified first. Every other
# download is checked against the SHA-256 its publisher lists (pinned here for
# WinLibs).
[CmdletBinding()]
param(
    [string]$Version = $env:LOWLVL_VERSION,
    [string]$InstallDir = $env:LOWLVL_HOME,
    [string]$ArchiveDir = $env:LOWLVL_ARCHIVE_DIR,
    [switch]$Yes = [bool]$env:LOWLVL_YES,
    [switch]$AllOptional = [bool]$env:LOWLVL_ALL_OPTIONAL,
    [switch]$NoDeps = [bool]$env:LOWLVL_NO_DEPS,
    # install WinLibs even when clang/gcc, clangd and clang-format are found already
    [switch]$WithToolchain = [bool]$env:LOWLVL_WITH_TOOLCHAIN,
    # accepted for older command lines: both tools are always installed now
    [switch]$WithArduinoCli,
    [switch]$WithFwUploader,
    [switch]$WithLearn = [bool]$env:LOWLVL_WITH_LEARN,
    [switch]$NoExtras,
    [switch]$NoPathUpdate,
    [switch]$DesktopIcon = [bool]$env:LOWLVL_DESKTOP_ICON
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Repo = 'manuelrdev/lowlvl-cli'
$PubKey = 'U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens'
$Target = 'x86_64-pc-windows-msvc'

function Say([string]$msg) { Write-Host "lowlvl-cli: $msg" }
function Fail([string]$msg) { throw "lowlvl-cli: $msg" }

# Questions only when someone can answer them (not -Yes, not CI / -NonInteractive).
$Interactive = (-not $Yes) -and [Environment]::UserInteractive -and
    -not ([Environment]::GetCommandLineArgs() | Where-Object { $_ -like '-NonI*' })
function Ask([string]$prompt, [string]$default) {
    if (-not $Interactive) { return $default }
    try { $a = Read-Host $prompt } catch { return $default }
    if ([string]::IsNullOrWhiteSpace($a)) { return $default }
    return $a.Trim().Trim('"')
}
function Resolve-Root([string]$path) {
    if ($path -match '^~([\\/]|$)') { $path = $env:USERPROFILE + $path.Substring(1) }
    return [IO.Path]::GetFullPath($path)
}
function New-Dir([string]$path) {
    New-Item -ItemType Directory -Force -Path $path -ErrorAction Stop | Out-Null
}
# Rename-swap: a running .exe cannot be overwritten but can be renamed. Same
# leftover name the built-in updater uses, so lowlvl-cli deletes it on start.
function Install-Exe([string]$src, [string]$dir, [string]$name) {
    $dest = Join-Path $dir $name
    $old = Join-Path $dir ".$name.old"
    if (Test-Path $old) { Remove-Item $old -Force -ErrorAction SilentlyContinue }
    if (Test-Path $dest) { Move-Item -LiteralPath $dest -Destination $old -Force }
    try {
        Copy-Item $src $dest
    } catch {
        if (Test-Path $old) { Move-Item -LiteralPath $old -Destination $dest -Force }
        throw
    }
}

# Windows PowerShell 5.1 defaults to TLS 1.0.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
    Say 'ARM64 Windows: installing the x64 build (runs under Windows emulation).'
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("lowlvl-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    if ($Version) { $Version = $Version.TrimStart('v') }

    if ($ArchiveDir) {
        if (-not $Version) {
            $found = Get-ChildItem -Path $ArchiveDir -Filter "lowlvl-cli-*-$Target.zip" | Select-Object -First 1
            if (-not $found) { Fail "no lowlvl-cli-*-$Target.zip in $ArchiveDir" }
            $Version = $found.Name.Substring('lowlvl-cli-'.Length, $found.Name.Length - 'lowlvl-cli-'.Length - "-$Target.zip".Length)
        }
        $archive = "lowlvl-cli-$Version-$Target.zip"
        Copy-Item (Join-Path $ArchiveDir $archive), (Join-Path $ArchiveDir 'checksums.txt') $tmp
        $sig = Join-Path $ArchiveDir 'checksums.txt.minisig'
        if (Test-Path $sig) { Copy-Item $sig $tmp }
    } else {
        if ($Repo.Contains('[YOUR_')) { Fail 'this installer was not configured with a repository (run scripts/set-identity.sh)' }
        $headers = @{ 'User-Agent' = 'lowlvl-cli-installer' }
        # GitHub's API rate limit is per IP; CI passes its token (sent to api.github.com only)
        $apiHeaders = $headers.Clone()
        if ($env:GITHUB_TOKEN) { $apiHeaders['Authorization'] = "Bearer $env:GITHUB_TOKEN" }
        if (-not $Version) {
            $latest = Invoke-RestMethod -UseBasicParsing -Headers $apiHeaders -Uri "https://api.github.com/repos/$Repo/releases/latest"
            $Version = ([string]$latest.tag_name).TrimStart('v')
        }
        if ($Version -notmatch '^[0-9A-Za-z.+-]+$') { Fail "invalid version '$Version'" }
        $archive = "lowlvl-cli-$Version-$Target.zip"
        $base = "https://github.com/$Repo/releases/download/v$Version"
        Say "downloading $archive"
        foreach ($name in @($archive, 'checksums.txt')) {
            Invoke-WebRequest -UseBasicParsing -Headers $headers -Uri "$base/$name" -OutFile (Join-Path $tmp $name)
        }
        try {
            Invoke-WebRequest -UseBasicParsing -Headers $headers -Uri "$base/checksums.txt.minisig" -OutFile (Join-Path $tmp 'checksums.txt.minisig')
        } catch { }
    }

    $sums = Join-Path $tmp 'checksums.txt'
    if (Get-Command minisign -ErrorAction SilentlyContinue) {
        if ($PubKey.Contains('[MINISIGN')) {
            Say 'warning: no release key pinned in this installer; skipping signature check'
        } else {
            # Post-quantum (SLH-DSA, "U0...") release keys need minisign 2.0 or newer.
            $major = 0
            $ver = (& minisign -v 2>$null | Select-Object -First 1)
            if ($ver -match '^minisign (\d+)') { $major = [int]$Matches[1] }
            if ($PubKey.StartsWith('U0') -and $major -lt 2) {
                Say 'note: your minisign is older than 2.0 and cannot check this release''s post-quantum signature; skipping it'
            } else {
                if (-not (Test-Path "$sums.minisig")) { Fail 'release has no checksums.txt.minisig' }
                & minisign -Vq -P $PubKey -m $sums -x "$sums.minisig"
                if ($LASTEXITCODE -ne 0) { Fail 'SIGNATURE CHECK FAILED for checksums.txt; not installing' }
                Say 'signature ok'
            }
        }
    } else {
        Say "note: install minisign (e.g. 'scoop install minisign') to also verify the release signature (needs 2.0+)"
    }

    $expected = $null
    foreach ($line in Get-Content $sums) {
        $parts = $line -split '\s+'
        if ($parts.Count -ge 2 -and $parts[1].TrimStart('*') -eq $archive) { $expected = $parts[0].ToLowerInvariant() }
    }
    if (-not $expected) { Fail "$archive is not listed in checksums.txt" }
    $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $archive)).Hash.ToLowerInvariant()
    if ($expected -ne $actual) { Fail "SHA-256 mismatch for $archive (expected $expected, got $actual)" }
    Say 'sha256 ok'

    Expand-Archive -Path (Join-Path $tmp $archive) -DestinationPath $tmp -Force
    $src = Join-Path $tmp "lowlvl-cli-$Version-$Target"
    $exe = Join-Path $src 'lowlvl-cli.exe'
    if (-not (Test-Path $exe)) { Fail 'archive does not contain lowlvl-cli.exe' }

    # ---- legacy: binary only (old LOWLVL_INSTALL_DIR) --------------------
    if ($env:LOWLVL_INSTALL_DIR -and -not $InstallDir) {
        New-Dir $env:LOWLVL_INSTALL_DIR
        Install-Exe $exe $env:LOWLVL_INSTALL_DIR 'lowlvl-cli.exe'
        Say "installed to $(Join-Path $env:LOWLVL_INSTALL_DIR 'lowlvl-cli.exe')"
        return
    }

    # ---- choose the Developer folder ---------------------------------------
    $RootDev = Join-Path $env:SystemDrive 'Developer'
    $HomeDev = Join-Path $env:USERPROFILE 'Developer\lowlvl-cli'
    if ($InstallDir) {
        $Root = Resolve-Root $InstallDir
    } elseif (Test-Path -LiteralPath $RootDev -PathType Container) {
        $Root = Join-Path $RootDev 'lowlvl-cli'
        Say "found $RootDev; installing to $Root"
    } else {
        $answer = Ask "Folder '$RootDev' was not found on your local disk. Create '$RootDev' and save lowlvl-cli and all project/SDK files there for easy access? [Y/n]" 'Y'
        if ($answer -match '^[Nn]') {
            $Root = Resolve-Root (Ask "Folder to use instead [$HomeDev]" $HomeDev)
        } else {
            $Root = Join-Path $RootDev 'lowlvl-cli'
        }
    }
    $made = $false
    while (-not $made) {
        try {
            foreach ($d in @('bin', 'config', 'themes', 'arduino-data', 'sketches', 'logs')) { New-Dir (Join-Path $Root $d) }
            $made = $true
        } catch {
            Say "cannot create folders in $Root ($($_.Exception.Message))"
            if (-not $Interactive) {
                if ($Root -eq $HomeDev) { throw }
                $Root = $HomeDev
                Say "using $Root instead"
            } else {
                $Root = Resolve-Root (Ask "Folder to use instead [$HomeDev]" $HomeDev)
            }
        }
    }
    $Bin = Join-Path $Root 'bin'
    Install-Exe $exe $Bin 'lowlvl-cli.exe'
    foreach ($doc in @('LICENSE', 'NOTICE', 'THIRD_PARTY_LICENSES.md', 'README.md')) {
        Copy-Item (Join-Path $src $doc) $Bin -Force
    }
    $dest = Join-Path $Bin 'lowlvl-cli.exe'
    Say ("installed " + (& $dest --version | Select-Object -First 1) + " to $dest")

    # the `lowlvl` program: lessons and exercises of the Learning Roadmap
    function Install-Learn {
        $zip = "lowlvl-learn-$Version-$Target.zip"
        $want = $null
        foreach ($line in Get-Content $sums) {
            $parts = $line -split '\s+'
            if ($parts.Count -ge 2 -and $parts[1].TrimStart('*') -eq $zip) { $want = $parts[0].ToLowerInvariant() }
        }
        if (-not $want) { Fail "release $Version does not contain lowlvl-learn yet; see https://github.com/$Repo/blob/main/learn/STUDENT_QUICKSTART.md" }
        $file = Join-Path $tmp $zip
        if ($ArchiveDir) {
            Copy-Item (Join-Path $ArchiveDir $zip) $file
        } else {
            Say "downloading $zip"
            Invoke-WebRequest -UseBasicParsing -Headers $headers -Uri "$base/$zip" -OutFile $file
        }
        $got = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant()
        if ($want -ne $got) { Fail "SHA-256 mismatch for $zip (expected $want, got $got)" }
        Expand-Archive -Path $file -DestinationPath $tmp -Force
        $from = Join-Path $tmp "lowlvl-learn-$Version-$Target"
        Install-Exe (Join-Path $from 'lowlvl.exe') $Bin 'lowlvl.exe'
        $lowlvl = Join-Path $Bin 'lowlvl.exe'
        Say ("installed " + (& $lowlvl --version | Select-Object -First 1) + " to $lowlvl (lessons: CC BY-NC-SA 4.0, non-commercial use)")
    }
    if ($WithLearn) {
        try { Install-Learn } catch { Say "lowlvl was not installed; everything else continues: $($_.Exception.Message)" }
    }

    # Bring an existing config and custom themes along (copied, never moved).
    $oldCfg = Join-Path $env:APPDATA 'lowlvl-cli'
    $newCfg = Join-Path $Root 'config\config.toml'
    if (-not (Test-Path $newCfg) -and (Test-Path (Join-Path $oldCfg 'config.toml'))) {
        Copy-Item (Join-Path $oldCfg 'config.toml') $newCfg
        Say "copied your settings from $oldCfg"
    }
    $oldThemes = Join-Path $oldCfg 'themes'
    if (Test-Path $oldThemes) {
        Get-ChildItem $oldThemes -Filter '*.toml' | ForEach-Object {
            $t = Join-Path $Root "themes\$($_.Name)"
            if (-not (Test-Path $t)) { Copy-Item $_.FullName $t }
        }
    }

    $H = @{ 'User-Agent' = 'lowlvl-cli-installer' }
    $ApiH = $H.Clone()
    if ($env:GITHUB_TOKEN) { $ApiH['Authorization'] = "Bearer $env:GITHUB_TOKEN" }
    $Tools = Join-Path $Root 'tools'
    function ConvertTo-TomlArray([string[]]$Values) {
        if (-not $Values -or $Values.Count -eq 0) { return '[]' }
        $items = foreach ($value in $Values) {
            '"' + $value.Replace('\', '\\').Replace('"', '\"') + '"'
        }
        return '[' + ($items -join ', ') + ']'
    }
    function Record-Installed {
        param(
            [string]$Id,
            [string[]]$Files,
            [string[]]$DependsOn = @(),
            [string[]]$SharedGroups = @()
        )
        if (-not $Files -or $Files.Count -eq 0) { return }
        $manifest = Join-Path $Root 'config\installed-manifest.toml'
        $existing = if (Test-Path $manifest) { [IO.File]::ReadAllText($manifest) } else { '' }
        $header = "[dependencies.`"$Id`"]"
        $unquotedHeader = "[dependencies.$Id]"
        if ($existing -match "(?m)^$([regex]::Escape($header))\s*$" -or
            $existing -match "(?m)^$([regex]::Escape($unquotedHeader))\s*$") { return }
        $block = @(
            $header
            "files = $(ConvertTo-TomlArray $Files)"
            "depends_on = $(ConvertTo-TomlArray $DependsOn)"
            "shared_groups = $(ConvertTo-TomlArray $SharedGroups)"
        ) -join "`r`n"
        $temp = "$manifest.tmp.$PID"
        $content = $existing.TrimEnd() + "`r`n`r`n" + $block + "`r`n"
        [IO.File]::WriteAllText($temp, $content, [System.Text.UTF8Encoding]::new($false))
        Move-Item -LiteralPath $temp -Destination $manifest -Force
    }
    function Register-WinLibs {
        foreach ($id in @('clang', 'clang++', 'gcc', 'g++', 'clangd', 'clang-format', 'clang-tidy', 'gdb')) {
            Record-Installed -Id $id -Files @('tools/mingw64') -SharedGroups @('winlibs')
        }
    }
    function Get-Sha([string]$file) { (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant() }
    # curl.exe (Windows 10 1803+) shows progress and is fast; IWR is the fallback
    function Get-File([string]$url, [string]$out, [switch]$Big) {
        $curl = Get-Command curl.exe -ErrorAction SilentlyContinue
        if ($curl) {
            $a = @('--proto', '=https', '--tlsv1.2', '-fL', '--retry', '3', '-o', $out, $url)
            if ($Big -and $Interactive) { $a = @('--progress-bar') + $a } else { $a = @('-sS') + $a }
            & $curl.Source @a
            if ($LASTEXITCODE -ne 0) { throw "download failed: $url" }
        } else {
            Invoke-WebRequest -UseBasicParsing -Headers $H -Uri $url -OutFile $out
        }
    }
    function Expand-Zip([string]$zip, [string]$dest) {
        New-Dir $dest
        # bsdtar (Windows 10 1803+) is many times faster than Expand-Archive
        $tar = Join-Path $env:SystemRoot 'System32\tar.exe'
        if (Test-Path $tar) {
            & $tar -xf $zip -C $dest
            if ($LASTEXITCODE -eq 0) { return }
        }
        Expand-Archive -Path $zip -DestinationPath $dest -Force
    }
    function Have([string]$name) {
        foreach ($d in @($Bin) + @(Get-ChildItem $Tools -Directory -ErrorAction SilentlyContinue | ForEach-Object { Join-Path $_.FullName 'bin' })) {
            if (Test-Path (Join-Path $d "$name.exe")) { return $true }
        }
        return [bool](Get-Command "$name.exe" -ErrorAction SilentlyContinue)
    }

    # ---- arduino-cli / arduino-fwuploader into bin\ ---------------------------
    function Get-Tool([string]$name, [string]$repo, [string]$plat) {
        if (Test-Path (Join-Path $Bin "$name.exe")) {
            if ($name -eq 'arduino-fwuploader') {
                Record-Installed -Id $name -Files @("bin/$name.exe") -DependsOn @('arduino-cli')
            } else {
                Record-Installed -Id $name -Files @("bin/$name.exe")
            }
            Say "${name}: already in $Bin"
            return
        }
        try {
            $rel = Invoke-RestMethod -UseBasicParsing -Headers $ApiH -Uri "https://api.github.com/repos/$repo/releases/latest"
            $tag = [string]$rel.tag_name
            $tv = $tag.TrimStart('v')
            if ($tv -notmatch '^[0-9A-Za-z.+-]+$') { Say "unexpected $name release '$tag'; skipping"; return }
            $zip = "${name}_${tv}_$plat.zip"
            $base = "https://github.com/$repo/releases/download/$tag"
            Say "downloading $zip"
            Get-File "$base/$zip" (Join-Path $tmp $zip)
            Get-File "$base/$tv-checksums.txt" (Join-Path $tmp "$name-sums.txt")
            $want = $null
            foreach ($line in Get-Content (Join-Path $tmp "$name-sums.txt")) {
                $p = $line -split '\s+'
                if ($p.Count -ge 2 -and $p[1] -eq $zip) { $want = $p[0].ToLowerInvariant() }
            }
            if (-not $want -or $want -ne (Get-Sha (Join-Path $tmp $zip))) { Say "SHA-256 mismatch for $zip; not installing $name"; return }
            $x = Join-Path $tmp "$name.x"
            Expand-Zip (Join-Path $tmp $zip) $x
            $found = Get-ChildItem $x -Recurse -Filter "$name.exe" | Select-Object -First 1
            if (-not $found) { Say "$zip has no $name.exe; skipping"; return }
            Install-Exe $found.FullName $Bin "$name.exe"
            if ($name -eq 'arduino-fwuploader') {
                Record-Installed -Id $name -Files @("bin/$name.exe") -DependsOn @('arduino-cli')
            } else {
                Record-Installed -Id $name -Files @("bin/$name.exe")
            }
            Say "installed $name $tv (sha256 ok)"
        } catch {
            Say "could not install ${name}: $($_.Exception.Message)"
        }
    }

    # WinLibs: GCC + LLVM for Windows in one portable zip (github.com/brechtsanders/winlibs_mingw).
    # Pinned build; the SHA-256 is the one published with that release.
    $WinLibsTag = '16.2.0posix-23.1.3-14.0.0-ucrt-r3'
    $WinLibsZip = 'winlibs-x86_64-posix-seh-gcc-16.2.0-llvm-23.1.3-mingw-w64ucrt-14.0.0-r3.zip'
    $WinLibsSha = '1f04e482797dc5f71fe2875cf2b743bfb9f5fd1de0955fdd3118438c0432ba5f'
    function Get-WinLibs {
        $mingw = Join-Path $Tools 'mingw64'
        if (Test-Path (Join-Path $mingw 'bin\clang-format.exe')) {
            Register-WinLibs
            Say "C/C++ toolchain: already in $mingw"
            return
        }
        Say "downloading WinLibs GCC 16.2 + LLVM 23.1 (424 MB, one-time; gcc, g++, clang, clangd, clang-format, clang-tidy, gdb)"
        $zip = Join-Path $tmp $WinLibsZip
        Get-File "https://github.com/brechtsanders/winlibs_mingw/releases/download/$WinLibsTag/$WinLibsZip" $zip -Big
        if ((Get-Sha $zip) -ne $WinLibsSha) { Say "SHA-256 mismatch for $WinLibsZip; not installing it"; return }
        Say 'sha256 ok; unpacking (a minute or two)'
        $x = Join-Path $tmp 'winlibs.x'
        Expand-Zip $zip $x
        if (Test-Path $mingw) { Remove-Item -Recurse -Force $mingw }
        New-Dir $Tools
        Move-Item (Join-Path $x 'mingw64') $mingw
        Register-WinLibs
        Say "installed the C/C++ toolchain into $mingw"
    }

    $arm = $env:PROCESSOR_ARCHITECTURE -eq 'ARM64'
    if ($NoDeps) {
        Say '-NoDeps: skipped arduino-cli, the C/C++ tools and add-ons'
    } else {
        Say '-- required components --'
        Get-Tool 'arduino-cli' 'arduino/arduino-cli' $(if ($arm) { 'Windows_ARM64' } else { 'Windows_64bit' })
        Get-Tool 'arduino-fwuploader' 'arduino/arduino-fwuploader' 'Windows_64bit'

        $cli = Join-Path $Bin 'arduino-cli.exe'
        $cliCfg = Join-Path $Root 'arduino-data\arduino-cli.yaml'
        if (Test-Path $cli) {
            $env:ARDUINO_DIRECTORIES_DATA = Join-Path $Root 'arduino-data'
            $env:ARDUINO_DIRECTORIES_DOWNLOADS = Join-Path $Root 'arduino-data\staging'
            $env:ARDUINO_DIRECTORIES_USER = Join-Path $Root 'sketches'
            if (-not (Test-Path $cliCfg)) {
                & $cli config init --dest-file $cliCfg | Out-Null
                & $cli config set directories.data $env:ARDUINO_DIRECTORIES_DATA --config-file $cliCfg
                & $cli config set directories.downloads $env:ARDUINO_DIRECTORIES_DOWNLOADS --config-file $cliCfg
                & $cli config set directories.user $env:ARDUINO_DIRECTORIES_USER --config-file $cliCfg
                Say "arduino-cli: config in $cliCfg"
            }
            $env:ARDUINO_CONFIG_FILE = $cliCfg
            Say 'arduino-cli: updating the board index'
            & $cli core update-index 2>&1 | Out-Null
            if ($LASTEXITCODE -ne 0) { Say 'arduino-cli: index update failed (offline?); lowlvl-cli retries later' }
        }

        if (-not $WithToolchain -and (Have 'clangd') -and (Have 'clang-format') -and (Have 'clang-tidy') -and ((Have 'gcc') -or (Have 'clang'))) {
            Say 'C/C++ toolchain: found clang/gcc, clangd, clang-format and clang-tidy'
        } else {
            try { Get-WinLibs } catch { Say "could not install the C/C++ toolchain: $($_.Exception.Message)" }
        }

        # ---- optional add-ons ---------------------------------------------------
        function Get-OpenOcd {
            $v = '0.12.0-7'
            if (Test-Path (Join-Path $Tools 'openocd\bin\openocd.exe')) {
                Record-Installed -Id openocd -Files @('tools/openocd')
                Say 'openocd: already installed'
                return
            }
            $zip = "xpack-openocd-$v-win32-x64.zip"
            $base = "https://github.com/xpack-dev-tools/openocd-xpack/releases/download/v$v"
            Say "downloading $zip (xPack OpenOCD)"
            Get-File "$base/$zip" (Join-Path $tmp $zip)
            Get-File "$base/$zip.sha" (Join-Path $tmp "$zip.sha")
            $want = ((Get-Content (Join-Path $tmp "$zip.sha") | Select-Object -First 1) -split '\s+')[0].ToLowerInvariant()
            if ($want -ne (Get-Sha (Join-Path $tmp $zip))) { Say "SHA-256 mismatch for $zip"; return }
            $x = Join-Path $tmp 'openocd.x'
            Expand-Zip (Join-Path $tmp $zip) $x
            $dest = Join-Path $Tools 'openocd'
            if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
            Move-Item (Join-Path $x "xpack-openocd-$v") $dest
            Record-Installed -Id openocd -Files @('tools/openocd')
            Say "installed OpenOCD $v into $dest (sha256 ok)"
        }
        function Get-Pio {
            $py = Get-Command py.exe -ErrorAction SilentlyContinue
            if (-not $py) { $py = Get-Command python.exe -ErrorAction SilentlyContinue }
            if (-not $py) { Say 'PlatformIO needs Python 3 (python.org or: winget install Python.Python.3.13)'; return }
            $venv = Join-Path $Tools 'platformio'
            if (Test-Path (Join-Path $venv 'Scripts\pio.exe')) {
                Record-Installed -Id pio -Files @('tools/platformio')
                Say 'pio: already installed'
                return
            }
            Say "installing PlatformIO Core into $venv"
            & $py.Source -m venv $venv
            & (Join-Path $venv 'Scripts\python.exe') -m pip install -q --disable-pip-version-check platformio
            if ($LASTEXITCODE -eq 0) {
                Record-Installed -Id pio -Files @('tools/platformio')
                Say 'installed PlatformIO Core'
            } else { Say 'PlatformIO install failed' }
        }
        function Get-Cores([string]$letters) {
            if (-not (Test-Path $cli)) { Say 'starter cores need arduino-cli'; return }
            if ($letters -match 'e') {
                & $cli config add board_manager.additional_urls 'https://espressif.github.io/arduino-esp32/package_esp32_index.json' --config-file $cliCfg 2>$null
                & $cli core update-index 2>&1 | Out-Null
            }
            foreach ($c in $letters.ToCharArray()) {
                $core = switch ($c) { 'a' { 'arduino:avr' } 'r' { 'arduino:renesas_uno' } 'e' { 'esp32:esp32' } default { $null } }
                if (-not $core) { continue }
                Say "installing board core $core"
                & $cli core install $core
                if ($LASTEXITCODE -ne 0) { Say "$core failed; try again from the Boards Manager" }
            }
        }
        function Add-On([string]$n) {
            switch ($n) {
                '1' {
                    if (Get-Command winget.exe -ErrorAction SilentlyContinue) {
                        Say 'cppcheck: running winget (its installer may ask for administrator approval; decline to skip)'
                        & winget.exe install --id Cppcheck.Cppcheck -e --accept-source-agreements --accept-package-agreements
                    } else { Say 'cppcheck: get it from https://cppcheck.sourceforge.io/' }
                }
                '2' {
                    try { Get-OpenOcd } catch { Say "openocd: $($_.Exception.Message)" }
                    Say 'gdb: included with the C/C++ toolchain (tools\mingw64\bin\gdb.exe)'
                }
                '3' { try { Get-Pio } catch { Say "pio: $($_.Exception.Message)" } }
                '4' {
                    $cores = 'are'
                    if ($Interactive -and -not $AllOptional) {
                        $cores = Ask 'Cores: a = Arduino AVR (Uno, Nano, Mega), r = Uno R4, e = ESP32 / XIAO ESP32. Letters [are]' 'are'
                    }
                    Get-Cores $cores
                }
                '5' { try { Install-Learn } catch { Say "lowlvl was not installed: $($_.Exception.Message)" } }
                default { Say "ignoring '$n'" }
            }
        }
        $picks = @()
        if ($AllOptional) {
            $picks = @('1', '2', '3', '4', '5')
        } elseif (-not $NoExtras -and $Interactive) {
            Write-Host ''
            Write-Host 'Optional add-ons (type numbers separated by spaces, a = all, Enter = skip):'
            Write-Host '  1  cppcheck        Extra C/C++ static bug scanner (alternative/companion to clang-tidy).'
            Write-Host '  2  gdb / openocd   Hardware step-by-step debugger for Uno R4, ESP32-S3, RP2040 and SAMD boards.'
            Write-Host '  3  PlatformIO Core Optional bridge to run native pio builds/tests on existing PlatformIO projects.'
            Write-Host '  4  Starter cores   Pre-install Arduino AVR, Uno R4 (renesas_uno) or ESP32 right now.'
            Write-Host '  5  lowlvl          Learning Roadmap: ten levels of electronics and firmware exercises.'
            $ans = Ask '>' ''
            if ($ans -match '^[Aa]') { $picks = @('1', '2', '3', '4', '5') } else { $picks = @($ans -split '[\s,]+' | Where-Object { $_ }) }
        }
        foreach ($n in $picks) { Add-On $n }
    }

    # ---- user environment: PATH + LOWLVL_HOME ----------------------------------
    if (-not $NoPathUpdate) {
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        $entries = @($userPath -split ';' | Where-Object { $_ })
        # an older install in the previous default folder would shadow this one
        $legacy = Join-Path $env:LOCALAPPDATA 'Programs\lowlvl-cli'
        if ($entries -contains $legacy) {
            $entries = @($entries | Where-Object { $_ -ne $legacy })
            Say "removed the old install folder $legacy from your PATH (its files are left in place)"
        }
        $add = @($Bin)
        foreach ($t in @('mingw64\bin', 'openocd\bin', 'platformio\Scripts')) {
            $d = Join-Path $Tools $t
            if (Test-Path $d) { $add += $d }
        }
        foreach ($d in $add) {
            if ($entries -notcontains $d) { $entries += $d }
            if (($env:Path -split ';') -notcontains $d) { $env:Path = "$d;$env:Path" }
        }
        [Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')
        [Environment]::SetEnvironmentVariable('LOWLVL_HOME', $Root, 'User')
        Say "LOWLVL_HOME and your user PATH now point at $Root (open a new terminal to pick them up)"
    }
    Say "settings: $Root\config   sketches: $Root\sketches   Arduino cores: $Root\arduino-data"
    if (Test-Path (Join-Path $Bin 'arduino-cli.exe')) {
        Record-Installed -Id arduino-cli -Files @('bin/arduino-cli.exe')
    }
    if (Test-Path (Join-Path $Bin 'arduino-fwuploader.exe')) {
        Record-Installed -Id arduino-fwuploader -Files @('bin/arduino-fwuploader.exe') -DependsOn @('arduino-cli')
    }
    foreach ($t in @('clang', 'clang++', 'gcc', 'g++', 'clangd', 'clang-format', 'clang-tidy', 'gdb')) {
        if (Test-Path (Join-Path $Tools "mingw64\bin\$t.exe")) {
            Register-WinLibs
            break
        }
    }
    if (Test-Path (Join-Path $Tools 'openocd\bin\openocd.exe')) {
        Record-Installed -Id openocd -Files @('tools/openocd')
    }
    if (Test-Path (Join-Path $Tools 'platformio\Scripts\pio.exe')) {
        Record-Installed -Id pio -Files @('tools/platformio')
    }
    # Desktop + Start Menu shortcuts that open lowlvl-cli in Windows Terminal.
    if (-not $DesktopIcon -and (Ask 'Create a desktop icon for lowlvl-cli? [y/N]' 'n') -match '^[Yy]') {
        $DesktopIcon = $true
    }
    if ($DesktopIcon) {
        & $dest --install-desktop-icon
        if ($LASTEXITCODE -ne 0) { Say 'desktop icon skipped (run: lowlvl-cli --install-desktop-icon)' }
    }
    Say '-- environment doctor --'
    $env:LOWLVL_HOME = $Root
    & $dest --doctor | Select-Object -Last 30 | ForEach-Object { Write-Host $_ }
    $global:LASTEXITCODE = 0
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
