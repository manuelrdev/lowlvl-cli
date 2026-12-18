# SPDX-License-Identifier: Apache-2.0
[CmdletBinding()]
param([Alias('-BinaryPath')][string]$BinaryPath, [string]$Sha256, [Alias('-out','out')][string]$OutDir)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Use this runner on Windows x64.' }
$root = if ($env:LOWLVL_HOME) { $env:LOWLVL_HOME } else { 'C:\Developer\lowlvl-cli' }
$dest = if ($OutDir) { $OutDir } else { Join-Path $root 'benchmark' }
$dest = (New-Item -ItemType Directory -Force -Path $dest).FullName
$stage = if ($env:TEMP) { $env:TEMP } else { [IO.Path]::GetTempPath() }
$tmp = New-Item -ItemType Directory -Path (Join-Path $stage ([guid]::NewGuid().ToString()))
$old = $env:LOWLVL_BENCH_ARCHIVE_BYTES
try {
    Remove-Item Env:LOWLVL_BENCH_ARCHIVE_BYTES -ErrorAction SilentlyContinue
    if ($BinaryPath) {
        $BinaryPath = (Resolve-Path -LiteralPath $BinaryPath).Path
        if ($Sha256 -and (Get-FileHash -LiteralPath $BinaryPath).Hash -ne $Sha256) { throw 'Binary hash mismatch' }
    } else {
        $base = 'https://github.com/manuelrdev/lowlvl-cli/releases/latest/download'
        $sums = (Invoke-WebRequest -UseBasicParsing "$base/checksums.txt").Content
        if ($sums -is [byte[]]) { $sums = [Text.Encoding]::ASCII.GetString($sums) }
        if ($sums -notmatch '(?m)^([0-9a-f]{64}) +((lowlvl-cli-\d+\.\d+\.\d+-x86_64-pc-windows-msvc)\.zip)\r?$') { throw 'Windows checksum missing' }
        $expected, $file, $folder = $Matches[1], $Matches[2], $Matches[3]
        $zip = Join-Path $tmp.FullName $file
        Invoke-WebRequest -UseBasicParsing "$base/$file" -OutFile $zip
        if ((Get-FileHash -Algorithm SHA256 $zip).Hash -ne $expected) { throw 'Archive hash mismatch' }
        $env:LOWLVL_BENCH_ARCHIVE_BYTES = (Get-Item $zip).Length
        Expand-Archive -LiteralPath $zip -DestinationPath $tmp.FullName
        $BinaryPath = Join-Path $tmp.FullName "$folder\lowlvl-cli.exe"
    }
    # The binary performs the local CIM queries. No device identifiers are exported.
    Push-Location $tmp.FullName
    try {
        if ((& $BinaryPath --help) -match '--out ') {
            & $BinaryPath --bench --out $dest
            if ($LASTEXITCODE) { throw 'Benchmark failed.' }
        } else {
            & $BinaryPath --bench | Out-Null
            if ($LASTEXITCODE) { throw 'Benchmark failed. Use v0.3.4 or newer.' }
            foreach ($ext in 'json','md') { Move-Item -Force "bench-windows-x64.$ext" $dest }
            Write-Host "========== Local benchmark =========="
            Write-Host "Saved JSON: $(Join-Path $dest 'bench-windows-x64.json')"
            Write-Host "Saved Markdown: $(Join-Path $dest 'bench-windows-x64.md')"
            Write-Host "Nothing was uploaded."
        }
    } finally { Pop-Location }
} finally {
    $env:LOWLVL_BENCH_ARCHIVE_BYTES = $old
    Remove-Item -Recurse -Force -LiteralPath $tmp.FullName
}
