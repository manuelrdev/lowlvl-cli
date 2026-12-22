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
# What it installs (skipping whatever is already there):
#   required  lowlvl-cli, arduino-cli, arduino-fwuploader (into bin/, SHA-256
#             checked), an arduino-cli config that keeps cores in arduino-data/,
#             a C/C++ compiler, clangd, clang-format and clang-tidy
#   optional  lowlvl-desktop, lowlvl-sim, lowlvl (the Learning Roadmap),
#             cppcheck, gdb/OpenOCD, PlatformIO Core, starter board cores
#             (a menu; Enter skips them all)
# A C/C++ toolchain comes from Apple's Command Line Tools on macOS and from
# your package manager on Linux (sudo only after you say yes, showing the exact
# command). clang-format/clang-tidy fall back to LLVM's official wheels from
# PyPI, unpacked into bin/ (no admin rights needed).
#
# Options (after `sh -s --`):
#   -y, --yes               ask nothing: required components only
#   --all-optional          also install every optional add-on
#   --install-dir DIR       the lowlvl-cli root folder (e.g. ~/Developer/lowlvl-cli)
#   --no-extras             skip the optional add-ons (no menu)
#   --no-deps               only lowlvl-cli and the folder layout (offline use)
#   --no-profile            don't add LOWLVL_HOME/PATH to your shell profiles
#   --with-desktop          also install lowlvl-desktop (the IDE in its own window)
#   --with-sim              also install lowlvl-sim (the circuit simulator)
#   --with-learn            also install lowlvl (exercises of the Learning Roadmap)
#   --desktop-icon          also create a desktop / app-menu launcher (asked otherwise)
#
# Environment overrides:
#   LOWLVL_VERSION       version to install (default: latest release)
#   LOWLVL_HOME          same as --install-dir
#   LOWLVL_YES=1         same as --yes
#   LOWLVL_ALL_OPTIONAL=1, LOWLVL_NO_DEPS=1, LOWLVL_NO_PROFILE=1, LOWLVL_DESKTOP_ICON=1
#   LOWLVL_WITH_DESKTOP=1, LOWLVL_WITH_SIM=1, LOWLVL_WITH_LEARN=1
#   LOWLVL_APPS_DIR      macOS folder for the apps (default: /Applications, or
#                        ~/Applications when that is not writable)
#   LOWLVL_INSTALL_DIR   legacy: put only the binary in this directory (no layout)
#   LOWLVL_ARCHIVE_DIR   install offline from a folder holding the archive and
#                        checksums.txt (air-gapped machines, testing)
#
# Verification: the archive's SHA-256 must match checksums.txt. If minisign
# 2.0+ is installed, checksums.txt.minisig is verified against the pinned
# release key first (strongly recommended). Every other download is checked
# against the SHA-256 its publisher lists (GitHub release checksums, PyPI).
set -eu

REPO="manuelrdev/lowlvl-cli"
PUBKEY="U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens"

say() { printf '%s\n' "lowlvl-cli: $*"; }
die() { printf '%s\n' "lowlvl-cli: error: $*" >&2; exit 1; }

yes=${LOWLVL_YES:-}
root=${LOWLVL_HOME:-}
optional=ask # ask | all | none
[ -n "${LOWLVL_ALL_OPTIONAL:-}" ] && optional=all
deps=1
[ -n "${LOWLVL_NO_DEPS:-}" ] && deps=
profile=1
[ -n "${LOWLVL_NO_PROFILE:-}" ] && profile=
icon=${LOWLVL_DESKTOP_ICON:-}
apps=
[ -n "${LOWLVL_WITH_DESKTOP:-}" ] && apps="$apps lowlvl-desktop"
[ -n "${LOWLVL_WITH_SIM:-}" ] && apps="$apps lowlvl-sim"
learn=${LOWLVL_WITH_LEARN:-}
while [ $# -gt 0 ]; do
    case "$1" in
        -y | --yes) yes=1 ;;
        --install-dir)
            [ $# -ge 2 ] || die "--install-dir needs a folder"
            root=$2
            shift
            ;;
        --install-dir=*) root=${1#--install-dir=} ;;
        --all-optional) optional=all ;;
        --no-extras) optional=none ;;
        --no-deps) deps='' ;;
        --no-profile) profile='' ;;
        --desktop-icon) icon=1 ;;
        --with-desktop) apps="$apps lowlvl-desktop" ;;
        --with-sim) apps="$apps lowlvl-sim" ;;
        --with-learn) learn=1 ;;
        # arduino-cli and arduino-fwuploader are always installed now
        --with-arduino-cli | --with-fwuploader) ;;
        -h | --help) sed -n '2,54p' "$0" 2>/dev/null || true; exit 0 ;;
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

fetch() { # fetch <url> <file> [progress]: a progress bar for big files on a terminal
    if command -v curl >/dev/null 2>&1; then
        if [ -n "${3:-}" ] && [ -t 2 ]; then
            curl --proto '=https' --tlsv1.2 -fL --retry 3 --progress-bar -o "$2" "$1"
        else
            curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$2" "$1"
        fi
    elif command -v wget >/dev/null 2>&1; then
        wget --https-only -q -O "$2" "$1"
    else
        die "need curl or wget"
    fi
}

api() { # api <url> <file>: GitHub API, with GITHUB_TOKEN if set (CI rate limits)
    case "$1" in https://api.github.com/*) ;; *) die "api() is for api.github.com only" ;; esac
    if [ -n "${GITHUB_TOKEN:-}" ] && command -v curl >/dev/null 2>&1; then
        curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -H "Authorization: Bearer $GITHUB_TOKEN" -o "$2" "$1"
    else
        fetch "$1" "$2"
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
        api "https://api.github.com/repos/$REPO/releases/latest" "$tmp/latest.json"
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

check_archive() { # check_archive <file name in $tmp>
    expected=$(awk -v f="$1" '{ n = $2; sub(/^\*/, "", n); if (n == f) print $1 }' "$tmp/checksums.txt")
    [ -n "$expected" ] || die "$1 is not listed in checksums.txt"
    actual=$(sha256_of "$tmp/$1")
    [ "$expected" = "$actual" ] || die "SHA-256 mismatch for $1 (expected $expected, got $actual)"
    say "sha256 ok"
}
check_archive "$archive"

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

# ---- the window apps: lowlvl-desktop and lowlvl-sim ------------------------
install_app() { # install_app <lowlvl-desktop|lowlvl-sim>
    app=$1
    case $target in
        *-apple-darwin) app_target=$target ;;
        *) app_target="$arch-unknown-linux-gnu" ;;
    esac
    app_name="$app-$version-$app_target"
    if [ -n "${LOWLVL_ARCHIVE_DIR:-}" ]; then
        cp "$LOWLVL_ARCHIVE_DIR/$app_name.tar.gz" "$tmp/" || die "missing $app_name.tar.gz in $LOWLVL_ARCHIVE_DIR"
    else
        say "downloading $app_name.tar.gz"
        fetch "$base/$app_name.tar.gz" "$tmp/$app_name.tar.gz"
    fi
    check_archive "$app_name.tar.gz"
    tar -xzf "$tmp/$app_name.tar.gz" -C "$tmp"
    if [ "$os" = apple-darwin ]; then
        bundle="$tmp/$app_name/$app.app"
        [ -d "$bundle" ] || die "archive does not contain $app.app"
        # The checksum matched, so the content is ours. Drop any quarantine
        # flag, and seal bundles from before 1.4.1, which had no valid seal.
        xattr -dr com.apple.quarantine "$bundle" 2>/dev/null || true
        codesign --verify --deep --strict "$bundle" 2>/dev/null ||
            codesign --force --deep --sign - "$bundle" 2>/dev/null || true
        codesign --verify --deep --strict "$bundle" || die "$app.app has no valid code signature; not installing it"
        apps_dir=${LOWLVL_APPS_DIR:-/Applications}
        [ -n "${LOWLVL_APPS_DIR:-}" ] || [ -w "$apps_dir" ] || apps_dir="$HOME/Applications"
        mkdir -p "$apps_dir" || die "cannot create $apps_dir"
        rm -rf "$apps_dir/.$app.new" "$apps_dir/.$app.old"
        cp -R "$bundle" "$apps_dir/.$app.new" || die "cannot write to $apps_dir"
        [ ! -e "$apps_dir/$app.app" ] || mv "$apps_dir/$app.app" "$apps_dir/.$app.old"
        mv "$apps_dir/.$app.new" "$apps_dir/$app.app"
        rm -rf "$apps_dir/.$app.old"
        codesign --verify --deep --strict "$apps_dir/$app.app" || die "$apps_dir/$app.app did not verify"
        say "installed $("$apps_dir/$app.app/Contents/MacOS/$app" --version | head -n1) to $apps_dir/$app.app (signature ok)"
    else
        [ -f "$tmp/$app_name/$app" ] || die "archive does not contain $app"
        install_file "$tmp/$app_name/$app" "$root/bin" "$app"
        menu="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
        mkdir -p "$root/icons" "$menu"
        cp "$tmp/$app_name/$app.png" "$root/icons/$app.png"
        sed -e "s|^Exec=$app|Exec=\"$root/bin/$app\"|" -e "s|^Icon=.*|Icon=$root/icons/$app.png|" \
            "$tmp/$app_name/$app.desktop" >"$menu/$app.desktop"
        say "installed $app to $root/bin/$app (also in your applications menu)"
    fi
}
for a in $apps; do install_app "$a"; done

install_learn() { # the `lowlvl` program: lessons and exercises
    learn_name="lowlvl-learn-$version-$target"
    if [ -n "${LOWLVL_ARCHIVE_DIR:-}" ]; then
        cp "$LOWLVL_ARCHIVE_DIR/$learn_name.tar.gz" "$tmp/" || die "missing $learn_name.tar.gz in $LOWLVL_ARCHIVE_DIR"
    else
        grep -Fq "$learn_name.tar.gz" "$tmp/checksums.txt" ||
            die "release $version does not contain lowlvl-learn yet; see https://github.com/$REPO/blob/main/learn/STUDENT_QUICKSTART.md"
        say "downloading $learn_name.tar.gz"
        fetch "$base/$learn_name.tar.gz" "$tmp/$learn_name.tar.gz"
    fi
    check_archive "$learn_name.tar.gz"
    tar -xzf "$tmp/$learn_name.tar.gz" -C "$tmp"
    [ -f "$tmp/$learn_name/lowlvl" ] || die "archive does not contain lowlvl"
    install_file "$tmp/$learn_name/lowlvl" "$root/bin" lowlvl
    say "installed $("$root/bin/lowlvl" --version | head -n1) to $root/bin/lowlvl (lessons: CC BY-NC-SA 4.0, non-commercial use)"
}
[ -z "$learn" ] || (install_learn) || say "lowlvl was not installed; everything else continues"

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


sys=$(uname -s)
# where installed tools are found: our own bin/ and tools/*/bin first
export PATH="$root/bin:$PATH"

record_installed() { # <tool> <depends-on-id-or-empty> <shared-group-or-empty> <relative-file-or-dir>...
    _manifest_tool=$1
    _manifest_dep=$2
    _manifest_group=$3
    shift 3
    [ "$#" -gt 0 ] || return 0
    _manifest_file="$root/config/installed-manifest.toml"
    mkdir -p "$root/config" || { say "could not create $root/config for the install manifest"; return 1; }
    _manifest_header="[dependencies.\"$_manifest_tool\"]"
    if [ -f "$_manifest_file" ] &&
        { grep -Fqx "$_manifest_header" "$_manifest_file" ||
            grep -Fqx "[dependencies.$_manifest_tool]" "$_manifest_file"; }; then
        return 0
    fi
    _manifest_tmp="$_manifest_file.tmp.$$"
    if [ -f "$_manifest_file" ]; then
        cp "$_manifest_file" "$_manifest_tmp" || {
            say "could not preserve the existing install manifest"
            rm -f "$_manifest_tmp"
            return 1
        }
    else
        : >"$_manifest_tmp" || {
            say "could not create a temporary install manifest"
            return 1
        }
    fi
    _manifest_files='['
    for _manifest_path do
        _manifest_files="$_manifest_files\"$_manifest_path\", "
    done
    _manifest_files="${_manifest_files%, }]"
    _manifest_deps='[]'
    [ -n "$_manifest_dep" ] && _manifest_deps="[\"$_manifest_dep\"]"
    _manifest_groups='[]'
    [ -n "$_manifest_group" ] && _manifest_groups="[\"$_manifest_group\"]"
    {
        printf '\n[dependencies."%s"]\n' "$_manifest_tool"
        printf 'files = %s\n' "$_manifest_files"
        printf 'depends_on = %s\n' "$_manifest_deps"
        printf 'shared_groups = %s\n' "$_manifest_groups"
    } >>"$_manifest_tmp" || {
        say "could not write dependency $_manifest_tool to the install manifest"
        rm -f "$_manifest_tmp"
        return 1
    }
    mv "$_manifest_tmp" "$_manifest_file" || {
        say "could not save the install manifest at $_manifest_file"
        rm -f "$_manifest_tmp"
        return 1
    }
}

finish() { # PATH, profile and summary; also used by --no-deps
    profile_block
    case ":$ORIG_PATH:" in
        *":$root/bin:"*) ;;
        *)
            if [ -d "$HOME/.local/bin" ] && case ":$ORIG_PATH:" in *":$HOME/.local/bin:"*) true ;; *) false ;; esac; then
                # replaces an older ~/.local/bin/lowlvl-cli, so only one copy remains
                ln -sf "$root/bin/lowlvl-cli" "$HOME/.local/bin/lowlvl-cli"
                say "linked ~/.local/bin/lowlvl-cli -> $root/bin/lowlvl-cli"
            elif [ -z "$profile" ]; then
                say "add it to your PATH:  echo 'export PATH=\"$root/bin:\$PATH\"' >> ~/.profile"
            fi
            ;;
    esac
    say "settings: $root/config   sketches: $root/sketches   Arduino cores: $root/arduino-data"
}
ORIG_PATH=${PATH#"$root/bin:"}

# ---- shell profiles: LOWLVL_HOME + PATH ------------------------------------
profile_block() {
    [ -n "$profile" ] || return 0
    case $root in
        *[\"\$\`\\]*) say "not adding $root to your shell profiles (it contains quotes or \$); set LOWLVL_HOME yourself"; return 0 ;;
    esac
    begin='# >>> lowlvl-cli >>>'
    end='# <<< lowlvl-cli <<<'
    for rc in "$HOME/.zshrc" "$HOME/.bashrc" "$HOME/.config/fish/config.fish"; do
        case $rc in
            *.zshrc) [ -f "$rc" ] || [ "$sys" = Darwin ] || command -v zsh >/dev/null 2>&1 || continue ;;
            *.bashrc) [ -f "$rc" ] || [ "${SHELL##*/}" = bash ] || continue ;;
            *.fish) command -v fish >/dev/null 2>&1 || continue ;;
        esac
        mkdir -p "$(dirname "$rc")"
        touch "$rc"
        # replace an earlier block, keep everything else byte for byte
        awk -v b="$begin" -v e="$end" '$0 == b { skip = 1 } !skip { print } $0 == e { skip = 0 }' "$rc" >"$rc.lowlvl.tmp"
        # shellcheck disable=SC2016 # $PATH is expanded by the profile, not now
        case $rc in
            *.fish) printf '%s\nset -gx LOWLVL_HOME "%s"\nfish_add_path -g "%s/bin"\n%s\n' "$begin" "$root" "$root" "$end" >>"$rc.lowlvl.tmp" ;;
            *) printf '%s\nexport LOWLVL_HOME="%s"\ncase ":$PATH:" in *":$LOWLVL_HOME/bin:"*) ;; *) export PATH="$LOWLVL_HOME/bin:$PATH" ;; esac\n%s\n' "$begin" "$root" "$end" >>"$rc.lowlvl.tmp" ;;
        esac
        cat "$rc.lowlvl.tmp" >"$rc" && rm -f "$rc.lowlvl.tmp"
        say "set LOWLVL_HOME and PATH in ${rc#"$HOME"/} (open a new terminal to use them)"
    done
}

if [ -z "$deps" ]; then
    [ -x "$root/bin/arduino-cli" ] && record_installed arduino-cli "" "" bin/arduino-cli
    [ -x "$root/bin/arduino-fwuploader" ] && record_installed arduino-fwuploader arduino-cli "" bin/arduino-fwuploader
    for t in clang-format clang-tidy; do
        [ -x "$root/bin/$t" ] && record_installed "$t" "" "" "bin/$t"
    done
    [ -x "$root/bin/pio" ] && record_installed pio "" "" tools/platformio bin/pio
    [ -x "$root/tools/openocd/bin/openocd" ] && record_installed openocd "" "" tools/openocd
    finish
    say "--no-deps: skipped arduino-cli, the C/C++ tools and add-ons; run 'lowlvl-cli --doctor' to see what is missing"
    exit 0
fi

# ---- downloads into bin/ and tools/ ------------------------------------------
verify_sha() { # verify_sha <file> <expected>
    [ -n "$2" ] && [ "$2" = "$(sha256_of "$1")" ]
}

gh_tool() { # gh_tool <name> <owner/repo>: arduino-cli style release into bin/
    name=$1
    if [ -x "$root/bin/$name" ]; then
        if [ "$name" = arduino-fwuploader ]; then
            record_installed "$name" arduino-cli "" "bin/$name"
        else
            record_installed "$name" "" "" "bin/$name"
        fi
        say "$name: already in $root/bin"
        return 0
    fi
    case "$sys-$arch" in
        Darwin-aarch64) plat=macOS_ARM64 ;;
        Darwin-x86_64) plat=macOS_64bit ;;
        Linux-aarch64) plat=Linux_ARM64 ;;
        Linux-x86_64) plat=Linux_64bit ;;
        *) say "no $name build for this system; skipping"; return 1 ;;
    esac
    api "https://api.github.com/repos/$2/releases/latest" "$tmp/$name.json" || { say "could not reach GitHub for $name"; return 1; }
    tag=$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$tmp/$name.json" | head -n1)
    tv=${tag#v}
    case "$tv" in "" | *[!0-9A-Za-z.+-]*) say "unexpected $name release '$tag'"; return 1 ;; esac
    a="${name}_${tv}_${plat}.tar.gz"
    base="https://github.com/$2/releases/download/$tag"
    say "downloading $a"
    { fetch "$base/$a" "$tmp/$a" progress && fetch "$base/$tv-checksums.txt" "$tmp/$name-sums.txt"; } || { say "download of $name failed"; return 1; }
    verify_sha "$tmp/$a" "$(awk -v f="$a" '$2 == f { print $1 }' "$tmp/$name-sums.txt")" || { say "SHA-256 mismatch for $a; not installing $name"; return 1; }
    mkdir -p "$tmp/$name.x"
    tar -xzf "$tmp/$a" -C "$tmp/$name.x"
    found=$(find "$tmp/$name.x" -type f -name "$name" | head -n1)
    [ -n "$found" ] || { say "$a has no $name binary"; return 1; }
    install_file "$found" "$root/bin" "$name"
    if [ "$name" = arduino-fwuploader ]; then
        record_installed "$name" arduino-cli "" "bin/$name"
    else
        record_installed "$name" "" "" "bin/$name"
    fi
    say "installed $name $tv (sha256 ok)"
}

unzip_to() { # unzip_to <zip> <dir>
    if command -v unzip >/dev/null 2>&1; then
        unzip -q -o "$1" -d "$2"
    elif command -v python3 >/dev/null 2>&1; then
        python3 -I -m zipfile -e "$1" "$2"
    else
        return 1
    fi
}

# LLVM's own static clang-format / clang-tidy builds, as published on PyPI
# (github.com/ssciwr/clang-format-wheel). Pinned versions; the SHA-256 comes
# from PyPI's index.
CLANG_FORMAT_VERSION=23.1.8
CLANG_TIDY_VERSION=23.1.7
wheel_tool() { # wheel_tool <clang-format|clang-tidy> <version>
    name=$1
    if [ -x "$root/bin/$name" ]; then
        record_installed "$name" "" "" "bin/$name"
        return 0
    fi
    case "$sys-$arch" in
        Darwin-aarch64) tag=macosx_11_0_arm64 ;;
        Darwin-x86_64) tag=macosx_10_9_x86_64 ;;
        Linux-x86_64) tag=manylinux_2_27_x86_64.manylinux_2_28_x86_64 ;;
        Linux-aarch64) tag=manylinux_2_26_aarch64.manylinux_2_28_aarch64 ;;
        *) return 1 ;;
    esac
    # glibc builds: not for musl systems (Alpine)
    if [ "$sys" = Linux ] && ldd --version 2>&1 | grep -qi musl; then return 1; fi
    py=$(printf '%s' "$name" | tr - _)
    file="$py-$2-py2.py3-none-$tag.whl"
    fetch "https://pypi.org/simple/$name/" "$tmp/$name.html" || return 1
    link=$(grep -o "https://files.pythonhosted.org/[^\"#]*/$file#sha256=[0-9a-f]*" "$tmp/$name.html" | head -n1)
    [ -n "$link" ] || { say "$file is not on PyPI"; return 1; }
    say "downloading $name $2 (LLVM build from PyPI)"
    fetch "${link%%#*}" "$tmp/$file" progress || return 1
    verify_sha "$tmp/$file" "${link##*=}" || { say "SHA-256 mismatch for $file"; return 1; }
    mkdir -p "$tmp/$py.x"
    unzip_to "$tmp/$file" "$tmp/$py.x" || { say "need unzip or python3 to unpack $file"; return 1; }
    found=$(find "$tmp/$py.x" -type f -name "$name" | head -n1)
    [ -n "$found" ] || return 1
    install_file "$found" "$root/bin" "$name"
    record_installed "$name" "" "" "bin/$name"
    say "installed $name $2 into $root/bin (sha256 ok)"
}

# ---- package manager (Linux) ---------------------------------------------------
pm=
if [ "$sys" = Linux ]; then
    # shellcheck disable=SC1091 # the running system's file
    ids=$(. /etc/os-release 2>/dev/null && printf '%s %s' "${ID:-}" "${ID_LIKE:-}")
    case " $ids " in
        *" arch "* | *" cachyos "* | *" manjaro "* | *" endeavouros "*) pm=pacman ;;
        *" fedora "* | *" rhel "* | *" centos "*) pm=dnf ;;
        *" debian "* | *" ubuntu "*) pm=apt ;;
        *" suse "* | *" opensuse "*) pm=zypper ;;
    esac
fi
pkg_cmd() { # the command line, for showing and running
    case $pm in
        pacman) printf 'pacman -S --needed --noconfirm %s' "$*" ;;
        dnf) printf 'dnf install -y %s' "$*" ;;
        apt) printf 'apt-get install -y %s' "$*" ;;
        zypper) printf 'zypper --non-interactive install %s' "$*" ;;
    esac
}
as_root() { # as_root <cmd...>: directly when root, else sudo
    if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi
}
root_ok() { # may we use sudo? asks once; --yes only with passwordless sudo
    [ "$(id -u)" = 0 ] && return 0
    command -v sudo >/dev/null 2>&1 || return 1
    if [ -n "$interactive" ]; then
        ask "Run this with sudo now? [Y/n]" Y
        case $answer in [Nn]*) return 1 ;; esac
        return 0
    fi
    sudo -n true 2>/dev/null
}
pkg_install() { # pkg_install <why> <pkgs...>
    why=$1
    shift
    [ -n "$pm" ] || { say "$why: install $* with your package manager"; return 1; }
    say "$why needs:  sudo $(pkg_cmd "$@")"
    [ "$pm" = apt ] && say "  (after: sudo apt-get update)"
    root_ok || { say "skipped; run that command yourself later"; return 1; }
    if [ "$pm" = apt ]; then as_root apt-get update -qq || true; fi
    case $pm in
        pacman) as_root pacman -S --needed --noconfirm "$@" ;;
        dnf) as_root dnf install -y "$@" ;;
        apt) as_root env DEBIAN_FRONTEND=noninteractive apt-get install -y "$@" ;;
        zypper) as_root zypper --non-interactive install "$@" ;;
    esac
}
have() { command -v "$1" >/dev/null 2>&1; }

# ---- required: Arduino tools ------------------------------------------------------
say "-- required components --"
gh_tool arduino-cli arduino/arduino-cli || true
gh_tool arduino-fwuploader arduino/arduino-fwuploader || true

cli_cfg="$root/arduino-data/arduino-cli.yaml"
if [ -x "$root/bin/arduino-cli" ]; then
    export ARDUINO_DIRECTORIES_DATA="$root/arduino-data" ARDUINO_DIRECTORIES_DOWNLOADS="$root/arduino-data/staging" ARDUINO_DIRECTORIES_USER="$root/sketches"
    if [ ! -f "$cli_cfg" ]; then
        "$root/bin/arduino-cli" config init --dest-file "$cli_cfg" >/dev/null &&
            "$root/bin/arduino-cli" config set directories.data "$root/arduino-data" --config-file "$cli_cfg" &&
            "$root/bin/arduino-cli" config set directories.downloads "$root/arduino-data/staging" --config-file "$cli_cfg" &&
            "$root/bin/arduino-cli" config set directories.user "$root/sketches" --config-file "$cli_cfg" &&
            say "arduino-cli: config in $cli_cfg (cores go to arduino-data/, sketches to sketches/)"
    fi
    export ARDUINO_CONFIG_FILE="$cli_cfg"
    say "arduino-cli: updating the board index"
    "$root/bin/arduino-cli" core update-index >/dev/null 2>&1 || say "arduino-cli: index update failed (offline?); lowlvl-cli retries later"
fi

# ---- required: C/C++ compiler, clangd, clang-format, clang-tidy ---------------------
if [ "$sys" = Darwin ]; then
    if ! xcode-select -p >/dev/null 2>&1; then
        say "Apple's Command Line Tools (clang, clangd, git) are missing; opening Apple's installer"
        xcode-select --install 2>/dev/null || true
        if [ -n "$interactive" ]; then
            while ! xcode-select -p >/dev/null 2>&1; do
                ask "Finish the Command Line Tools install in the dialog, then press Enter (or type s to skip):" ""
                [ "$answer" = s ] && break
            done
        else
            say "finish that install, then re-run this installer"
        fi
    fi
    # Homebrew's llvm, if already installed, has both; otherwise LLVM's wheels
    llvm=$(brew --prefix llvm 2>/dev/null || true)
    for t in clang-format clang-tidy; do
        have "$t" && continue
        if [ -n "$llvm" ] && [ -x "$llvm/bin/$t" ]; then
            ln -sf "$llvm/bin/$t" "$root/bin/$t" && say "$t: linked from Homebrew's llvm"
        fi
    done
else
    # one question for everything that needs root: packages, serial group, udev rules
    need=
    have gcc || have clang || need="$need compiler"
    have clangd || need="$need clangd"
    have clang-format || need="$need clang-format"
    have clang-tidy || need="$need clang-tidy"
    pkgs=
    if [ -n "$need" ]; then
        case $pm in
            pacman) pkgs="clang gcc" ;;
            dnf) pkgs="clang clang-tools-extra gcc-c++" ;;
            apt) pkgs="clang clangd clang-format clang-tidy g++" ;;
            zypper) pkgs="clang clang-tools gcc-c++" ;;
            *) say "C/C++ ($need ): install clang, clangd, clang-format, clang-tidy and g++ with your package manager" ;;
        esac
    fi
    group=dialout
    grep -q '^uucp:' /etc/group 2>/dev/null && ! grep -q '^dialout:' /etc/group && group='uucp'
    me=$(id -un)
    # the account's groups (a usermod shows here before the next login)
    add_group=
    if [ "$(id -u)" != 0 ] && ! id -nG "$me" 2>/dev/null | tr ' ' '\n' | grep -qx "$group"; then
        add_group=1
    fi
    rules_src="$tmp/lowlvl-cli-$version-$target/60-lowlvl-arduino.rules"
    rules=
    if [ -f "$rules_src" ] && command -v udevadm >/dev/null 2>&1 &&
        ! cmp -s "$rules_src" /etc/udev/rules.d/60-lowlvl-arduino.rules &&
        ! cmp -s "$rules_src" /usr/lib/udev/rules.d/60-lowlvl-arduino.rules; then
        rules=1
    fi
    if [ -n "$pkgs" ] || [ -n "$add_group" ] || [ -n "$rules" ]; then
        say "system setup (needs sudo):"
        [ -n "$pkgs" ] && say "  C/C++ tools ($need ):  sudo $(pkg_cmd "$pkgs")"
        [ -n "$add_group" ] && say "  serial ports for your user:  sudo usermod -aG $group $me"
        [ -n "$rules" ] && say "  board access, keep ModemManager away from boards:  sudo install -m 644 60-lowlvl-arduino.rules /etc/udev/rules.d/"
        if root_ok; then
            if [ -n "$pkgs" ]; then
                [ "$pm" = apt ] && { as_root apt-get update -qq || true; }
                # shellcheck disable=SC2086 # word splitting is the point
                case $pm in
                    pacman) as_root pacman -S --needed --noconfirm $pkgs ;;
                    dnf) as_root dnf install -y $pkgs ;;
                    apt) as_root env DEBIAN_FRONTEND=noninteractive apt-get install -y $pkgs ;;
                    zypper) as_root zypper --non-interactive install $pkgs ;;
                esac || say "package install failed; the doctor shows what is missing"
            fi
            if [ -n "$add_group" ]; then
                as_root usermod -aG "$group" "$me" && say "added you to '$group' (log out and back in once to use it)"
            fi
            if [ -n "$rules" ]; then
                as_root install -m 644 "$rules_src" /etc/udev/rules.d/60-lowlvl-arduino.rules &&
                    as_root udevadm control --reload-rules && { as_root udevadm trigger --subsystem-match=tty 2>/dev/null || true; } &&
                    say "installed /etc/udev/rules.d/60-lowlvl-arduino.rules"
            fi
        else
            say "skipped; run those commands yourself later (the doctor lists them too)"
        fi
    fi
fi
# no package manager, or declined: LLVM's static builds need no admin rights
for t in clang-format clang-tidy; do
    if ! have "$t"; then
        v=$CLANG_FORMAT_VERSION
        [ "$t" = clang-tidy ] && v=$CLANG_TIDY_VERSION
        wheel_tool "$t" "$v" || say "$t: could not install it; the doctor shows how"
    fi
done

# ---- optional add-ons -------------------------------------------------------------
xpack_openocd() {
    v=0.12.0-7
    case "$sys-$arch" in
        Darwin-aarch64) p=darwin-arm64 ;;
        Darwin-x86_64) p=darwin-x64 ;;
        Linux-aarch64) p=linux-arm64 ;;
        Linux-x86_64) p=linux-x64 ;;
        *) return 1 ;;
    esac
    [ -x "$root/tools/openocd/bin/openocd" ] && {
        record_installed openocd "" "" tools/openocd
        say "openocd: already installed"
        return 0
    }
    a="xpack-openocd-$v-$p.tar.gz"
    base="https://github.com/xpack-dev-tools/openocd-xpack/releases/download/v$v"
    say "downloading $a (xPack OpenOCD)"
    fetch "$base/$a" "$tmp/$a" progress && fetch "$base/$a.sha" "$tmp/$a.sha" || return 1
    verify_sha "$tmp/$a" "$(awk '{ print $1; exit }' "$tmp/$a.sha")" || { say "SHA-256 mismatch for $a"; return 1; }
    mkdir -p "$root/tools" && rm -rf "$root/tools/openocd" "$root/tools/xpack-openocd-$v"
    tar -xzf "$tmp/$a" -C "$root/tools" && mv "$root/tools/xpack-openocd-$v" "$root/tools/openocd"
    record_installed openocd "" "" tools/openocd
    say "installed OpenOCD $v into $root/tools/openocd (sha256 ok)"
}

pio_venv() {
    have python3 || { say "PlatformIO needs python3"; return 1; }
    [ -x "$root/bin/pio" ] && {
        record_installed pio "" "" tools/platformio bin/pio
        say "pio: already installed"
        return 0
    }
    say "installing PlatformIO Core into $root/tools/platformio"
    python3 -m venv "$root/tools/platformio" &&
        "$root/tools/platformio/bin/python" -m pip install -q --disable-pip-version-check platformio &&
        ln -sf "$root/tools/platformio/bin/pio" "$root/bin/pio" &&
        record_installed pio "" "" tools/platformio bin/pio &&
        say "installed $("$root/bin/pio" --version 2>/dev/null)"
}

ESP32_URL=https://espressif.github.io/arduino-esp32/package_esp32_index.json
starter_cores() { # starter_cores <letters: a r e>
    [ -x "$root/bin/arduino-cli" ] || { say "starter cores need arduino-cli"; return 1; }
    cli="$root/bin/arduino-cli"
    case $1 in *e*)
        "$cli" config add board_manager.additional_urls "$ESP32_URL" --config-file "$cli_cfg" 2>/dev/null || true
        "$cli" core update-index >/dev/null 2>&1 || true ;;
    esac
    for c in $(printf '%s' "$1" | sed 's/./& /g'); do
        case $c in
            a) core=arduino:avr ;;
            r) core=arduino:renesas_uno ;;
            e) core=esp32:esp32 ;;
            *) continue ;;
        esac
        say "installing board core $core"
        "$cli" core install "$core" || say "$core failed; try again from the Boards Manager"
    done
}

addon() { # addon <n>
    case $1 in
        1)
            if [ "$sys" = Darwin ]; then
                if have brew; then brew install cppcheck; else say "cppcheck: install Homebrew (brew.sh), then: brew install cppcheck"; fi
            else
                pkg_install "cppcheck" cppcheck || true
            fi
            ;;
        2)
            xpack_openocd || say "openocd: download failed"
            if [ "$sys" = Linux ]; then
                pkg_install "gdb" gdb || true
            else
                say "gdb: macOS uses lldb (Command Line Tools); board debuggers come with their cores"
            fi
            ;;
        5) (install_app lowlvl-desktop) || say "lowlvl-desktop was not installed" ;;
        6) (install_app lowlvl-sim) || say "lowlvl-sim was not installed" ;;
        7) (install_learn) || say "lowlvl was not installed" ;;
        3) pio_venv || true ;;
        4)
            cores=are
            if [ -n "$interactive" ] && [ "$optional" != all ]; then
                ask "Cores: a = Arduino AVR (Uno, Nano, Mega), r = Uno R4, e = ESP32 / XIAO ESP32. Letters (are):" are
                cores=$answer
            fi
            starter_cores "$cores"
            ;;
    esac
}

picks=
case $optional in
    all) picks="1 2 3 4 5 6 7" ;;
    ask)
        if [ -n "$interactive" ]; then
            cat >/dev/tty <<'MENU'

Optional add-ons (type numbers separated by spaces, a = all, Enter = skip):
  1  cppcheck        Extra C/C++ static bug scanner (alternative/companion to clang-tidy).
  2  gdb / openocd   Hardware step-by-step debugger for Uno R4, ESP32-S3, RP2040 and SAMD boards.
  3  PlatformIO Core Optional bridge to run native pio builds/tests on existing PlatformIO projects.
  4  Starter cores   Pre-install Arduino AVR, Uno R4 (renesas_uno) or ESP32 right now.
  5  lowlvl-desktop  The same IDE in its own window.
  6  lowlvl-sim      Circuit and microcontroller simulator that links with lowlvl-cli.
  7  lowlvl          Learning Roadmap: ten levels of electronics and firmware exercises.
MENU
            ask ">" ""
            case $answer in [Aa]*) picks="1 2 3 4 5 6 7" ;; *) picks=$answer ;; esac
        fi
        ;;
esac
for n in $picks; do
    case $n in [1-7]) addon "$n" ;; *) say "ignoring '$n'" ;; esac
done

for t in clang-format clang-tidy; do
    [ -x "$root/bin/$t" ] && record_installed "$t" "" "" "bin/$t"
done
[ -x "$root/bin/pio" ] && record_installed pio "" "" tools/platformio bin/pio
[ -x "$root/tools/openocd/bin/openocd" ] && record_installed openocd "" "" tools/openocd

finish
# A launcher that opens lowlvl-cli in your terminal (macOS .app, Linux .desktop).
if [ -z "$icon" ] && [ -n "$interactive" ]; then
    ask "Create a desktop icon for lowlvl-cli? [y/N]" n
    case $answer in [Yy]*) icon=1 ;; esac
fi
if [ -n "$icon" ]; then
    "$root/bin/lowlvl-cli" --install-desktop-icon || say "desktop icon skipped (run: lowlvl-cli --install-desktop-icon)"
fi
say "-- environment doctor --"
LOWLVL_HOME="$root" "$root/bin/lowlvl-cli" --doctor | tail -n 30 || true
