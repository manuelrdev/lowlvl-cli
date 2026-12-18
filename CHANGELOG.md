# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/). The release workflow publishes the
section matching the tag as the GitHub release notes.

## [Unreleased]

## [0.1.1]

### Fixed

- `lowlvl-cli --update` and **Check for Updates** failed with "HTTP 415
  Unsupported Media Type": the update check asked the GitHub API for raw
  bytes instead of JSON. **If you are on 0.1.0, update once by re-running the
  installer** (`curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh`,
  `irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex`, or your
  package manager); from 0.1.1 on, the built-in updater works.

## [0.1.0]

First public release.

### Added

- Terminal IDE with a pinned Home window and numbered windows 2–9
  (`Ctrl+1..9`, `Alt+1..9` fallbacks), command palette, and a remappable keymap.
- Rope-backed editor with C/C++/Arduino highlighting, find & replace, undo/redo,
  Auto Format (clang-format) and `$EDITOR` hand-off.
- Diagnostics parsed from GCC, Clang, MSVC, clang-tidy and arduino-cli output,
  shown as a banner, inline text, a toast or a problems drawer. Optional clangd
  for live diagnostics, completion, hover and go-to-definition, `.ino` sketches
  included.
- arduino-cli integration: verify, upload, upload using programmer, export
  binary, burn bootloader, board/port selection, board info, Boards Manager with
  presets, Library Manager, debugging hand-off.
- Host C/C++ projects (clang, gcc, zig), Static Code Check, Run Tests.
- `lowlvl.toml` multi-environment projects and a clean-room `platformio.ini`
  importer (`--import-pio`); PlatformIO projects can also be built with `pio`.
- Serial Monitor with smart filters (time, hexlify, colorize, nocontrol,
  log2file, ESP32/ESP8266 exception decoder), command history and logging.
- Braille Serial Plotter with up to 16 labelled series.
- Automatic serial port hand-off around uploads, including USB re-enumeration.
- Firmware Memory Inspector (sections, largest symbols, flash/RAM bars).
- Theme engine: Terminal Native plus 8 built-in themes, first-run live picker,
  Theme Creator, downloader for the community registry and HTTPS URLs.
- Environment Doctor (`--doctor`, `--doctor --json`).
- Self-updater verifying a minisign signature and SHA-256 (`--update`).
- Installers (`install.sh`, `install.ps1`), Homebrew formula, AUR and RPM
  packaging, udev rules, GitHub Pages website.

[Unreleased]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/manuelrdev/lowlvl-cli/releases/tag/v0.1.0
