#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# lowlvl-cli installer for macOS and Linux.
#
#   curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
#   curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --yes
#
# Everything goes into one folder, <Developer>/lowlvl-cli/:
#   bin/ config/ themes/ arduino-data/ sketches/ logs/
# The installer looks for /Developer first (created by you, or offered on
# Linux), and otherwise uses ~/Developer. On macOS the startup disk's root is
# read-only (System Integrity Protection), so ~/Developer is used there.
# sudo is only ever used if you pick option 1 on Linux and / is not writable.
#
# Options (after `sh -s --`):
#   -y, --yes               accept the defaults, ask nothing
#   --install-dir DIR       the lowlvl-cli root folder (e.g. ~/Developer/lowlvl-cli)
#   --with-arduino-cli      also download arduino-cli into bin/ (asked otherwise)
#   --with-fwuploader       also download arduino-fwuploader into bin/
#   --no-extras             download neither
#
# Environment overrides:
#   LOWLVL_VERSION       version to install (default: latest release)
#   LOWLVL_HOME          same as --install-dir
#   LOWLVL_YES=1         same as --yes
#   LOWLVL_INSTALL_DIR   legacy: put only the binary in this directory (no layout)
#   LOWLVL_ARCHIVE_DIR   install offline from a folder holding the archive and
#                        checksums.txt (air-gapped machines, testing)
#
# Verification: the archive's SHA-256 must match checksums.txt. If minisign
# 2.0+ is installed, checksums.txt.minisig is verified against the pinned
# release key first (strongly recommended). Optional extras are checked
# against their own release's published SHA-256 list.
set -eu

REPO="manuelrdev/lowlvl-cli"
PUBKEY="U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens"

say() { printf '%s\n' "lowlvl-cli: $*"; }
die() { printf '%s\n' "lowlvl-cli: error: $*" >&2; exit 1; }

yes=${LOWLVL_YES:-}
root=${LOWLVL_HOME:-}
extras=ask # ask | cli | fw | both | none
while [ $# -gt 0 ]; do
    case "$1" in
        -y | --yes) yes=1 ;;
        --install-dir)
            [ $# -ge 2 ] || die "--install-dir needs a folder"
            root=$2
            shift
            ;;
        --install-dir=*) root=${1#--install-dir=} ;;
        --with-arduino-cli) case $extras in fw | both) extras=both ;; *) extras=cli ;; esac ;;
        --with-fwuploader) case $extras in cli | both) extras=both ;; *) extras=fw ;; esac ;;
        --no-extras) extras=none ;;
        -h | --help) sed -n '2,33p' "$0" 2>/dev/null || true; exit 0 ;;
        *) die "unknown option $1 (see --help)" ;;
    esac
    shift
done

# Questions are read from the terminal, so `curl | sh` can still ask them.
interactive=
if [ -z "$yes" ] && { : </dev/tty; } 2>/dev/null; then
    interactive=1
fi
ask() { # ask <prompt> <default> -> $answer
    if [ -n "$interactive" ]; then
        printf '%s ' "$1" >/dev/tty
        IFS= read -r answer </dev/tty || answer=
    else
        answer=
    fi
    [ -n "$answer" ] || answer=$2
}
expand_path() { # ~ and relative paths -> absolute
    case "$1" in
        \~) printf '%s\n' "$HOME" ;;
        \~/*) printf '%s\n' "$HOME/${1#\~/}" ;;
        /*) printf '%s\n' "$1" ;;
        *) printf '%s\n' "$(pwd)/$1" ;;
    esac
}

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

install_file() { # install_file <src> <dir> <name>: atomic, safe while running
    cp "$1" "$2/.$3.new"
    chmod 755 "$2/.$3.new"
    mv -f "$2/.$3.new" "$2/$3"
}

# ---- legacy: binary only ---------------------------------------------------
if [ -n "${LOWLVL_INSTALL_DIR:-}" ]; then
    dest=$LOWLVL_INSTALL_DIR
    mkdir -p "$dest"
    install_file "$bin" "$dest" lowlvl-cli
    say "installed $("$dest/lowlvl-cli" --version | head -n1) to $dest/lowlvl-cli"
    exit 0
fi

# ---- choose the Developer folder -------------------------------------------
can_sudo() { [ "$(uname -s)" = Linux ] && command -v sudo >/dev/null 2>&1; }

make_root_developer() { # create /Developer owned by the user
    if mkdir -p /Developer 2>/dev/null; then
        return 0
    fi
    can_sudo || return 1
    say "creating /Developer with sudo (you may be asked for your password)"
    sudo mkdir -p /Developer && sudo chown "$(id -u):$(id -g)" /Developer
}

home_dev="$HOME/Developer/lowlvl-cli"
if [ -n "$root" ]; then
    root=$(expand_path "$root")
elif [ -d /Developer ] && [ -w /Developer ]; then
    root=/Developer/lowlvl-cli
    say "found /Developer; installing to $root"
elif [ -d /Developer ]; then
    say "/Developer exists but is not writable for you; using $home_dev instead"
    root=$home_dev
elif [ "$(uname -s)" = Darwin ] || { [ ! -w / ] && ! can_sudo; }; then
    if [ "$(uname -s)" = Darwin ]; then
        say "Folder '/Developer' was not found at the disk root, and macOS keeps the startup disk's root read-only (System Integrity Protection), so it cannot be created there."
    else
        say "Folder '/Developer' was not found at the disk root, and '/' is not writable for you."
    fi
    ask "Create '$home_dev' and keep lowlvl-cli, its config, SDKs and sketches there? [Y/n]" Y
    case $answer in
        [Nn]*)
            ask "Folder to use instead (absolute path or ~/...):" "$home_dev"
            root=$(expand_path "$answer")
            ;;
        *) root=$home_dev ;;
    esac
else
    say "Folder '/Developer' was not found at disk root."
    ask "Create '/Developer' (may prompt for sudo) or use '~/Developer' for easy access? [1: /Developer | 2: ~/Developer (recommended on macOS/non-root) | 3: Custom path] (2)" 2
    case $answer in
        1)
            if make_root_developer; then
                root=/Developer/lowlvl-cli
            else
                say "could not create /Developer; using $home_dev"
                root=$home_dev
            fi
            ;;
        3)
            ask "Folder to use (absolute path or ~/...):" "$home_dev"
            root=$(expand_path "$answer")
            ;;
        *) root=$home_dev ;;
    esac
fi
case $root in
    *"
"* | "") die "invalid install folder" ;;
esac

for d in bin config themes arduino-data sketches logs; do
    mkdir -p "$root/$d" 2>/dev/null || die "cannot create $root/$d (permission denied?). Re-run with --install-dir <folder you own>"
done
install_file "$bin" "$root/bin" lowlvl-cli
say "installed $("$root/bin/lowlvl-cli" --version | head -n1) to $root/bin/lowlvl-cli"

# Bring an existing config and custom themes along (copied, never moved).
old_cfg="${XDG_CONFIG_HOME:-$HOME/.config}/lowlvl-cli"
if [ ! -f "$root/config/config.toml" ] && [ -f "$old_cfg/config.toml" ]; then
    cp "$old_cfg/config.toml" "$root/config/config.toml" && say "copied your settings from $old_cfg"
fi
if [ -d "$old_cfg/themes" ]; then
    for t in "$old_cfg"/themes/*.toml; do
        [ -f "$t" ] && [ ! -f "$root/themes/${t##*/}" ] && cp "$t" "$root/themes/"
    done
fi

# ---- optional: arduino-cli / arduino-fwuploader into bin/ -------------------
fetch_tool() { # fetch_tool <name> <owner/repo>
    name=$1
    case "$(uname -s)-$arch" in
        Darwin-aarch64) plat=macOS_ARM64 ;;
        Darwin-x86_64) plat=macOS_64bit ;;
        Linux-aarch64) plat=Linux_ARM64 ;;
        Linux-x86_64) plat=Linux_64bit ;;
        *) say "no $name build for this system; skipping"; return 0 ;;
    esac
    fetch "https://api.github.com/repos/$2/releases/latest" "$tmp/$name.json" || { say "could not reach GitHub for $name; skipping"; return 0; }
    tag=$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$tmp/$name.json" | head -n1)
    tv=${tag#v}
    case "$tv" in "" | *[!0-9A-Za-z.+-]*) say "unexpected $name release '$tag'; skipping"; return 0 ;; esac
    a="${name}_${tv}_${plat}.tar.gz"
    base="https://github.com/$2/releases/download/$tag"
    say "downloading $a"
    if ! { fetch "$base/$a" "$tmp/$a" && fetch "$base/$tv-checksums.txt" "$tmp/$name-sums.txt"; }; then
        say "download failed; skipping $name"
        return 0
    fi
    want=$(awk -v f="$a" '$2 == f { print $1 }' "$tmp/$name-sums.txt")
    if [ -z "$want" ] || [ "$want" != "$(sha256_of "$tmp/$a")" ]; then
        say "SHA-256 mismatch for $a; not installing $name"
        return 0
    fi
    mkdir -p "$tmp/$name.x"
    tar -xzf "$tmp/$a" -C "$tmp/$name.x"
    found=$(find "$tmp/$name.x" -type f -name "$name" | head -n1)
    [ -n "$found" ] || { say "$a has no $name binary; skipping"; return 0; }
    install_file "$found" "$root/bin" "$name"
    say "installed $name $tv to $root/bin (sha256 ok)"
}

want_cli=''
want_fw=''
case $extras in
    cli) want_cli=1 ;;
    fw) want_fw=1 ;;
    both) want_cli=1 want_fw=1 ;;
    none) ;;
    ask)
        if [ -n "$interactive" ]; then
            if [ -x "$root/bin/arduino-cli" ] || command -v arduino-cli >/dev/null 2>&1; then
                ask "Update arduino-cli in $root/bin to the latest release? [y/N]" N
                case $answer in [Yy]*) want_cli=1 ;; esac
            else
                ask "Download arduino-cli (needed for Arduino boards) into $root/bin? [Y/n]" Y
                case $answer in [Nn]*) ;; *) want_cli=1 ;; esac
            fi
            ask "Download arduino-fwuploader (Wi-Fi/BLE module firmware updates for Uno R4 WiFi, MKR, Nano 33 IoT…)? [y/N]" N
            case $answer in [Yy]*) want_fw=1 ;; esac
        fi
        ;;
esac
[ -n "$want_cli" ] && fetch_tool arduino-cli arduino/arduino-cli
[ -n "$want_fw" ] && fetch_tool arduino-fwuploader arduino/arduino-fwuploader

# ---- PATH --------------------------------------------------------------------
case ":$PATH:" in
    *":$root/bin:"*) ;;
    *)
        if [ -d "$HOME/.local/bin" ] && case ":$PATH:" in *":$HOME/.local/bin:"*) true ;; *) false ;; esac; then
            # replaces an older ~/.local/bin/lowlvl-cli, so only one copy remains
            ln -sf "$root/bin/lowlvl-cli" "$HOME/.local/bin/lowlvl-cli"
            say "linked ~/.local/bin/lowlvl-cli -> $root/bin/lowlvl-cli"
        else
            say "add it to your PATH:  echo 'export PATH=\"$root/bin:\$PATH\"' >> ~/.profile"
        fi
        ;;
esac
say "settings: $root/config   sketches: $root/sketches   Arduino cores: $root/arduino-data"
if [ "$os" = unknown-linux-musl ]; then
    group=dialout
    grep -q '^uucp:' /etc/group 2>/dev/null && ! grep -q '^dialout:' /etc/group && group='uucp'
    if ! id -nG 2>/dev/null | tr ' ' '\n' | grep -qx "$group"; then
        say "serial ports: run  sudo usermod -aG $group \"\$USER\"  and log in again"
    fi
fi
say "run 'lowlvl-cli --doctor' to check compilers, arduino-cli and permissions"
