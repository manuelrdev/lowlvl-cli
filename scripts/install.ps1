# SPDX-License-Identifier: Apache-2.0
# lowlvl-cli installer for Windows (PowerShell 5.1+ or PowerShell 7). No admin rights needed.
#
#   irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
#
# Or, to pass options, save the script and run it:
#   .\install.ps1 [-Version 0.2.0] [-InstallDir <dir>] [-ArchiveDir <dir>] [-NoPathUpdate]
#
# The zip's SHA-256 must match checksums.txt from the same release. If
# minisign.exe is on PATH, checksums.txt.minisig is verified first.
[CmdletBinding()]
param(
    [string]$Version = $env:LOWLVL_VERSION,
    [string]$InstallDir = $(if ($env:LOWLVL_INSTALL_DIR) { $env:LOWLVL_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\lowlvl-cli' }),
    [string]$ArchiveDir = $env:LOWLVL_ARCHIVE_DIR,
    [switch]$NoPathUpdate
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Repo = 'manuelrdev/lowlvl-cli'
$PubKey = 'U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens'
$Target = 'x86_64-pc-windows-msvc'

function Say([string]$msg) { Write-Host "lowlvl-cli: $msg" }
function Fail([string]$msg) { throw "lowlvl-cli: $msg" }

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

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $dest = Join-Path $InstallDir 'lowlvl-cli.exe'
    # Same name the built-in updater uses, so lowlvl-cli deletes it on its next start.
    $old = Join-Path $InstallDir '.lowlvl-cli.exe.old'
    # A running lowlvl-cli.exe cannot be overwritten but can be renamed.
    if (Test-Path $old) { Remove-Item $old -Force -ErrorAction SilentlyContinue }
    if (Test-Path $dest) { Move-Item -LiteralPath $dest -Destination $old -Force }
    try {
        Copy-Item $exe $dest
    } catch {
        if (Test-Path $old) { Move-Item -LiteralPath $old -Destination $dest -Force }
        throw
    }
    foreach ($doc in @('LICENSE', 'NOTICE', 'THIRD_PARTY_LICENSES.md', 'README.md')) {
        Copy-Item (Join-Path $src $doc) $InstallDir -Force
    }
    Say ("installed " + (& $dest --version | Select-Object -First 1) + " to $dest")

    if (-not $NoPathUpdate) {
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        $entries = @($userPath -split ';' | Where-Object { $_ })
        if ($entries -notcontains $InstallDir) {
            [Environment]::SetEnvironmentVariable('Path', (($entries + $InstallDir) -join ';'), 'User')
            $env:Path = "$env:Path;$InstallDir"
            Say "added $InstallDir to your user PATH (open a new terminal to pick it up)"
        }
    }
    Say "run 'lowlvl-cli --doctor' to check compilers, arduino-cli and USB drivers"
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
