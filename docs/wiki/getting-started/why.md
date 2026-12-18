---
title: Why lowlvl-cli?
description: What lowlvl-cli is, who it's for, and how it compares with the Arduino IDE and PlatformIO.
---
## In one sentence

lowlvl-cli is a complete Arduino and C/C++ development environment (editor, compiler errors, upload, Serial Monitor and Plotter, board and library managers) in **one small program that runs in your terminal**.

## Who it's for

- **People on modest hardware.** It starts in about 12 ms and uses about 9 MB of RAM with a sketch and the Serial Monitor open. Old laptops, Raspberry Pis and school computers run it comfortably.
- **People who work over SSH.** Edit and flash a board plugged into a Pi on your desk, from anywhere, with nothing but a terminal.
- **Keyboard people.** Every action has a key, and the Command Palette ([[F1]]) finds the rest.
- **Students and teachers.** Errors are explained in plain words and point at the exact line. Nothing needs administrator rights to install.
- **Anyone switching between Arduino and plain C/C++.** One tool builds sketches for boards *and* ordinary C/C++ programs that run on your computer.

## What you get

| | |
|---|---|
| **Editor** | syntax highlighting for `.ino`, C and C++; undo, find and replace, auto-format, live errors and completion |
| **Build & upload** | Verify and Upload for every board arduino-cli supports, plus compile-and-run for desktop C/C++ |
| **Errors you can act on** | four display styles; [[F8]] jumps to the next problem |
| **Serial tools** | a Serial Monitor with timestamps, hex view and logging, and a Braille-dot Serial Plotter |
| **Managers** | Boards Manager with one-key presets (ESP32, XIAO, RP2040, STM32, Teensy…) and a Library Manager |
| **Board care** | ESP32 crash backtraces decoded to file and line, memory usage per section, firmware and core update prompts |
| **Projects** | multi-board `lowlvl.toml` projects, and import of existing `platformio.ini` files |
| **Looks** | nine built-in themes, a live theme picker, and your own themes as small text files |

## How it compares

**Arduino IDE 2.x** is a great mouse-first editor built on Electron. lowlvl-cli uses **the same engine underneath** (arduino-cli), so boards, cores, libraries and sketches are fully compatible, and you can use both on the same sketchbook. The difference is the shell around it: lowlvl-cli is a ~4 MB download instead of a ~190 MB one, needs no graphical desktop, and works over SSH.

**PlatformIO** is a powerful build system with its own package ecosystem. lowlvl-cli reads `platformio.ini` and can convert it to its own small `lowlvl.toml`, or keep calling your installed `pio`. See [PlatformIO Migration](wiki:hardware/platformio).

> [!NOTE]
> lowlvl-cli isn't trying to replace your favourite editor. If you live in Vim or VS Code, you can still use lowlvl-cli just for building, flashing and the serial tools, and open files in your own editor from the Command Palette (*Open in $EDITOR*).

## Built to be safe

- Written in Rust with `unsafe` code forbidden.
- Every program it starts (compilers, arduino-cli, uploaders) is started directly, never through a shell, and is stopped when you quit, even if you close the terminal window.
- Network access is HTTPS only, and only for update checks and downloads you ask for. There's no telemetry.
- Releases are signed. The built-in updater checks the signature before it replaces anything.

More in [Security, Checksums & Minisign](wiki:reference/security).

## License

lowlvl-cli is open source under the **Apache-2.0** license. It runs arduino-cli and other tools as separate programs and never includes their code. It's provided as is, without warranty: see the disclaimer in the repository's README.
