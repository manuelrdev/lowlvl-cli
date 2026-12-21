---
title: Step-by-Step Install
nav: Step-by-Step Install
description: Install lowlvl-cli on macOS (Apple Silicon and Intel), Windows and Linux (CachyOS/Arch, Fedora, Ubuntu/Debian), with one command or by hand.
---
## Before you start

- **Time:** about 2 minutes, plus downloads. Windows takes longer the first time because it fetches a full C/C++ toolchain (424 MB).
- **Rights:** no administrator rights are needed. On Linux, one optional step uses `sudo`, and only after showing you the exact command and asking.
- **Disk:** about 30 MB for lowlvl-cli and the board tools; board cores add 100 MB to 1 GB each, installed later as you need them.

The one-line installer is the easiest route. It puts everything in one [Developer folder](wiki:installation/developer-folder), installs the [required components](wiki:installation/components), verifies each download's SHA-256, and finishes by running the Environment Doctor.

## One-line install

::: tabs
@@ macOS
Works on **Apple Silicon** (M1 and later) and **Intel** Macs. The installer picks the right build, even if your terminal runs under Rosetta.

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
```

What happens:

1. **Folder.** macOS keeps the root of the startup disk read-only, so `/Developer` can't be created there. The installer explains this and offers `~/Developer/lowlvl-cli` instead. Press [[Enter]] to accept, or [[n]] to type another folder.
2. **Compiler.** If Apple's Command Line Tools (clang, clangd) are missing, Apple's installer dialog opens. Click **Install**, wait for it to finish, and the script carries on.
3. **Formatter and checker.** clang-format and clang-tidy aren't part of Apple's tools. They're taken from Homebrew's `llvm` if you have it, otherwise from LLVM's official builds, checked by SHA-256.
4. **Board tools.** arduino-cli and arduino-fwuploader go into the folder's `bin/`.
5. **Extras menu.** Pick optional add-ons by number, or press [[Enter]] to skip (see below).
6. **Shell setup.** `LOWLVL_HOME` and the `bin/` folder are added to `~/.zshrc` (and bash and fish, if you use them).

Open a new terminal window, then run `lowlvl-cli`.
@@ Windows
Works on Windows 10 and 11 (x64; ARM64 runs it through emulation). Use **Windows Terminal**; on Windows 11 it's the default.

```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```

What happens:

1. **Folder.** If `C:\Developer` doesn't exist, you're asked whether to create it. Press [[Enter]] for yes, or [[n]] to choose another folder (the default suggestion is `%USERPROFILE%\Developer\lowlvl-cli`).
2. **Board tools.** arduino-cli and arduino-fwuploader go into the folder's `bin\`.
3. **C/C++ toolchain.** WinLibs (GCC and LLVM: gcc, g++, clang, clangd, clang-format, clang-tidy, gdb) is downloaded with a progress bar, checked against a pinned SHA-256, and unpacked into `tools\mingw64`. It's skipped if you already have these tools.
4. **Extras menu.** Pick optional add-ons by number, or press [[Enter]] to skip.
5. **PATH.** The `bin` folders are added to your **user** PATH, and `LOWLVL_HOME` is set.

Close the terminal and open a new one, then run `lowlvl-cli`.

> [!NOTE]
> Nothing here needs administrator rights. Only the optional **cppcheck** add-on uses its own installer (through winget), which may show a Windows permission prompt. Decline it to skip.
@@ Linux
Works on any x86_64 or ARM64 distro: the default build is fully static. The installer knows CachyOS/Arch, Fedora, Ubuntu/Debian and openSUSE package managers.

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
```

What happens:

1. **Folder.** You choose: `1` create `/Developer` (needs sudo once; the folder is then yours), `2` `~/Developer` (the default), or `3` a custom path.
2. **Board tools.** arduino-cli and arduino-fwuploader go into the folder's `bin/`.
3. **System setup, one question.** The installer lists what needs root and asks once, `Run this with sudo now? [Y/n]`:
   - your distro's C/C++ packages, if any are missing;
   - adding you to the serial-port group (`uucp` on Arch/CachyOS, `dialout` elsewhere);
   - installing the board udev rules, which give you access to boards and keep ModemManager from interfering with uploads.
4. **Extras menu.** Pick optional add-ons by number, or press [[Enter]] to skip.
5. **Shell setup.** `LOWLVL_HOME` and the `bin/` folder are added to `~/.bashrc`, `~/.zshrc` and fish's `config.fish`.

Then **log out and back in once**, so the new serial-port group applies, and run `lowlvl-cli`.

The packages it installs, per distro:

| Distro | Command it shows |
|---|---|
| CachyOS, Arch, Manjaro | `sudo pacman -S --needed clang gcc` |
| Fedora | `sudo dnf install clang clang-tools-extra gcc-c++` |
| Ubuntu, Debian, Mint, Raspberry Pi OS | `sudo apt-get install clang clangd clang-format clang-tidy g++` |

> [!TIP]
> If you say no to sudo, everything else still installs. clang-format and clang-tidy then come from LLVM's own builds without root, and the Doctor shows the one command that's left for you to run later.
:::

### The extras menu

```output
Optional add-ons (type numbers separated by spaces, a = all, Enter = skip):
  1  cppcheck        Extra C/C++ static bug scanner (alternative/companion to clang-tidy).
  2  gdb / openocd   Hardware step-by-step debugger for Uno R4, ESP32-S3, RP2040 and SAMD boards.
  3  PlatformIO Core Optional bridge to run native pio builds/tests on existing PlatformIO projects.
  4  Starter cores   Pre-install Arduino AVR, Uno R4 (renesas_uno) or ESP32 right now.
>
```

Type for example `1 4` and [[Enter]]. With **4** you then pick cores by letter: `a` Arduino AVR, `r` Uno R4, `e` ESP32 / XIAO ESP32. You can install all of these later too, so skipping is fine. What each one is for: [Installed Components & Why](wiki:installation/components).

### Check that it worked

The installer ends by running the Doctor. You can run it any time:

```sh
lowlvl-cli --doctor
```

```output
[ OK ] arduino-cli          1.6.1 (~/Developer/lowlvl-cli/bin/arduino-cli)
[ OK ] clangd               …
…
12 ok, 0 warnings, 0 failures
```

**0 failures** means you're ready. Anything else comes with the fix on the next line; see [Environment Doctor & Troubleshooting](wiki:reference/doctor).

## Installer options

::: tabs
@@ macOS
Options go after `sh -s --`:

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --yes --all-optional
```

| Option | What it does |
|---|---|
| `--yes` | ask nothing; required components only |
| `--all-optional` | also install every add-on from the menu |
| `--install-dir DIR` | use this folder as the lowlvl-cli root |
| `--no-extras` | skip the add-ons menu |
| `--no-deps` | only lowlvl-cli and the folder layout (offline machines) |
| `--no-profile` | don't edit your shell startup files |
| `--desktop-icon` | add a lowlvl-cli icon to the Desktop and Applications |
@@ Windows
With the one-liner, set options as environment variables first:

```powershell
$env:LOWLVL_YES=1; $env:LOWLVL_HOME='D:\Dev\lowlvl-cli'
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```

Or save the script and pass parameters:

```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 -OutFile install.ps1
.\install.ps1 -Yes -AllOptional -InstallDir D:\Dev\lowlvl-cli
```

| Parameter | What it does |
|---|---|
| `-Yes` | ask nothing; required components only |
| `-AllOptional` | also install every add-on |
| `-InstallDir DIR` | use this folder as the lowlvl-cli root |
| `-NoExtras` | skip the add-ons menu |
| `-NoDeps` | only lowlvl-cli and the folder layout |
| `-WithToolchain` | install WinLibs even if compilers are already found |
| `-NoPathUpdate` | don't change your user PATH or `LOWLVL_HOME` |
| `-DesktopIcon` | add a lowlvl-cli shortcut to the Desktop and Start menu (`$env:LOWLVL_DESKTOP_ICON=1` with the one-liner) |

If PowerShell refuses to run the saved script, run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` once. The one-liner doesn't need this.
@@ Linux
Options go after `sh -s --`:

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --yes --all-optional
```

| Option | What it does |
|---|---|
| `--yes` | ask nothing; required components only, sudo only if it needs no password |
| `--all-optional` | also install every add-on from the menu |
| `--install-dir DIR` | use this folder as the lowlvl-cli root |
| `--no-extras` | skip the add-ons menu |
| `--no-deps` | only lowlvl-cli and the folder layout (offline machines) |
| `--no-profile` | don't edit your shell startup files |
| `--desktop-icon` | add a lowlvl-cli launcher to the Desktop and the application menu |
:::

## Desktop icon

The interactive installer asks whether to add a desktop icon. You can also add one later from **Preferences → Application → Create Desktop Icon**, or from a shell:

```sh
lowlvl-cli --install-desktop-icon
```

| System | What it creates | Opens in |
|---|---|---|
| macOS | `lowlvl-cli.app` on the Desktop and in `~/Applications` | Ghostty, then iTerm2, then Terminal |
| Windows | `lowlvl-cli.lnk` on the Desktop and in the Start menu | Windows Terminal, or a console window |
| Linux | `lowlvl-cli.desktop` in the application menu and on the Desktop, with its icon | your default terminal |

Running it again replaces the old icon. Delete the files above to remove it.

> [!TIP]
> Running the installer again is safe. It keeps what's already there and adds only what's missing, which makes it the easiest way to repair an install.

## Read the script first

Piping a script into a shell means trusting it. To read it before running it:

::: tabs
@@ macOS
```sh
curl -fsSLO https://manuelrdev.github.io/lowlvl-cli/install.sh
less install.sh
sh install.sh
```
@@ Windows
```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 -OutFile install.ps1
notepad install.ps1
.\install.ps1
```
@@ Linux
```sh
curl -fsSLO https://manuelrdev.github.io/lowlvl-cli/install.sh
less install.sh
sh install.sh
```
:::

## Manual install

lowlvl-cli itself is a single file with no dependencies. To install it by hand:

1. Download the archive for your system from the [releases page](https://github.com/manuelrdev/lowlvl-cli/releases/latest), plus `checksums.txt`.
2. Check it (see [Security, Checksums & Minisign](wiki:reference/security#checking-a-download)).
3. Unpack it and put `lowlvl-cli` (`lowlvl-cli.exe` on Windows) in a folder on your PATH.
4. Install the [required components](wiki:installation/components) yourself, then run `lowlvl-cli --doctor`.

| Your system | Archive |
|---|---|
| macOS, Apple Silicon | `lowlvl-cli-<version>-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `lowlvl-cli-<version>-x86_64-apple-darwin.tar.gz` |
| Windows 10/11 | `lowlvl-cli-<version>-x86_64-pc-windows-msvc.zip` |
| Linux x86_64 (any distro) | `lowlvl-cli-<version>-x86_64-unknown-linux-musl.tar.gz` |
| Linux ARM64, Raspberry Pi 4/5 (64-bit OS) | `lowlvl-cli-<version>-aarch64-unknown-linux-musl.tar.gz` |

> [!WARNING] macOS: "cannot be opened"
> A file downloaded with a web browser is quarantined by macOS, and lowlvl-cli isn't notarized by Apple. After checking the download, clear the flag with `xattr -d com.apple.quarantine ./lowlvl-cli`. The install script and Homebrew don't have this problem.

### Package managers

::: tabs
@@ macOS
```sh
brew tap manuelrdev/lowlvl-cli https://github.com/manuelrdev/lowlvl-cli
brew install lowlvl-cli
```
@@ Windows
Use the one-line installer or the zip. A winget package isn't available yet.
@@ Linux
On **CachyOS / Arch**, build the AUR package from the repository:

```sh
git clone https://github.com/manuelrdev/lowlvl-cli
cd lowlvl-cli/packaging/aur-bin && makepkg -si
```

On **Fedora**, an RPM spec is in `packaging/fedora/`. On **Ubuntu / Debian**, use the installer or the static archive; a `.deb` isn't provided yet. Homebrew on Linux works too.
:::

Package-manager installs put lowlvl-cli in the usual system places instead of a Developer folder, and you install arduino-cli and the compilers with the same package manager. The Doctor tells you what's missing.

### From source

With Rust 1.89 or newer and a C compiler:

```sh
cargo install --locked --git https://github.com/manuelrdev/lowlvl-cli lowlvl-cli
```

## Uninstalling

Move your sketches out of `sketches/`, then delete the Developer folder (for example `~/Developer/lowlvl-cli`). Remove the block between `# >>> lowlvl-cli >>>` and `# <<< lowlvl-cli <<<` from your shell startup files, or on Windows the folder's entries from your user PATH. Package-manager installs are removed with the package manager.
