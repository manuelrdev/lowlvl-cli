# lowlvl-cli

**A keyboard-driven terminal IDE for Arduino and C/C++ that runs well on low-end machines.**
It's a single static binary written in 100% safe Rust. It runs in Windows Terminal / PowerShell,
macOS terminals and Linux consoles. It doesn't need Electron, a JVM or a runtime.

[Website](https://manuelrdev.github.io/lowlvl-cli/) ·
[Download](https://github.com/manuelrdev/lowlvl-cli/releases/latest) ·
[Install guide](docs/INSTALL.md) ·
[Keybindings](docs/KEYBINDINGS.md) ·
[Troubleshooting](docs/TROUBLESHOOTING.md)

![lowlvl-cli Home window](docs/assets/home.svg)

| | |
|---|---|
| ![Editor with the error banner](docs/assets/editor-error.svg) | ![First-run theme picker with live preview](docs/assets/theme-picker.svg) |

## Why

The Arduino IDE 2 and PlatformIO-in-VS-Code are great, but they need a lot of
memory and a desktop. lowlvl-cli gives you the same everyday workflow (edit,
verify, upload, serial monitor, plotter, board and library managers) inside
any terminal, including over SSH on a Raspberry Pi.

Measured on an Apple Silicon laptop (release build, 110×34 terminal):

| | Target | Measured |
|---|---|---|
| Startup to first full frame | < 50 ms | ~12 ms (warm), ~160 ms first launch after install |
| Memory with a sketch and the Serial Monitor open | < 25 MB | ~9 MB RSS |
| Binary size (stripped) | small | ~8 MB, no runtime dependencies |

## Features

- **Windows and workspace.** Window 1 is a pinned Home page. Sketches, projects,
  managers and tools open as numbered windows 2–9, switched with `Ctrl+1..9`
  (`Alt+1..9` in terminals that can't send `Ctrl+digit`). `F1` opens a command
  palette with every action.
- **Editor.** Rope-backed, with C/C++/Arduino syntax highlighting, line numbers,
  an error gutter, auto-indent, undo/redo, find & replace, `Ctrl+T` Auto Format
  (clang-format), and an optional `$EDITOR` hand-off.
- **Diagnostics.** GCC, Clang, MSVC and arduino-cli output is parsed into
  structured errors even without clangd. You can show them four ways: a bottom
  banner, inline text, a toast or a problems drawer (`F8` jumps to the next
  problem). If clangd is installed it adds live diagnostics, completion, hover
  and go-to-definition, including for `.ino` sketches.
- **Arduino IDE parity.** Verify (`Ctrl+R`), Upload (`Ctrl+U`), Upload Using
  Programmer, Export Compiled Binary, Burn Bootloader, Board & Port selector,
  Get Board Info, Library Manager (`Ctrl+Shift+I`), Boards Manager with one-key
  presets (ESP32/ESP8266, Seeed XIAO, Uno R4, AVR, STM32, Teensy, RP2040),
  Archive Sketch, Show Sketch Folder, New Cloud Sketch (opens Arduino Cloud in
  your browser) and hardware debugging through `arduino-cli debug`.
- **Host C/C++ projects.** You can build and run plain C/C++ with clang, gcc
  or `zig cc` (on Windows: LLVM clang, MSYS2/MinGW gcc or zig), run a Static
  Code Check (clang-tidy / cppcheck) and Run Tests. MSVC is detected and its
  error format is parsed, but lowlvl-cli doesn't drive `cl.exe` builds yet.
- **PlatformIO-inspired projects.** A `lowlvl.toml` file holds multiple
  environments (Arduino board, host or `pio`). There's a clean-room
  `platformio.ini` importer, and existing PlatformIO projects can be built with
  your own `pio`. See [PLATFORMIO_MIGRATION.md](docs/PLATFORMIO_MIGRATION.md).
- **Serial Monitor** (`Ctrl+Shift+M` / `Alt+M`). Ring-buffered, with baud and
  line-ending switching, hex view, timestamps, command history, logging to a
  file, and smart filters: `time`, `hexlify`, `colorize`, `nocontrol`,
  `log2file` and an **ESP32/ESP8266 exception decoder** that turns crash
  backtraces into file:line using your build's ELF.
- **Serial Plotter** (`Ctrl+Shift+L` / `Alt+L`). A Braille chart with up to 16
  labelled series, auto-scaling, pause and zoom. It shares the port with the
  monitor.
- **Auto port hand-off.** Upload closes the monitor's port and waits for the
  board to come back (even under a new name after USB re-enumeration), then
  reconnects.
- **Firmware Memory Inspector.** Shows flash/RAM usage bars, sections and the
  largest symbols, using the toolchain's own binutils.
- **Themes.** `Terminal Native` inherits your terminal's colors and
  transparency, and there are 8 more built-in themes. A first-run picker
  re-themes the whole UI live as you move through the list. There's a Theme
  Creator, and a downloader for the [community registry](themes/) or any HTTPS
  URL. See [THEMES.md](docs/THEMES.md).
- **Environment Doctor** (`lowlvl-cli --doctor`). Checks compilers, clangd,
  arduino-cli, USB serial drivers, Linux group membership, ModemManager/brltty
  conflicts and your config, and prints the exact fix for each problem without
  needing root.
- **Verified self-update** (`lowlvl-cli --update`). Downloads over HTTPS only,
  checks a post-quantum minisign signature over `checksums.txt`, then the archive's SHA-256,
  and swaps the binary atomically with rollback.

## Install

| Platform | Command |
|---|---|
| macOS / Linux | `curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh \| sh` |
| Windows (PowerShell) | `irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 \| iex` |
| Homebrew | `brew tap manuelrdev/lowlvl-cli https://github.com/manuelrdev/lowlvl-cli && brew install lowlvl-cli` |
| Arch / CachyOS | PKGBUILDs for `lowlvl-cli` (source) and `lowlvl-cli-bin` in [`packaging/`](packaging/), see [INSTALL.md](docs/INSTALL.md#arch-linux--cachyos) |
| Fedora (COPR) | build `packaging/fedora/lowlvl-cli.spec`, see [INSTALL.md](docs/INSTALL.md#fedora) |
| From source (Rust ≥ 1.89) | `cargo install --locked --git https://github.com/manuelrdev/lowlvl-cli lowlvl-cli` |

Or download an archive from [GitHub Releases](https://github.com/manuelrdev/lowlvl-cli/releases/latest)
and verify it yourself ([how](docs/INSTALL.md#verifying-a-download)). The installers
never use `sudo`; they install to `~/.local/bin` or `%LOCALAPPDATA%\Programs\lowlvl-cli`.

Then:

```sh
lowlvl-cli --doctor        # what is installed, what is missing, how to fix it
lowlvl-cli                 # Home window
lowlvl-cli path/to/Blink   # open a sketch or project directly
```

lowlvl-cli drives tools you install separately:
[arduino-cli](https://arduino.github.io/arduino-cli/latest/installation/) for
boards, and optionally clangd / clang-format (LLVM), a host compiler, cppcheck
or PlatformIO Core. The Doctor tells you which are missing and how to get them on
your OS. Driver and permission setup for every OS is in
[DRIVERS.md](docs/DRIVERS.md).

## Documentation

| | |
|---|---|
| [INSTALL.md](docs/INSTALL.md) | All install methods, verification, updating, uninstalling |
| [DRIVERS.md](docs/DRIVERS.md) | Windows / macOS / Linux drivers, serial permissions, SDK setup |
| [KEYBINDINGS.md](docs/KEYBINDINGS.md) | Every shortcut, terminal caveats, remapping |
| [THEMES.md](docs/THEMES.md) | Theme schema and authoring guide |
| [PLATFORMIO_MIGRATION.md](docs/PLATFORMIO_MIGRATION.md) | `lowlvl.toml` and importing `platformio.ini` |
| [REFERENCE.md](docs/REFERENCE.md) | CLI, `config.toml`, `lowlvl.toml`, files, crates, external APIs |
| [TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | Fixes for common problems, and the FAQ |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | Design and security model |
| [RELEASING.md](docs/RELEASING.md) | Maintainers: signing keys, releases, publishing |
| [CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md) · [CHANGELOG.md](CHANGELOG.md) | |

## Security

- `#![forbid(unsafe_code)]` in every crate, enforced in CI.
- External tools are always started with argument arrays, never through a
  shell (`sh -c` / `cmd /C`), and tool detection never picks `.bat`/`.cmd`
  wrappers (they would run through `cmd.exe`).
- Network access uses HTTPS only, via rustls (never OpenSSL). It only happens
  when you ask for it (theme download, update check), unless you turn on
  `updates.check_on_start`.
- Themes are data-only TOML: at most 64 KiB, with sanitized file names and every
  value validated.
- No feature needs Administrator or `sudo`.

Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## License, disclaimer and acceptable use

lowlvl-cli is licensed under the [Apache License 2.0](LICENSE). See also
[NOTICE](NOTICE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

> **Disclaimer.** This software is provided **"AS IS", without warranty of any
> kind**. The authors are not liable for bricked microcontrollers, damaged
> hardware, electrical hazards, data loss or any other damage arising from its
> use. lowlvl-cli is intended strictly for **lawful educational, hobbyist,
> research and engineering use**; the authors do not endorse or support illegal
> activity.

**Clean-room licensing.** lowlvl-cli never copies, embeds or links GPL/AGPL code.
arduino-cli (GPL-3.0), GCC, cppcheck and other tools run only as separate
programs that you install yourself. lowlvl-cli talks to them through
command-line arguments, JSON and LSP. arduino-language-server (AGPL-3.0) isn't
used at all.

Arduino is a trademark of Arduino S.r.l., and PlatformIO is a trademark of
PlatformIO Labs. lowlvl-cli is independent and not affiliated with either.
