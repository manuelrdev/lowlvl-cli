# Reference

- [Command line](#command-line)
- [Environment variables](#environment-variables)
- [Files and folders](#files-and-folders)
- [config.toml](#configtoml)
- [lowlvl.toml](#lowlvltoml)
- [Serial filters](#serial-filters)
- [External tools and how they are called](#external-tools-and-how-they-are-called)
- [Network endpoints](#network-endpoints)
- [Rust crates](#rust-crates)
- [Workspace layout](#workspace-layout)

## Command line

```text
lowlvl-cli [OPTIONS] [PATH]

  [PATH]              Sketch folder, project folder or source file to open (as Window 2)

  --theme <NAME>      Launch with a specific theme (name or slug, e.g. `gruvbox-dark`)
  --doctor            Check toolchains, drivers, permissions and config, then exit
  --json              With --doctor: print the report as JSON
  --update            Update lowlvl-cli to the latest verified release
  --bug-report        Write a local diagnostic summary without identifiers
  --bench             Measure seven launches and save under LOWLVL_HOME/benchmark/
  --out <DIR>         Override the local benchmark directory with --bench
  --offline           Start without any update checks (lowlvl-cli or boards)
  -V, --version       Show version, target, license summary and detected toolchains
  --list-themes       List available themes and exit
  --import-pio <DIR>  Convert DIR/platformio.ini into DIR/lowlvl.toml
  --force             With --import-pio: overwrite an existing lowlvl.toml
  -h, --help          Print help
```

The TUI needs an interactive terminal. The other modes work in scripts and CI.
`--doctor` exits with status 1 when any check fails (warnings alone exit 0).

## Environment variables

| Variable | Effect |
|---|---|
| `LOWLVL_HOME` | absolute path of a portable root (`bin/ config/ themes/ arduino-data/ sketches/ logs/`). Usually not needed: a binary in `<root>/bin/` next to `<root>/config/` finds its root by itself |
| `LOWLVL_CONFIG_DIR` | absolute path used instead of the config folder (and as the cache folder). Good for tests; wins over a portable root found next to the binary |
| `LOWLVL_COLORS` | force the color depth: `16`, `256` or `truecolor` |
| `XDG_CONFIG_HOME` | Linux/macOS: config base folder (default `~/.config`) |
| `VISUAL`, `EDITOR` | external editor when `editor.external_editor` is empty |
| `COLORTERM`, `TERM`, `WT_SESSION` | read for color-depth detection |

## Files and folders

| | Linux | macOS | Windows |
|---|---|---|---|
| Settings | `~/.config/lowlvl-cli/config.toml` | `~/.config/lowlvl-cli/config.toml` | `%APPDATA%\lowlvl-cli\config.toml` |
| User themes | `~/.config/lowlvl-cli/themes/*.toml` | same | `%APPDATA%\lowlvl-cli\themes\*.toml` |
| Log, crash report | `~/.cache/lowlvl-cli/` | `~/Library/Caches/lowlvl-cli/` | `%LOCALAPPDATA%\lowlvl-cli\` |
| Update-check state | `update-check.json`, `board-updates.json` in the cache folder | same | same |

A **portable install** (what the installers create) keeps all of these under
its root instead: `config/config.toml`, `config/cache/`, `themes/`, `logs/`.
arduino-cli then also gets `ARDUINO_DIRECTORIES_DATA=<root>/arduino-data`,
`ARDUINO_DIRECTORIES_DOWNLOADS=<root>/arduino-data/staging` and
`ARDUINO_DIRECTORIES_USER=<root>/sketches` (unless you set them yourself), new
sketches go to `<root>/sketches`, and tools in `<root>/bin` win over `PATH`.

In each project:

| Path | Contents |
|---|---|
| `lowlvl.toml` | project manifest (optional for sketches) |
| `.lowlvl/build/<env>/` | build output (ELF/HEX/BIN, compile database) |
| `.lowlvl/clangd/` | `.ino` shadow files and `compile_commands.json` for clangd |
| `.lowlvl/logs/serial-<port>-<unix-time>.log` | Serial Monitor logs (`log2file` filter or `Ctrl+D`) |

If the terminal is left in a strange state after a crash (it shouldn't be: a
panic hook restores it), run `reset` (POSIX) or close the tab. The crash report
is in the cache folder.

## config.toml

Created on first run. Every key is optional: a missing key uses the default
below. If the file has an unknown key or an invalid value, lowlvl-cli shows a
warning and runs with all defaults. The broken file is left untouched so you
can fix it.
Most settings can also be changed in **Preferences** (`Ctrl+,` / `F10`).

```toml
schema_version = 1
first_run_completed = false   # false shows the Welcome & Theme Picker
theme = "Terminal Native"     # theme name
recent_projects = []          # managed by the app

[editor]
tab_width = 2
insert_spaces = true
external_editor = ""          # empty: $VISUAL, then $EDITOR
format_on_save = false        # run clang-format on save

[diagnostics]
styles = ["banner", "inline"] # any of: "banner", "inline", "toast", "drawer"
toast_timeout_ms = 4000
lsp = "auto"                  # "auto" (use clangd if found) | "on" | "off"

[serial]
default_baud = 115200
line_ending = "nl"            # "none" | "nl" | "cr" | "nlcr"
ring_lines = 10000            # lines kept per monitor window
filters = ["time", "colorize"]

[updates]
auto_check_updates = false   # legacy field, startup is local
check_cooldown_hours = 6      # at most one GitHub request per 6 h (ETag-cached)
skipped_cli_version = ""      # set by [S] Skip Version on the Home banner
auto_check_board_updates = false         # saved opt-in for connected boards
board_update_check_cooldown_hours = 12   # per board
skipped_board_updates = []    # "core:esp32:esp32@3.1.0", "fw:<fqbn>@<version>"

[tools]                       # absolute paths; empty = auto-detect
arduino_cli = ""
clangd = ""
clang_format = ""
pio = ""

[keys]                        # action id -> chords; see KEYBINDINGS.md
# "build.verify" = ["f7"]
```

Baud rate and filters for a project come from its environment
(`monitor_baud`, `monitor_filters`) when it sets them. Otherwise they come from
`[serial]`. ESP32/ESP8266 boards turn on `esp_exception_decoder` automatically.

## lowlvl.toml

See [PLATFORMIO_MIGRATION.md](PLATFORMIO_MIGRATION.md#lowlvltoml) for every
key, with examples.

## Serial filters

| Filter | Effect |
|---|---|
| `time` | prefix each line with seconds since connecting: `[   12.345] ` (toggle `Ctrl+E`) |
| `hexlify` | hex dump view, 16 bytes per row with an ASCII column (toggle `Ctrl+X`) |
| `colorize` | color lines by level: ESP-IDF `E (…)`, `[E]` style prefixes and words like `error`, `warning`, `panic` |
| `nocontrol` | drop control characters instead of showing them as `^X` |
| `log2file` | write received lines to `.lowlvl/logs/` from the moment of connecting (toggle `Ctrl+D`) |
| `esp_exception_decoder` | detect ESP32 (Xtensa and RISC-V) and ESP8266 crash dumps and print `function at file:line` for each address, using `addr2line` on the latest build's ELF |

Terminal escape sequences sent by the board (cursor movement, OSC titles,
...) are always removed, so a board can't take over your terminal.

## External tools and how they are called

lowlvl-cli starts other programs only with `Command::new(program)` and an
argument array: never through `sh -c` or `cmd /C`, and never with a string
assembled from user input. Every process is killed when its window closes or
lowlvl-cli exits.

| Tool | Invocations |
|---|---|
| arduino-cli | `version`, `core update-index/search/list/install`, `lib search/list/install`, `board list/listall/details`, `compile`, `upload`, `burn-bootloader`, `debug`; always with `--format json` where available, and `--additional-urls` for third-party cores |
| clangd | `--log=error --header-insertion=never --background-index=false --pch-storage=memory`, plus `--compile-commands-dir` and, for Arduino cores, `--query-driver` limited to the arduino-cli `packages/` folder |
| clang-format | `--assume-filename=<file>` with the buffer on stdin |
| clang / gcc / zig cc | compile and link the project's sources with `-std=…`, `-Wall`, `-fdiagnostics-color=never`, include folders and your `build_flags` |
| clang-tidy, cppcheck | Static Code Check over the project's sources, with output parsed into diagnostics |
| pio | `run -e <env>`, `run -e <env> -t upload`, `test -e <env>` |
| size, nm, addr2line (from the board's toolchain, else `llvm-*`) | `size -A`, `nm -S --size-sort -C`, `addr2line -pfiaC -e <elf>` |
| gdb, arduino-cli debug | debugger hand-off in the terminal |
| OS openers | `/usr/bin/open` (macOS), `xdg-open` (Linux), `explorer.exe` (Windows) for Show Sketch Folder and New Cloud Sketch |

### Language Server Protocol (clangd)

JSON-RPC 2.0 over stdio with `Content-Length` framing; messages over 16 MiB
are rejected. Methods used: `initialize`, `initialized`,
`textDocument/didOpen`, `didChange` (full sync, debounced), `didSave`,
`didClose`, `textDocument/publishDiagnostics`, `textDocument/completion`,
`textDocument/hover`, `textDocument/definition`, `shutdown`, `exit`.

For `.ino` sketches, lowlvl-cli writes a clean-room *shadow* C++ file
(`#include <Arduino.h>`, plus generated prototypes, with a line map back to the
sketch) under `.lowlvl/clangd/`. It uses the compile database from arduino-cli's
build to get the real core include paths. arduino-language-server isn't used.

## Network endpoints

Choose Check / Install Update to contact GitHub. Enabling Board update under
Environment & Packages saves your preference and checks boards at startup and
on connection. Check for update runs a board check immediately. Use `--offline` and avoid network-dependent package,
cloud and external tool commands for disconnected work.

| When | URL | Notes |
|---|---|---|
| Check for Updates / `--update` | `https://api.github.com/repos/manuelrdev/lowlvl-cli/releases/latest` | JSON: `tag_name`, `body`, `assets[].name/browser_download_url/size` |
| Update download | `https://github.com/manuelrdev/lowlvl-cli/releases/download/v<ver>/…` | redirects are allowed only to `objects.githubusercontent.com` and `release-assets.githubusercontent.com`; 64 MiB cap |
| Board connected | arduino-cli's package indexes (`downloads.arduino.cc`, plus the board's third-party index, e.g. Espressif's) | run by arduino-cli, not by lowlvl-cli |
| Board connected, module firmware | arduino-fwuploader's firmware index | run by arduino-fwuploader |
| Download Theme (by name) | `https://raw.githubusercontent.com/manuelrdev/lowlvl-cli/main/themes/<slug>.toml` | 64 KiB cap |
| Download Theme (by URL) | any `https://` URL you type | 64 KiB cap, validated before saving |
| New Cloud Sketch | `https://app.arduino.cc/sketches` | opened in your browser, not fetched by lowlvl-cli |

arduino-cli itself downloads package indexes and cores. The Boards Manager
presets add these third-party index URLs (official Arduino cores need none):

| Preset | Board-manager index |
|---|---|
| Espressif ESP32 (incl. Seeed XIAO ESP32-C3/S3) | `https://espressif.github.io/arduino-esp32/package_esp32_index.json` |
| Espressif ESP8266 | `https://arduino.esp8266.com/stable/package_esp8266com_index.json` |
| Seeed Studio XIAO SAMD21 | `https://files.seeedstudio.com/arduino/package_seeeduino_boards_index.json` |
| Raspberry Pi Pico / RP2040 (Philhower) | `https://github.com/earlephilhower/arduino-pico/releases/download/global/package_rp2040_index.json` |
| STM32 (STM32duino) | `https://github.com/stm32duino/BoardManagerFiles/raw/main/package_stmicroelectronics_index.json` |
| Teensy (PJRC) | `https://www.pjrc.com/teensy/package_teensy_index.json` |

All HTTP traffic uses rustls with the operating system's certificate store,
HTTPS only, with a 10 s connect timeout and overall timeouts of 30 s (API,
themes, checksums) and 10 minutes (release archives).

## Rust crates

Direct dependencies (the full transitive list with licenses is in
[THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md)):

| Crate | Used by | Why |
|---|---|---|
| `ratatui` (crossterm backend) | tui | rendering, widgets, Braille canvas; native Windows console and POSIX terminals |
| `tokio` (`rt`, `macros`, `process`, `io-util`, `sync`, `time`, `fs`) | engine, tui | single-threaded runtime for subprocesses, LSP, downloads and timers |
| `serialport` (no default features) | engine | port enumeration and I/O; no libudev, so musl builds stay static |
| `reqwest` (`rustls`, `http2`) | engine | HTTPS for updates and themes; never OpenSSL |
| `sha2` | engine | SHA-256 of release archives |
| `minisign-verify` | engine | minisign signature check of `checksums.txt`: post-quantum SLH-DSA (minisign 2) and Ed25519, zero dependencies |
| `zip` (deflate), `flate2` (pure Rust), `tar` | engine | Archive Sketch, release extraction |
| `ropey` | tui | rope text buffer for the editor |
| `unicode-width` | tui | correct column widths for wide and combining characters |
| `serde`, `serde_json`, `toml` | all | config, manifests, themes, arduino-cli JSON, LSP |
| `directories` | core | per-OS config and cache folders |
| `clap` (derive, minimal features) | binary | command-line parsing |
| `thiserror` | core, engine | error types |
| `proptest`, `tempfile` | tests only | property tests for parsers, temporary folders |

Policy (enforced by `cargo deny` in CI): permissive licenses only, no OpenSSL,
no wildcard versions, crates.io only. The policy lives in
[`deny.toml`](../deny.toml).

## Workspace layout

```text
src/main.rs             CLI entry point (clap), --doctor/--update/--version/--import-pio
crates/lowlvl-core      pure logic, no I/O: diagnostics parsers, lexer, manifests,
                        platformio.ini importer, themes, keymap, serial filters, memory parsers
crates/lowlvl-engine    processes and I/O: arduino-cli, toolchains, clangd LSP, serial
                        sessions, doctor, memory inspector, updater, networking
crates/lowlvl-tui       ratatui application: windows, editor, views, overlays, jobs
themes/                 community theme registry (downloadable by name)
website/                GitHub Pages site (static HTML/CSS/JS)
scripts/                installers, udev rules, packaging and CI helpers
packaging/              Homebrew, AUR and RPM templates and rendered files
Formula/                Homebrew formula (this repository is also a tap)
```

See [ARCHITECTURE.md](ARCHITECTURE.md) for the design.

## Board update logs

Open Log opens the failure report under `<LOWLVL_HOME>/logs/board-updates/`. Each brand has a folder. Board filenames use lowercase letters, digits and hyphens with a UTC timestamp. For example, `arduino/arduino-uno-r4-wifi-20261219-143012-error.log`.

The popup condenses repeated messages. The file preserves stdout and stderr separately, plus system information, tool arguments, exit status, board identifiers, a suggested remedy and a bug report summary. Review sensitive paths and serial numbers before sharing any excerpt.
