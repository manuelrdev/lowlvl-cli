#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
set -eu
umask 077
unset LOWLVL_BENCH_ARCHIVE_BYTES
root=$(cd "$(dirname "$0")/.." && pwd)
os=$1
shift
case "$(uname -s):$os" in
    Darwin:macos) suffix=apple-darwin ;;
    Linux:linux) suffix=unknown-linux-musl ;;
    *) echo "Run the script for your operating system" >&2; exit 1 ;;
esac
case "$(uname -m)" in
    arm64|aarch64) cpu=aarch64; arch=arm64 ;;
    x86_64) cpu=x86_64; arch=x64 ;;
    *) exit 1 ;;
esac
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
case "${1-}" in --BinaryPath|--binary-path) shift ;; esac
bin=${1-}
if [ -z "$bin" ] && [ "$os" = macos ] && [ -x "$root/target/release/lowlvl-cli" ]; then
    bin="$root/target/release/lowlvl-cli"
fi
if [ -n "$bin" ]; then
    case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
    [ -x "$bin" ] || exit 1
    if [ -n "${2-}" ]; then
        actual=$(shasum -a 256 "$bin" | cut -d' ' -f1)
        [ "$actual" = "$2" ] || exit 1
    fi
else
    base=https://github.com/manuelrdev/lowlvl-cli/releases/latest/download
    get() { curl -fsSL --proto '=https' --proto-redir '=https' "$base/$1" -o "$tmp/$1"; }
    get checksums.txt
    name=$(awk -v s="-$cpu-$suffix.tar.gz" 'index($2,s){print $2}' "$tmp/checksums.txt")
    printf '%s\n' "$name" | grep -Eq "^lowlvl-cli-[0-9]+[.][0-9]+[.][0-9]+-$cpu-${suffix}[.]tar[.]gz$"
    [ "$(printf '%s' "$name" | wc -l)" -eq 0 ]
    get "$name"
    cd "$tmp"
    awk -v n="$name" '$2==n {print $1 "  " n}' checksums.txt > check
    if command -v sha256sum >/dev/null; then sha256sum -c check; else shasum -a 256 -c check; fi
    tar -xOzf "$name" "${name%.tar.gz}/lowlvl-cli" > lowlvl-cli
    chmod 700 lowlvl-cli
    bin="$tmp/lowlvl-cli"
    export LOWLVL_BENCH_ARCHIVE_BYTES
    LOWLVL_BENCH_ARCHIVE_BYTES=$(wc -c < "$name" | tr -d ' ')
fi
dest="$root/docs/benchmarks"
mkdir -p "$dest"
cd "$tmp"
"$bin" --bench
for ext in json md; do
    file=bench-$os-$arch.$ext
    test -s "$file"
    mv -f "$file" "$dest/$file"
done
echo "Review $dest/bench-$os-$arch.json and .md locally. Nothing was uploaded."
