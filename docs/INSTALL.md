# Installing lowlvl-cli

lowlvl-cli is one executable with no runtime dependencies. Pick any method
below. None of them needs Administrator or `sudo`, except the optional Linux
udev rules.

Release builds:

| Archive | For |
|---|---|
| `lowlvl-cli-<ver>-x86_64-pc-windows-msvc.zip` | Windows 10/11 x64 (also runs on ARM64 Windows through emulation) |
| `lowlvl-cli-<ver>-aarch64-apple-darwin.tar.gz` | macOS on Apple Silicon |
| `lowlvl-cli-<ver>-x86_64-apple-darwin.tar.gz` | macOS on Intel |
| `lowlvl-cli-<ver>-x86_64-unknown-linux-musl.tar.gz` | Linux x86_64, **fully static** (any distro) — recommended |
| `lowlvl-cli-<ver>-aarch64-unknown-linux-musl.tar.gz` | Linux ARM64 (Raspberry Pi 4/5 with a 64-bit OS, ARM laptops), fully static |
| `lowlvl-cli-<ver>-x86_64-unknown-linux-gnu.tar.gz` | Linux x86_64, glibc ≥ 2.35 |
| `lowlvl-cli-<ver>-aarch64-unknown-linux-gnu.tar.gz` | Linux ARM64, glibc ≥ 2.35 |
| `checksums.txt`, `checksums.txt.minisig` | SHA-256 of every archive and its signature |

Each archive contains `lowlvl-cli` (`.exe` on Windows), `LICENSE`, `NOTICE`,
`THIRD_PARTY_LICENSES.md`, `README.md`, `CHANGELOG.md` and the docs. The Linux
archives also contain `60-lowlvl-arduino.rules`.

## Install script (macOS, Linux)

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
```

It picks the right archive (musl on Linux, native on Apple Silicon even under
Rosetta), checks the SHA-256 against `checksums.txt`, and checks the minisign
signature too if minisign 2.0 or newer is installed. It then installs into a
**Developer folder** with this layout:

```text
<Developer>/lowlvl-cli/
├── bin/           lowlvl-cli, and optionally arduino-cli and arduino-fwuploader
├── config/        config.toml
├── themes/        custom and downloaded themes
├── arduino-data/  arduino-cli cores, packages, downloads, staging
├── sketches/      default sketchbook and C/C++ projects
└── logs/          crash and serial logs
```

Which folder:

1. `/Developer/lowlvl-cli` if `/Developer` exists and you can write to it.
2. Otherwise, on **macOS**, `~/Developer/lowlvl-cli`: the startup disk's root is
   read-only (System Integrity Protection), so `/Developer` can't be created.
   The script explains this and asks `[Y/n]`; answer `n` to type another folder.
3. On **Linux** it asks: `1` create `/Developer` (sudo is used only for this,
   and the folder is then owned by you), `2` `~/Developer` (the default), or
   `3` a custom path.

Questions are read from the terminal, so they work with `curl | sh`. Without a
terminal, or with `--yes`, the defaults are used. If `~/.local/bin` is on your
PATH, a `lowlvl-cli` link is placed there (replacing an older copy); otherwise
the script prints the line to add `<root>/bin` to your PATH. Settings and
themes from `~/.config/lowlvl-cli` are copied (not moved) on first install.

To read the script before running it:

```sh
curl -fsSLO https://manuelrdev.github.io/lowlvl-cli/install.sh
less install.sh
sh install.sh
```

Options go after `sh -s --`, for example
`curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --yes --with-arduino-cli`:

| Option | Meaning |
|---|---|
| `-y`, `--yes` | ask nothing, use the defaults |
| `--install-dir DIR` | the lowlvl-cli root folder, e.g. `~/tools/lowlvl-cli` |
| `--with-arduino-cli` | also download arduino-cli into `bin/` (asked otherwise) |
| `--with-fwuploader` | also download arduino-fwuploader into `bin/` |
| `--no-extras` | download neither |

The extras come from the `arduino/arduino-cli` and `arduino/arduino-fwuploader`
GitHub releases and are checked against those releases' SHA-256 lists. They
are separate programs (GPL-3.0 / AGPL-3.0) that lowlvl-cli only runs.

Environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `LOWLVL_VERSION` | latest | e.g. `0.2.0` |
| `LOWLVL_HOME` | — | same as `--install-dir` |
| `LOWLVL_YES` | — | `1` = same as `--yes` |
| `LOWLVL_INSTALL_DIR` | — | legacy: put only the binary in this folder, no layout |
| `LOWLVL_ARCHIVE_DIR` | — | install offline from a folder that holds the archive and `checksums.txt` |

## Install script (Windows)

In PowerShell (Windows PowerShell 5.1 or PowerShell 7):

```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```

It installs into `C:\Developer\lowlvl-cli` (same layout as above) when
`C:\Developer` exists. Otherwise it asks:

```text
Folder 'C:\Developer' was not found on your local disk. Create 'C:\Developer' and save
lowlvl-cli and all project/SDK files there for easy access? [Y/n]
```

`Y` (the default) creates it; `n` asks for another folder (default
`%USERPROFILE%\Developer\lowlvl-cli`). If a folder can't be created, you're
asked again instead of the script failing. `<root>\bin` is added to your
**user** PATH (an older `%LOCALAPPDATA%\Programs\lowlvl-cli` entry is removed
from it so it can't shadow the new copy). Open a new terminal afterwards.

With the one-liner, set options as environment variables first
(`$env:LOWLVL_YES=1`, `$env:LOWLVL_HOME='D:\Dev\lowlvl-cli'`,
`$env:LOWLVL_WITH_ARDUINO_CLI=1`, `$env:LOWLVL_WITH_FWUPLOADER=1`), or save the
script and pass parameters:

```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 -OutFile install.ps1
.\install.ps1 -Yes -InstallDir D:\Dev\lowlvl-cli -WithArduinoCli -NoPathUpdate
```

If script execution is blocked, run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned`
once, or use the one-liner above (piping to `iex` doesn't need it).

lowlvl-cli works best in **Windows Terminal** (it's the default terminal on
Windows 11). The old console host (conhost) works too, but has fewer colors.

## Homebrew (macOS, Linux)

The repository is its own tap:

```sh
brew tap manuelrdev/lowlvl-cli https://github.com/manuelrdev/lowlvl-cli
brew install lowlvl-cli
```

The formula installs the prebuilt, signed release archive (static musl build on
Linux).

## Arch Linux / CachyOS

`packaging/aur/PKGBUILD` builds from source; `packaging/aur-bin/PKGBUILD`
installs the static release binary. Once they're published to the AUR:

```sh
paru -S lowlvl-cli        # or: yay -S lowlvl-cli-bin
```

Until then, build locally:

```sh
git clone https://github.com/manuelrdev/lowlvl-cli
cd lowlvl-cli/packaging/aur-bin && makepkg -si
```

Both packages install the udev rules to `/usr/lib/udev/rules.d/`. Then add
yourself to the `uucp` group (see [DRIVERS.md](DRIVERS.md#arch-linux--cachyos)).

## Fedora

`packaging/fedora/lowlvl-cli.spec` builds from source with cargo. It needs
network access to crates.io during the build, so in COPR enable *"Enable internet
access during builds"*. To build locally:

```sh
sudo dnf install rpm-build rpmdevtools cargo rust gcc clang systemd-rpm-macros
rpmdev-setuptree
spectool -g -R packaging/fedora/lowlvl-cli.spec
rpmbuild -ba packaging/fedora/lowlvl-cli.spec
sudo dnf install ~/rpmbuild/RPMS/*/lowlvl-cli-*.rpm
```

Or use the static binary with the install script.

## Debian / Ubuntu

Use the install script or the static musl archive. A `.deb` isn't provided yet.

## From source with cargo

Needs Rust 1.89 or newer ([rustup](https://rustup.rs)) and a C compiler
(rustls's crypto backend, aws-lc, is compiled from C): Xcode Command Line Tools
on macOS, `build-essential`/`base-devel`/`gcc` on Linux, or Visual Studio Build
Tools on Windows.

```sh
cargo install --locked --git https://github.com/manuelrdev/lowlvl-cli lowlvl-cli
```

Or from a checkout:

```sh
git clone https://github.com/manuelrdev/lowlvl-cli
cd lowlvl-cli
cargo build --release --locked
./target/release/lowlvl-cli --version
```

For a fully static Linux binary: `rustup target add x86_64-unknown-linux-musl`,
install `musl-tools` (Debian/Ubuntu) or `musl` (Arch/Fedora), then run
`cargo build --release --locked --target x86_64-unknown-linux-musl`.

## Verifying a download

Every release has `checksums.txt` (SHA-256 of each archive) and
`checksums.txt.minisig` (a [minisign](https://jedisct1.github.io/minisign/)
signature over it). The release key is a minisign 2 **post-quantum (SLH-DSA)**
key, so verifying by hand needs **minisign 2.0 or newer** (`brew install
minisign`). Distribution packages such as Ubuntu's minisign 0.11 are too old.
The built-in updater doesn't need minisign at all. The release public key is in `minisign.pub` at the root
of the repository, and in every release's notes.

```sh
minisign -Vm checksums.txt -x checksums.txt.minisig -p minisign.pub   # 1. signed by the release key
sha256sum -c checksums.txt --ignore-missing     # 2. your archive matches (macOS: shasum -a 256 -c)
gh attestation verify lowlvl-cli-*.tar.gz --repo manuelrdev/lowlvl-cli   # optional: built by this repo's CI
```

On Windows: `Get-FileHash .\lowlvl-cli-<ver>-x86_64-pc-windows-msvc.zip`, then
compare the hash with the line in `checksums.txt`. minisign 2 for Windows is
on its [releases page](https://github.com/jedisct1/minisign/releases).

## macOS Gatekeeper

The binaries aren't notarized. A binary installed by the script or Homebrew
runs normally (curl and Homebrew don't set the quarantine flag). If you
downloaded the archive with a browser and macOS refuses to open it, run:

```sh
xattr -d com.apple.quarantine ./lowlvl-cli
```

## Updating

```sh
lowlvl-cli --update
```

Or use **Help → Check for Updates** on the Home window. The updater:

1. asks the GitHub Releases API for the latest version;
2. downloads `checksums.txt` and `checksums.txt.minisig` and verifies the
   signature with the public key compiled into your binary;
3. downloads your platform's archive (HTTPS only, from GitHub hosts only, at
   most 64 MiB) and checks its SHA-256;
4. extracts only the `lowlvl-cli` executable and swaps it in atomically. A
   running `lowlvl-cli.exe` on Windows is renamed aside first. Any failure rolls
   back.

lowlvl-cli also checks by itself after start-up (at most every 6 hours, with
a 4-second timeout, and never with `--offline`). A newer version shows a `⬆`
badge in the status bar and a banner on the Home window:
`[U] Update Now  [S] Skip Version  [Esc] Later`. **U** runs the verified update
above and then offers to restart; **S** stores `updates.skipped_cli_version`.
Turn the check off in Preferences (*Check for lowlvl-cli updates*). Package-manager installs
should be updated with the package manager instead (`brew upgrade`, `paru`,
`dnf`).

## Uninstalling

For an installer (Developer folder) install, delete `<Developer>/lowlvl-cli/`
(after moving your sketches out of `sketches/`), the `~/.local/bin/lowlvl-cli`
link if one was made, and on Windows the `bin` folder's entry in your user PATH.

Older installs and manual copies: delete the binary and, if you want, your settings:

| | Binary | Settings and themes | Cache and logs |
|---|---|---|---|
| Linux | `~/.local/bin/lowlvl-cli` | `~/.config/lowlvl-cli/` | `~/.cache/lowlvl-cli/` |
| macOS | `~/.local/bin/lowlvl-cli` | `~/.config/lowlvl-cli/` | `~/Library/Caches/lowlvl-cli/` |
| Windows | `%LOCALAPPDATA%\Programs\lowlvl-cli\` | `%APPDATA%\lowlvl-cli\` | `%LOCALAPPDATA%\lowlvl-cli\` |

On Windows, also remove the folder from your user PATH (*Settings → System →
About → Advanced system settings → Environment Variables*). Projects keep a
`.lowlvl/` folder (build output, clangd data, serial logs) that you can delete. Homebrew,
AUR and RPM installs are removed with their package manager.
