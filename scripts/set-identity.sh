#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Fill in the repository placeholders once, before the first push/release.
#
#   scripts/set-identity.sh --github-user <user> --name "<name or handle>" \
#       [--minisign-pub path/to/minisign.pub]
#
# Replaces [YOUR_GITHUB_USERNAME], [YOUR_NAME_OR_HANDLE] and (with
# --minisign-pub) [MINISIGN_PUBLIC_KEY] in every tracked text file, and copies
# the public key to ./minisign.pub. The secret key never enters the repo.
set -eu
cd "$(dirname "$0")/.."

user="" name="" pub=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --github-user) user=${2:-}; shift 2 ;;
        --name) name=${2:-}; shift 2 ;;
        --minisign-pub) pub=${2:-}; shift 2 ;;
        -h | --help) sed -n '3,10p' "$0"; exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done

if [ -n "$user" ]; then
    printf '%s' "$user" | grep -Eq '^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$' ||
        { echo "invalid GitHub user name: $user" >&2; exit 2; }
fi
if [ -n "$name" ]; then
    case "$name" in
        *'"'* | *\\* | *'@'* | *'['* | *']'*) echo 'name must not contain quotes, backslashes, @ or brackets' >&2; exit 2 ;;
    esac
fi
key=""
if [ -n "$pub" ]; then
    key=$(sed -n '2p' "$pub" | tr -d '\r\n ')
    # RW…: Ed25519 (minisign -E / minisign ≤ 0.12); U0…: SLH-DSA (minisign 2 default).
    printf '%s' "$key" | grep -Eq '^(RW|U0)[A-Za-z0-9+/]{54}$' ||
        { echo "$pub does not look like a minisign public key file" >&2; exit 2; }
fi
[ -n "$user$name$key" ] || { echo "nothing to do (see --help)" >&2; exit 2; }

files=$(grep -rIl --exclude-dir=.git --exclude-dir=target --exclude=set-identity.sh \
    -e '\[YOUR_GITHUB_USERNAME\]' -e '\[YOUR_NAME_OR_HANDLE\]' -e '\[MINISIGN_PUBLIC_KEY\]' . || true)
[ -n "$files" ] || { echo "no placeholders left"; exit 0; }

# Values travel through the environment, so perl never interprets them as code.
export LOWLVL_USER="$user" LOWLVL_NAME="$name" LOWLVL_KEY="$key"
for f in $files; do
    perl -pi -e '
        s/\[YOUR_GITHUB_USERNAME\]/$ENV{LOWLVL_USER}/g if length $ENV{LOWLVL_USER};
        s/\[YOUR_NAME_OR_HANDLE\]/$ENV{LOWLVL_NAME}/g if length $ENV{LOWLVL_NAME};
        s/\[MINISIGN_PUBLIC_KEY\]/$ENV{LOWLVL_KEY}/g if length $ENV{LOWLVL_KEY};
    ' "$f"
    echo "updated $f"
done
if [ -n "$pub" ]; then
    cp "$pub" minisign.pub
    echo "copied public key to minisign.pub"
fi
left=$(grep -rIl --exclude-dir=.git --exclude-dir=target --exclude=set-identity.sh \
    -e '\[YOUR_GITHUB_USERNAME\]' -e '\[YOUR_NAME_OR_HANDLE\]' -e '\[MINISIGN_PUBLIC_KEY\]' . || true)
if [ -n "$left" ]; then
    echo "placeholders still present in:"; echo "$left"
fi
echo "next: cargo test --workspace && python3 scripts/render-packaging.py"
