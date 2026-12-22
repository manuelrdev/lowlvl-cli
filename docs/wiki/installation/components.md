---
title: Installed Components & Why
nav: Installed Components & Why
description: What the installer puts on your computer, what each piece is for, and which ones you can skip.
---
## Required components

These are installed every time, because the core features need them. Anything you already have is detected and kept.

| Component | What it does for you |
|---|---|
| **lowlvl-cli** | One native binary (Rust), nothing else to install to run it |
| **arduino-cli** | compiles and uploads for every Arduino-compatible board, and powers the Boards and Library Managers. The same engine the Arduino IDE 2 uses |
| **arduino-fwuploader** | updates the Wi-Fi/Bluetooth module firmware on boards such as the UNO R4 WiFi, Nano 33 IoT and MKR WiFi 1010 |
| **C/C++ compiler** (clang or gcc) | builds plain C/C++ programs that run on your computer |
| **clangd** | live errors, completion, hover info and go-to-definition while you type |
| **clang-format** | Auto Format ([[Ctrl+T]]) |
| **clang-tidy** | the Static Code Check, which finds likely bugs without running the code |

Where the C/C++ tools come from:

::: tabs
@@ macOS
Apple's **Command Line Tools** (clang, clangd), installed through Apple's own dialog if missing. clang-format and clang-tidy come from Homebrew's `llvm` if you have it, otherwise from LLVM's official builds, placed in the Developer folder.
@@ Windows
**WinLibs**: a portable GCC + LLVM bundle (gcc, g++, clang, clangd, clang-format, clang-tidy, gdb), unpacked into `tools\mingw64` with no administrator rights. Skipped if these tools are already installed.
@@ Linux
Your distribution's packages (`clang`, `clangd`, `gcc`, …), installed with your package manager after you agree to the `sudo` command shown. If you decline, clang-format and clang-tidy come from LLVM's own builds without root.
:::

> [!NOTE] Compilers for boards
> You don't install compilers for boards (avr-gcc, the ESP32 toolchains and so on) yourself. Each board core brings its own when you install it from the Boards Manager.

## Optional add-ons

Offered in the installer's menu. Skip them unless you need them; you can add them later by running the installer again.

| Add-on | Install it if… |
|---|---|
| **cppcheck** | you want a second opinion in the Static Code Check. It finds different bugs from clang-tidy |
| **gdb / OpenOCD** | you want to step through code on the board with breakpoints. Needs a board or probe that supports debugging (UNO R4, ESP32-S3, RP2040, SAMD) |
| **PlatformIO Core** | you have PlatformIO projects and want to keep building them with PlatformIO itself. Installed in its own folder, separate from the rest of your system |
| **lowlvl-desktop** (macOS, Linux) | you want the IDE in its own window. Also `--with-desktop` |
| **lowlvl-sim** (macOS, Linux) | you want the [circuit simulator](wiki:guides/circuit-simulator). Also `--with-sim` |
| **lowlvl** | you want the exercises of the [Learning Roadmap](wiki:roadmap/start). Also `--with-learn` |
| **Starter cores** | you want Arduino AVR, UNO R4 or ESP32 ready immediately instead of installing them from the Boards Manager later |

## System changes (Linux only)

Only on Linux, and only after you say yes:

| Change | Why |
|---|---|
| add you to the `uucp` or `dialout` group | serial ports belong to this group; without it you get "permission denied" opening a board |
| install `60-lowlvl-arduino.rules` | gives your user access to common boards, bootloaders and debug probes, and keeps ModemManager from probing boards, which breaks uploads |

## Shell and PATH changes

The installer adds two things to your shell's startup files (`.zshrc`, `.bashrc`, fish's `config.fish`), inside a marked block it replaces on every run:

```sh title="~/.zshrc"
# >>> lowlvl-cli >>>
export LOWLVL_HOME="$HOME/Developer/lowlvl-cli"
case ":$PATH:" in *":$LOWLVL_HOME/bin:"*) ;; *) export PATH="$LOWLVL_HOME/bin:$PATH" ;; esac
# <<< lowlvl-cli <<<
```

On Windows it adds the `bin` folders to your **user** PATH and sets `LOWLVL_HOME`. Use `--no-profile` (or `-NoPathUpdate`) to skip this.

## Licenses

lowlvl-cli is Apache-2.0. arduino-cli and arduino-fwuploader are GPL-3.0 / AGPL-3.0 programs from Arduino. lowlvl-cli only **runs** them as separate programs and never includes their code. The compilers and other tools keep their own licenses.

## What's not installed

- No background services, no startup items and no browser extensions.
- Nothing outside the Developer folder, except your shell setup, the Linux changes above if you agree, and macOS's Command Line Tools through Apple's installer.
- No telemetry. lowlvl-cli only goes online to check for updates (see [Auto Updates & Board Firmware](wiki:hardware/updates)).
