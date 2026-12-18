#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Build the release archive for one target.
#
#   scripts/package.sh <target-triple> <version> <path-to-binary> <out-dir>
#
# Produces <out-dir>/lowlvl-cli-<version>-<target>.tar.gz (or .zip on Windows)
# containing lowlvl-cli[.exe], the license files and the offline docs. The
# self-updater finds the binary inside by file name, so the layout may grow.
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

name="lowlvl-cli-$version-$target"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT INT TERM
dir="$stage/$name"
mkdir -p "$dir/docs" "$out"

case "$target" in
    *windows*) exe=lowlvl-cli.exe ;;
    *) exe=lowlvl-cli ;;
esac
cp "$binary" "$dir/$exe"
chmod 755 "$dir/$exe"
for f in LICENSE NOTICE THIRD_PARTY_LICENSES.md README.md CHANGELOG.md; do
    cp "$root/$f" "$dir/"
done
cp "$root"/docs/*.md "$dir/docs/"
rm -f "$dir/docs/ARCHITECTURE.md"
case "$target" in
    *linux*) cp "$root/scripts/60-lowlvl-arduino.rules" "$dir/" ;;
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
