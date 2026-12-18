#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# lowlvl-cli installer for macOS and Linux. Never uses sudo.
#
#   curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
#
# Environment overrides:
#   LOWLVL_VERSION       version to install (default: latest release)
#   LOWLVL_INSTALL_DIR   destination directory (default: ~/.local/bin)
#   LOWLVL_ARCHIVE_DIR   install offline from a folder holding the archive and
#                        checksums.txt (air-gapped machines, testing)
#
# Verification: the archive's SHA-256 must match checksums.txt. If minisign
# 2.0+ is installed, checksums.txt.minisig is verified against the pinned
# release key first (strongly recommended).
set -eu

REPO="manuelrdev/lowlvl-cli"
PUBKEY="U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens"

say() { printf '%s\n' "lowlvl-cli: $*"; }
die() { printf '%s\n' "lowlvl-cli: error: $*" >&2; exit 1; }

fetch() { # fetch <url> <file>
    if command -v curl >/dev/null 2>&1; then
        curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then
        wget --https-only -q -O "$2" "$1"
    else
        die "need curl or wget"
    fi
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        die "need sha256sum or shasum to verify the download"
    fi
}

case "$(uname -s)" in
    Linux) os=unknown-linux-musl ;;
    Darwin) os=apple-darwin ;;
    *) die "unsupported OS $(uname -s); on Windows use install.ps1, elsewhere: cargo install --locked --git https://github.com/$REPO lowlvl-cli" ;;
esac
case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) die "unsupported CPU $(uname -m); build from source: cargo install --locked --git https://github.com/$REPO lowlvl-cli" ;;
esac
# Rosetta: an x86_64 shell on Apple Silicon should still get the native build.
if [ "$os" = apple-darwin ] && [ "$arch" = x86_64 ] &&
    [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = 1 ]; then
    arch=aarch64
fi
target="$arch-$os"

tmp=$(mktemp -d 2>/dev/null || mktemp -d -t lowlvl)
trap 'rm -rf "$tmp"' EXIT INT TERM

version=${LOWLVL_VERSION:-}
version=${version#v}
if [ -n "${LOWLVL_ARCHIVE_DIR:-}" ]; then
    src=$LOWLVL_ARCHIVE_DIR
    if [ -z "$version" ]; then
        for f in "$src"/lowlvl-cli-*-"$target".tar.gz; do
            [ -f "$f" ] || continue
            version=${f##*/lowlvl-cli-}
            version=${version%-"$target".tar.gz}
        done
    fi
    [ -n "$version" ] || die "no lowlvl-cli-*-$target.tar.gz in $src"
    archive="lowlvl-cli-$version-$target.tar.gz"
    cp "$src/$archive" "$src/checksums.txt" "$tmp/" || die "missing $archive or checksums.txt in $src"
    [ -f "$src/checksums.txt.minisig" ] && cp "$src/checksums.txt.minisig" "$tmp/"
else
    case "$REPO" in *"[YOUR_"*) die "this installer was not configured with a repository (run scripts/set-identity.sh)" ;; esac
    if [ -z "$version" ]; then
        fetch "https://api.github.com/repos/$REPO/releases/latest" "$tmp/latest.json"
        version=$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"v\{0,1\}\([^"]*\)".*/\1/p' "$tmp/latest.json" | head -n1)
        [ -n "$version" ] || die "could not determine the latest release"
    fi
    case "$version" in *[!0-9A-Za-z.+-]*) die "invalid version '$version'" ;; esac
    archive="lowlvl-cli-$version-$target.tar.gz"
    base="https://github.com/$REPO/releases/download/v$version"
    say "downloading $archive"
    fetch "$base/$archive" "$tmp/$archive"
    fetch "$base/checksums.txt" "$tmp/checksums.txt"
    fetch "$base/checksums.txt.minisig" "$tmp/checksums.txt.minisig" || true
fi

verify_signature() {
    [ -f "$tmp/checksums.txt.minisig" ] || die "release has no checksums.txt.minisig"
    minisign -Vq -P "$PUBKEY" -m "$tmp/checksums.txt" -x "$tmp/checksums.txt.minisig" ||
        die "SIGNATURE CHECK FAILED for checksums.txt; not installing"
    say "signature ok"
}

if ! command -v minisign >/dev/null 2>&1; then
    say "note: install minisign 2.0+ to also verify the release signature"
else
    minisign_major=$(minisign -v 2>/dev/null | sed -n 's/^minisign \([0-9][0-9]*\).*/\1/p')
    case "$PUBKEY" in
        *"[MINISIGN"*) say "warning: no release key pinned in this installer; skipping signature check" ;;
        # Post-quantum (SLH-DSA) release keys need minisign 2.0 or newer.
        U0*) if [ "${minisign_major:-0}" -ge 2 ]; then
                verify_signature
            else
                say "note: minisign $(minisign -v 2>/dev/null | cut -d' ' -f2) cannot check this release's post-quantum signature (needs 2.0+); skipping it"
            fi ;;
        *) verify_signature ;;
    esac
fi

expected=$(awk -v f="$archive" '{ n = $2; sub(/^\*/, "", n); if (n == f) print $1 }' "$tmp/checksums.txt")
[ -n "$expected" ] || die "$archive is not listed in checksums.txt"
actual=$(sha256_of "$tmp/$archive")
[ "$expected" = "$actual" ] || die "SHA-256 mismatch for $archive (expected $expected, got $actual)"
say "sha256 ok"

tar -xzf "$tmp/$archive" -C "$tmp"
bin="$tmp/lowlvl-cli-$version-$target/lowlvl-cli"
[ -f "$bin" ] || die "archive does not contain lowlvl-cli"

dest=${LOWLVL_INSTALL_DIR:-$HOME/.local/bin}
mkdir -p "$dest"
# Write next to the destination, then rename: atomic, and safe while running.
cp "$bin" "$dest/.lowlvl-cli.new"
chmod 755 "$dest/.lowlvl-cli.new"
mv -f "$dest/.lowlvl-cli.new" "$dest/lowlvl-cli"
say "installed $("$dest/lowlvl-cli" --version | head -n1) to $dest/lowlvl-cli"

case ":$PATH:" in
    *":$dest:"*) ;;
    *) say "add $dest to your PATH, e.g.: echo 'export PATH=\"$dest:\$PATH\"' >> ~/.profile" ;;
esac
if [ "$os" = unknown-linux-musl ]; then
    group=dialout
    grep -q '^uucp:' /etc/group 2>/dev/null && ! grep -q '^dialout:' /etc/group && group='uucp'
    if ! id -nG 2>/dev/null | tr ' ' '\n' | grep -qx "$group"; then
        say "serial ports: run  sudo usermod -aG $group \"\$USER\"  and log in again"
    fi
fi
say "run 'lowlvl-cli --doctor' to check compilers, arduino-cli and permissions"
