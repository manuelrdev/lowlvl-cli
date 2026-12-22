#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Build the release archive of a GUI app (lowlvl-desktop or lowlvl-sim) for
# one target.
#
#   scripts/package-desktop.sh <target-triple> <version> <path-to-binary> <out-dir> [app]
#
# Produces <out-dir>/<app>-<version>-<target>.tar.gz (.zip on Windows).
# macOS archives hold a signed <app>.app (so they are built on a Mac); Linux archives add a .desktop entry and
# icon; Windows archives add a script that makes a desktop shortcut. The
# bundled font's licence is included. <app> defaults to lowlvl-desktop.
set -eu

if [ "$#" -ne 4 ] && [ "$#" -ne 5 ]; then
    echo "usage: $0 <target> <version> <binary> <out-dir> [lowlvl-desktop|lowlvl-sim]" >&2
    exit 2
fi
target=$1
version=${2#v}
binary=$3
out=$4
app=${5:-lowlvl-desktop}
case "$app" in
    lowlvl-desktop)
        comment="Arduino and C/C++ IDE in its own window (CPU-only)"
        categories="Development;IDE;Electronics;"
        exec_args="%F" ;;
    lowlvl-sim)
        comment="Circuit and microcontroller simulator for lowlvl-cli (CPU-only)"
        categories="Development;Electronics;Education;"
        exec_args="%f" ;;
    *) echo "unknown app: $app" >&2; exit 2 ;;
esac
root=$(cd "$(dirname "$0")/.." && pwd)

case "$version" in
    *[!0-9A-Za-z.+-]* | "") echo "invalid version: $version" >&2; exit 2 ;;
esac
case "$target" in
    *[!0-9a-z_-]* | "") echo "invalid target: $target" >&2; exit 2 ;;
esac
[ -f "$binary" ] || { echo "binary not found: $binary" >&2; exit 1; }

name="$app-$version-$target"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT INT TERM
dir="$stage/$name"
mkdir -p "$dir" "$out"
for f in LICENSE NOTICE THIRD_PARTY_LICENSES.md README.md CHANGELOG.md; do
    cp "$root/$f" "$dir/"
done
cp "$root/crates/lowlvl-desktop/assets/fonts/LICENSE-DejaVu.txt" "$dir/"

case "$target" in
    *apple-darwin)
        bundle="$dir/$app.app/Contents"
        mkdir -p "$bundle/MacOS" "$bundle/Resources"
        cp "$binary" "$bundle/MacOS/$app"
        chmod 755 "$bundle/MacOS/$app"
        cp "$root/assets/icons/lowlvl-cli.icns" "$bundle/Resources/$app.icns"
        # lowlvl-sim draws each frame into a fresh buffer; without this macOS
        # keeps the last few freed ones (18 MB each on a Retina screen).
        env=''
        [ "$app" = lowlvl-sim ] && env='
  <key>LSEnvironment</key><dict><key>MallocLargeCache</key><string>0</string></dict>'
        cat > "$bundle/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$app</string>
  <key>CFBundleDisplayName</key><string>$app</string>
  <key>CFBundleIdentifier</key><string>io.github.manuelrdev.$app</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleExecutable</key><string>$app</string>
  <key>CFBundleIconFile</key><string>$app.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>$env
</dict>
</plist>
PLIST
        # Last step: nothing may change inside the bundle after this.
        sh "$root/scripts/sign-macos.sh" "$dir/$app.app"
        ;;
    *windows*)
        cp "$binary" "$dir/$app.exe"
        # run once (right-click → Run with PowerShell) to add a desktop shortcut
        cat > "$dir/Create desktop shortcut.ps1" <<PS1
# Adds a desktop shortcut to $app.exe in this folder.
\$exe = Join-Path \$PSScriptRoot '$app.exe'
\$link = Join-Path ([Environment]::GetFolderPath('Desktop')) '$app.lnk'
\$shell = New-Object -ComObject WScript.Shell
\$s = \$shell.CreateShortcut(\$link)
\$s.TargetPath = \$exe
\$s.WorkingDirectory = \$PSScriptRoot
\$s.Description = '$comment'
\$s.Save()
Write-Host "Created \$link"
PS1
        ;;
    *)
        cp "$binary" "$dir/$app"
        chmod 755 "$dir/$app"
        cp "$root/assets/icons/lowlvl-cli.png" "$dir/$app.png"
        cat > "$dir/$app.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$app
Comment=$comment
Exec=$app $exec_args
Icon=$app
Terminal=false
Categories=$categories
DESKTOP
        ;;
esac

out=$(cd "$out" && pwd)
case "$target" in
    *windows*)
        archive="$out/$name.zip"
        rm -f "$archive"
        if command -v zip >/dev/null 2>&1; then
            (cd "$stage" && zip -qr -X "$archive" "$name")
        else
            (cd "$stage" && 7z a -tzip -bso0 "$archive" "$name")
        fi
        ;;
    *)
        archive="$out/$name.tar.gz"
        # COPYFILE_DISABLE: no ._ files for extended attributes in macOS tar
        (cd "$stage" && COPYFILE_DISABLE=1 tar -cf - "$name" | gzip -9n > "$archive")
        case "$target" in *apple-darwin)
            # what people download must still pass, not just what was signed
            mkdir "$stage/check"
            tar -xzf "$archive" -C "$stage/check"
            codesign --verify --deep --strict --verbose=2 "$stage/check/$name/$app.app" >&2
            ;;
        esac
        ;;
esac
echo "$archive"
