#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
set -eu
umask 077
unset LOWLVL_BENCH_ARCHIVE_BYTES
# Standalone for stdin execution. Keep the platform entry points in sync.
case "$(uname -s)" in
    Darwin) os=macos; suffix=apple-darwin ;;
    Linux) os=linux; suffix=unknown-linux-musl ;;
    *) echo "Unsupported platform" >&2; exit 1 ;;
esac
dest=${LOWLVL_HOME:-"$HOME/Developer/lowlvl-cli"}/benchmark
bin=
digest=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --out|--out-dir) dest=${2:?missing directory}; shift 2 ;;
        --BinaryPath|--binary-path) bin=${2:?missing executable}; shift 2 ;;
        --sha256) digest=${2:?missing checksum}; shift 2 ;;
        -*) echo "Unknown option $1" >&2; exit 2 ;;
        *) if [ -z "$bin" ]; then bin=$1; else digest=$1; fi; shift ;;
    esac
done
mkdir -p "$dest"
dest=$(cd "$dest" && pwd -P)
case "$(uname -m)" in
    arm64|aarch64) cpu=aarch64; arch=arm64 ;;
    x86_64) cpu=x86_64; arch=x64 ;;
    *) exit 1 ;;
esac
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
if [ -n "$bin" ]; then
    case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
    [ -x "$bin" ] || exit 1
    if [ -n "$digest" ]; then
        if command -v sha256sum >/dev/null; then actual=$(sha256sum "$bin"); else actual=$(shasum -a 256 "$bin"); fi
        [ "${actual%% *}" = "$digest" ] || exit 1
    fi
else
    base=https://github.com/manuelrdev/lowlvl-cli/releases/latest/download
    get() { curl -fsSL --proto '=https' --proto-redir '=https' "$base/$1" -o "$tmp/$1"; }
    get checksums.txt
    # Only the CLI archive: since v1.2.0 lowlvl-desktop archives share the suffix.
    name=$(awk -v s="-$cpu-$suffix.tar.gz" 'index($2,"lowlvl-cli-")==1 && index($2,s){print $2}' "$tmp/checksums.txt")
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
cd "$tmp"
if "$bin" --help | grep -q -- '--out '; then
    "$bin" --bench --out "$dest"
else
    # v0.3.4 writes to the working directory.
    "$bin" --bench >/dev/null
    for ext in json md; do
        file=bench-$os-$arch.$ext
        test -s "$file"
        mv -f "$file" "$dest/$file"
    done
    echo "========== Local benchmark =========="
    echo "Saved JSON: $dest/bench-$os-$arch.json"
    echo "Saved Markdown: $dest/bench-$os-$arch.md"
    echo "Nothing was uploaded."
fi
