#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Build the lowlvl-desktop release archive for one target.
#
#   scripts/package-desktop.sh <target-triple> <version> <path-to-binary> <out-dir>
#
# Produces <out-dir>/lowlvl-desktop-<version>-<target>.tar.gz (.zip on
# Windows). macOS archives hold lowlvl-desktop.app; Linux archives add a
# .desktop entry and icon. The bundled font's licence is included.
set -eu

if [ "$#" -ne 4 ]; then
    echo "usage: $0 <target> <version> <binary> <out-dir>" >&2
    exit 2
fi
target=$1
version=${2#v}
binary=$3
out=$4
root=$(cd "$(dirname "$0")/.." && pwd)

case "$version" in
    *[!0-9A-Za-z.+-]* | "") echo "invalid version: $version" >&2; exit 2 ;;
esac
case "$target" in
    *[!0-9a-z_-]* | "") echo "invalid target: $target" >&2; exit 2 ;;
esac
[ -f "$binary" ] || { echo "binary not found: $binary" >&2; exit 1; }

name="lowlvl-desktop-$version-$target"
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
        app="$dir/lowlvl-desktop.app/Contents"
        mkdir -p "$app/MacOS" "$app/Resources"
        cp "$binary" "$app/MacOS/lowlvl-desktop"
        chmod 755 "$app/MacOS/lowlvl-desktop"
        cp "$root/assets/icons/lowlvl-cli.icns" "$app/Resources/lowlvl-desktop.icns"
        cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>lowlvl-desktop</string>
  <key>CFBundleDisplayName</key><string>lowlvl-desktop</string>
  <key>CFBundleIdentifier</key><string>io.github.manuelrdev.lowlvl-desktop</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleExecutable</key><string>lowlvl-desktop</string>
  <key>CFBundleIconFile</key><string>lowlvl-desktop.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
        ;;
    *windows*)
        cp "$binary" "$dir/lowlvl-desktop.exe"
        ;;
    *)
        cp "$binary" "$dir/lowlvl-desktop"
        chmod 755 "$dir/lowlvl-desktop"
        cp "$root/assets/icons/lowlvl-cli.png" "$dir/lowlvl-desktop.png"
        cat > "$dir/lowlvl-desktop.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=lowlvl-desktop
Comment=Arduino and C/C++ IDE in its own window (CPU-only)
Exec=lowlvl-desktop %F
Icon=lowlvl-desktop
Terminal=false
Categories=Development;IDE;Electronics;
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
        (cd "$stage" && tar -cf - "$name" | gzip -9n > "$archive")
        ;;
esac
echo "$archive"
