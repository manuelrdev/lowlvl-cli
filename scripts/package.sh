#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Build the release archive for one target.
#
#   scripts/package.sh <target-triple> <version> <path-to-binary> <out-dir> [lowlvl-cli|lowlvl-learn]
#
# Produces <out-dir>/lowlvl-cli-<version>-<target>.tar.gz (or .zip on Windows)
# containing lowlvl-cli[.exe], the license files and the offline docs. The
# self-updater finds the binary inside by file name, so the layout may grow.
#
# With lowlvl-learn the archive holds the `lowlvl` program of the Learning
# Roadmap and the license of its lessons (CC BY-NC-SA 4.0), which is why it is
# not part of the lowlvl-cli archive.
set -eu

if [ "$#" -ne 4 ] && [ "$#" -ne 5 ]; then
    echo "usage: $0 <target> <version> <binary> <out-dir> [lowlvl-cli|lowlvl-learn]" >&2
    exit 2
fi
target=$1
version=${2#v}
binary=$3
out=$4
package=${5:-lowlvl-cli}
root=$(cd "$(dirname "$0")/.." && pwd)

case "$version" in
    *[!0-9A-Za-z.+-]* | "") echo "invalid version: $version" >&2; exit 2 ;;
esac
case "$target" in
    *[!0-9a-z_-]* | "") echo "invalid target: $target" >&2; exit 2 ;;
esac
case "$package" in
    lowlvl-cli) exe=lowlvl-cli ;;
    lowlvl-learn) exe=lowlvl ;;
    *) echo "invalid package: $package" >&2; exit 2 ;;
esac
[ -f "$binary" ] || { echo "binary not found: $binary" >&2; exit 1; }

name="$package-$version-$target"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT INT TERM
dir="$stage/$name"
mkdir -p "$dir" "$out"

case "$target" in
    *windows*) exe=$exe.exe ;;
esac
cp "$binary" "$dir/$exe"
chmod 755 "$dir/$exe"
for f in LICENSE NOTICE THIRD_PARTY_LICENSES.md; do
    cp "$root/$f" "$dir/"
done
if [ "$package" = lowlvl-learn ]; then
    cp "$root/learn/STUDENT_QUICKSTART.md" "$dir/"
    cp "$root/learn/LICENSE" "$dir/LICENSE-LESSONS"
else
    cp "$root/README.md" "$root/CHANGELOG.md" "$dir/"
    mkdir "$dir/docs"
    cp "$root"/docs/*.md "$dir/docs/"
    rm -f "$dir/docs/ARCHITECTURE.md"
    case "$target" in
        *linux*) cp "$root/scripts/60-lowlvl-arduino.rules" "$dir/" ;;
    esac
fi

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
