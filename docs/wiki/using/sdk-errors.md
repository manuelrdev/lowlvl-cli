---
title: C/C++ SDK & Error Warnings
nav: C/C++ SDK & Error Warnings
description: Build plain C and C++ programs, get live errors while you type, and choose how errors are shown.
---
![The editor highlights the failing line. Press Enter to jump to the error or Esc to dismiss the banner.](screenshots/editor-error.svg)

## Two kinds of code, one editor

lowlvl-cli builds two kinds of things:

| | Arduino sketches | C/C++ programs ("host") |
|---|---|---|
| Runs on | a board | your computer |
| Built by | arduino-cli, with the board core's compiler | clang, gcc or zig on your computer |
| [[Ctrl+R]] Verify | compiles for the board | compiles |
| [[Ctrl+U]] Upload / Run | flashes the board | builds and **runs** the program; output appears in its own window |

A folder with `Name/Name.ino` opens as a sketch. A folder or file with `.c`/`.cpp` files and no sketch opens as a host program. Projects with a [`lowlvl.toml`](wiki:hardware/platformio#lowlvl-toml) can mix both, for example firmware for a board plus unit tests that run on your computer.

## Writing C/C++ programs

Home → **New C/C++ Project** makes a folder with `src/main.cpp`. **New Single C/C++ File** makes just one file. Press [[Ctrl+U]] to build and run.

lowlvl-cli picks a compiler for you: clang if it's installed, then gcc, then zig. To choose one, or a language standard, add a `lowlvl.toml`:

```toml title="lowlvl.toml"
[project]
name = "signal-tools"

[env.native]
kind = "host"
compiler = "clang"         # auto | clang | gcc | zig
std = "c++20"              # c11, c17, c++17, c++20, …
build_flags = ["-O2", "-Wextra"]
sources = ["src/**/*.cpp"]
```

### Tests

Put tests in `test/test_*.cpp`, each with its own `main()` that returns non-zero on failure. Command Palette → **Run Tests** builds and runs every one and shows which passed.

### The compiler on each system

::: tabs
@@ macOS
Apple's clang from the Command Line Tools. For the newest C++ features, install Homebrew's `llvm`; lowlvl-cli finds it on its own.
@@ Windows
The installer's WinLibs bundle provides gcc **and** clang in `tools\mingw64`. LLVM from winget, MSYS2 and zig are found too. Visual Studio's compiler (MSVC) alone isn't enough yet.
@@ Linux
Your distribution's clang or gcc.
:::

## Live errors while you type

With **clangd** installed (the installer does this), lowlvl-cli checks your code as you type: mistakes are underlined within a second, [[Ctrl+Space]] completes names, [[F2]] shows what a name is, and [[F12]] jumps to where it's defined.

> [!NOTE] Sketches need one Verify first
> For `.ino` sketches, live checking only knows your board's headers (`Arduino.h`, `WiFi.h`, …) after **one successful Verify** of that sketch. Before that you may see false "file not found" errors. Press [[Ctrl+R]] once and they go away.

Without clangd you still get every error after each Verify; you just don't get them while typing.

## Errors and warnings after a build

Every build's output is read and turned into a list of **problems** with a file, line, column and message. In the editor, the line number gets a `✖` (error) or `⚠` (warning) mark and the exact spot is underlined.

- [[F8]] jumps to the next problem, [[Shift+F8]] to the previous one.
- [[Ctrl+J]] (or [[Alt+D]]) opens the **Problems drawer**: the full list, filterable by typing.
- The status bar always shows the count: `✖2 ⚠1`.
- Errors from linking, from the board's core and from arduino-cli are recognized too, not just compiler messages.

### Four ways to show them

Turn them on and off in **Preferences** ([[Ctrl+,]]), under the four *Errors:* lines. You can use more than one at a time.

| Style | Looks like | Good for |
|---|---|---|
| **Bottom alert banner** | a red bar above the status bar: `✖ ERROR Blink.ino:17:13 expected ';' before '}'` | the default; hard to miss, out of the way |
| **Inline + gutter** | the message in dim text at the end of the faulty line | seeing several errors in context |
| **Floating toast** | a small card in the top-right corner that fades after a few seconds | a clean screen |
| **Split diagnostics drawer** | the problems list docked under the editor | long error lists and big projects |

The default is **banner + inline**. You can try all four in the [browser studio](site:#playground): pick a style, then press **Inject Bug**.

In `config/config.toml` it's:

```toml title="config/config.toml"
[diagnostics]
styles = ["banner", "inline"]   # any of: "banner", "inline", "toast", "drawer"
toast_timeout_ms = 4000
lsp = "auto"                    # live errors: "auto" (if clangd is found), "on" or "off"
```

## Formatting and checking

| Tool | Key | What it does |
|---|---|---|
| Auto Format | [[Ctrl+T]] | tidies indentation and spacing with clang-format. Put a `.clang-format` file in the project to choose a style. Turn on *Auto Format on save* in Preferences to do it automatically |
| Static Code Check | palette (*Static Code Check*) | runs clang-tidy (and cppcheck, if installed) over the project. Findings appear as problems, like compiler warnings |

## Board-specific helpers

- **Firmware Memory Inspector** (palette): after a Verify, shows how much flash and RAM your sketch uses, per section and per function or variable, biggest first. Type to filter.
- **ESP32 crash decoding**: when an ESP32 or ESP8266 crashes, the Serial Monitor turns the backtrace into function names and line numbers. See [Serial Monitor & Braille Plotter](wiki:using/serial#esp32-crash-backtraces).
- **Export Compiled Binary** ([[Ctrl+Alt+S]]) saves the `.hex`/`.bin` files to a `build/` folder inside the sketch.
