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
# Or, to pass options, save the script and run it:
#   .\install.ps1 [-Yes] [-InstallDir <root>] [-Version 0.2.0] [-ArchiveDir <dir>]
#                 [-WithArduinoCli] [-WithFwUploader] [-NoExtras] [-NoPathUpdate]
# With `irm | iex`, use environment variables instead: LOWLVL_YES=1,
# LOWLVL_HOME=<root>, LOWLVL_WITH_ARDUINO_CLI=1, LOWLVL_WITH_FWUPLOADER=1.
#
# The zip's SHA-256 must match checksums.txt from the same release. If
# minisign.exe is on PATH, checksums.txt.minisig is verified first. Optional
# extras are checked against their own release's SHA-256 list.
[CmdletBinding()]
param(
    [string]$Version = $env:LOWLVL_VERSION,
    [string]$InstallDir = $env:LOWLVL_HOME,
    [string]$ArchiveDir = $env:LOWLVL_ARCHIVE_DIR,
    [switch]$Yes = [bool]$env:LOWLVL_YES,
    [switch]$WithArduinoCli = [bool]$env:LOWLVL_WITH_ARDUINO_CLI,
    [switch]$WithFwUploader = [bool]$env:LOWLVL_WITH_FWUPLOADER,
    [switch]$NoExtras,
    [switch]$NoPathUpdate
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
        if (-not $Version) {
            $latest = Invoke-RestMethod -UseBasicParsing -Headers $headers -Uri "https://api.github.com/repos/$Repo/releases/latest"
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

    # ---- optional: arduino-cli / arduino-fwuploader into bin\ --------------
    function Get-Tool([string]$name, [string]$repo, [string]$plat) {
        try {
            $h = @{ 'User-Agent' = 'lowlvl-cli-installer' }
            $rel = Invoke-RestMethod -UseBasicParsing -Headers $h -Uri "https://api.github.com/repos/$repo/releases/latest"
            $tag = [string]$rel.tag_name
            $tv = $tag.TrimStart('v')
            if ($tv -notmatch '^[0-9A-Za-z.+-]+$') { Say "unexpected $name release '$tag'; skipping"; return }
            $zip = "${name}_${tv}_$plat.zip"
            $base = "https://github.com/$repo/releases/download/$tag"
            Say "downloading $zip"
            Invoke-WebRequest -UseBasicParsing -Headers $h -Uri "$base/$zip" -OutFile (Join-Path $tmp $zip)
            Invoke-WebRequest -UseBasicParsing -Headers $h -Uri "$base/$tv-checksums.txt" -OutFile (Join-Path $tmp "$name-sums.txt")
            $want = $null
            foreach ($line in Get-Content (Join-Path $tmp "$name-sums.txt")) {
                $p = $line -split '\s+'
                if ($p.Count -ge 2 -and $p[1] -eq $zip) { $want = $p[0].ToLowerInvariant() }
            }
            $got = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $zip)).Hash.ToLowerInvariant()
            if (-not $want -or $want -ne $got) { Say "SHA-256 mismatch for $zip; not installing $name"; return }
            $x = Join-Path $tmp "$name.x"
            Expand-Archive -Path (Join-Path $tmp $zip) -DestinationPath $x -Force
            $found = Get-ChildItem $x -Recurse -Filter "$name.exe" | Select-Object -First 1
            if (-not $found) { Say "$zip has no $name.exe; skipping"; return }
            Install-Exe $found.FullName $Bin "$name.exe"
            Say "installed $name $tv to $Bin (sha256 ok)"
        } catch {
            Say "could not install ${name}: $($_.Exception.Message); skipping"
        }
    }
    $arm = $env:PROCESSOR_ARCHITECTURE -eq 'ARM64'
    $wantCli = [bool]$WithArduinoCli
    $wantFw = [bool]$WithFwUploader
    if (-not $NoExtras -and -not $wantCli -and -not $wantFw -and $Interactive) {
        $haveCli = (Test-Path (Join-Path $Bin 'arduino-cli.exe')) -or (Get-Command arduino-cli -ErrorAction SilentlyContinue)
        if ($haveCli) {
            $wantCli = (Ask "Update arduino-cli in $Bin to the latest release? [y/N]" 'N') -match '^[Yy]'
        } else {
            $wantCli = (Ask "Download arduino-cli (needed for Arduino boards) into ${Bin}? [Y/n]" 'Y') -notmatch '^[Nn]'
        }
        $wantFw = (Ask 'Download arduino-fwuploader (Wi-Fi/BLE module firmware updates for Uno R4 WiFi, MKR, Nano 33 IoT...)? [y/N]' 'N') -match '^[Yy]'
    }
    if ($NoExtras) { $wantCli = $false; $wantFw = $false }
    if ($wantCli) { Get-Tool 'arduino-cli' 'arduino/arduino-cli' $(if ($arm) { 'Windows_ARM64' } else { 'Windows_64bit' }) }
    if ($wantFw) { Get-Tool 'arduino-fwuploader' 'arduino/arduino-fwuploader' 'Windows_64bit' }

    # ---- PATH ----------------------------------------------------------------
    if (-not $NoPathUpdate) {
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        $entries = @($userPath -split ';' | Where-Object { $_ })
        # an older install in the previous default folder would shadow this one
        $legacy = Join-Path $env:LOCALAPPDATA 'Programs\lowlvl-cli'
        if ($entries -contains $legacy) {
            $entries = @($entries | Where-Object { $_ -ne $legacy })
            Say "removed the old install folder $legacy from your PATH (its files are left in place)"
        }
        if ($entries -notcontains $Bin) { $entries += $Bin }
        [Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')
        if (($env:Path -split ';') -notcontains $Bin) { $env:Path = "$Bin;$env:Path" }
        Say "$Bin is on your user PATH (open a new terminal to pick it up)"
    }
    Say "settings: $Root\config   sketches: $Root\sketches   Arduino cores: $Root\arduino-data"
    Say "run 'lowlvl-cli --doctor' to check compilers, arduino-cli and USB drivers"
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
