# lowlvl-cli — Phase 1 Architecture Plan

> Status: **DRAFT — awaiting approval before Phase 2.**
> Placeholders `manuelrdev` / `Emanuel Ramos` are kept until you supply real values.

Contents

1. Goals, budgets and non-goals
2. Cargo workspace & crate justification
3. Module layout
4. Runtime model: threads, tasks and channels
5. Window / workspace state machine
6. Input & keybinding strategy (terminal reality check)
7. C/C++ diagnostic pipeline
8. Toolchain & SDK detection
9. PlatformIO feature map
10. Configuration, `lowlvl.toml` and theme schema
11. Licensing plan (Apache-2.0, clean-room)
12. Security checklist
13. Testing & quality gates
14. Phase 2–5 deliverables
15. Decisions needed from you

---

## 1. Goals, budgets and non-goals

| Budget | Target | How it is enforced |
|---|---|---|
| Idle RSS (TUI on Home, no child processes) | < 25 MB | `current_thread` tokio runtime, no syntect/regex DB, bounded ring buffers, measured in CI on Linux via `/proc/self/status` smoke test |
| Cold start to first frame | < 50 ms | no network or subprocess on the startup path; toolchain detection runs in the background and fills the Home status card when ready |
| Binary size (stripped, release) | ~6–9 MB | `lto`, `codegen-units = 1`, `strip`, rustls instead of OpenSSL, minimal tokio features |
| Serial throughput | ≥ 2 Mbaud sustained without UI stall | dedicated blocking reader thread → bounded channel → ring buffer; render is decoupled and frame-capped |

Child processes (`clangd`, `arduino-cli`, compilers) are **excluded** from the 25 MB budget — `clangd` alone often uses 100 MB+ on large projects, so LSP stays optional and off by default on machines with < 4 GB RAM (detected at runtime).

Non-goals for v1: GUI, mouse-first UX, plugin system, Arduino Cloud sync (only a hook — see §15), a full GDB front-end (v1 ships a thin GDB/MI pane; see §14).

---

## 2. Cargo workspace & crate justification

### Workspace layout

```
lowlvl-cli/
├── Cargo.toml                 # [workspace] + shared [workspace.dependencies] + release profile
├── crates/
│   ├── lowlvl-core/           # pure logic, no I/O runtime: parsers, models, theme, keymap, manifest
│   ├── lowlvl-engine/         # side effects: subprocesses, serial, LSP, network, updater
│   └── lowlvl-tui/            # ratatui widgets, windows, editor view, event loop
└── src/main.rs                # binary `lowlvl-cli`: clap entry points, panic hook, wiring
```

Why split at all: `lowlvl-core` has **no tokio/crossterm/reqwest dependency**, so its parser/theme/manifest tests compile and run in seconds and are trivially fuzzable. `lowlvl-engine` is testable with mock executables. `lowlvl-tui` can be snapshot-tested with `ratatui::backend::TestBackend`. Every crate carries `#![forbid(unsafe_code)]`.

The root package is the published `lowlvl-cli` crate, so `cargo install lowlvl-cli` works once the three library crates are published alongside it.

### Dependencies (direct only)

| Crate | Used in | Why | Features / notes |
|---|---|---|---|
| `ratatui` | tui | rendering, layout, Braille canvas for plotter | default features off except `crossterm` |
| `crossterm` | tui, bin | Windows Console + POSIX TTY, raw mode, Kitty keyboard flags | `event-stream` |
| `tokio` | engine, tui | async subprocess I/O, timers, channels | `rt`, `macros`, `process`, `io-util`, `sync`, `time`, `fs` — **no** `rt-multi-thread`, `net`, `full` |
| `futures-util` | tui | `StreamExt` over crossterm `EventStream` | `default-features = false` |
| `serialport` | engine | COM/TTY enumeration + I/O | `default-features = false` (drops `libudev` so Linux builds need no system lib; USB VID/PID read from sysfs fallback) |
| `ropey` | tui (editor) | rope with O(log n) edits, char/line indexing | — |
| `serde` + `serde_json` | all | arduino-cli JSON, LSP JSON-RPC, GitHub API | `derive` |
| `toml` | core | config, themes, `lowlvl.toml` | — |
| `clap` | bin | CLI entry points | `derive`, `std`, `help`, `usage`, `error-context` only |
| `directories` | core | config/theme/cache paths per OS | — |
| `reqwest` | engine | updater, theme downloads, release API | `default-features = false`, `rustls-tls`, `json`, `stream` |
| `sha2` | engine | SHA-256 verification | — |
| `thiserror` | core, engine | typed errors | — |
| `unicode-width` | tui | correct cell widths for CJK/emoji in editor & serial | — |
| `zip` | engine | Archive Sketch, release archive extraction | `default-features = false`, `deflate` (pure-Rust miniz_oxide) |
| `flate2` + `tar` | engine | `.tar.gz` release archives on Unix | `rust_backend` |
| `tracing` + `tracing-subscriber` | all | log file under cache dir (never stdout while TUI is up) | `fmt`, `env-filter` |

Dev-only: `insta` (snapshot tests of rendered frames & parser output), `proptest` (fuzz parsers on garbage input), `tempfile`, `assert_cmd`.

**Deliberately excluded:** `syntect`, `tree-sitter` (size/RAM), `regex` (hand-written scanners for diagnostics and lexing are faster, smaller, and panic-free), `openssl`, `tonic`/gRPC (arduino-cli daemon mode would pull in protobuf/h2 — one-shot `--format json` calls are enough), `notify` (polling mtime on focus/save is enough and avoids inotify/FSEvents edge cases).

Honesty note on `forbid(unsafe_code)`: it applies to **our** crates. Dependencies (`crossterm`, `serialport`, `ring` under rustls, `tokio`) contain audited `unsafe` internally — that is unavoidable for any OS I/O and is covered by `cargo audit` + `cargo deny` (licenses/bans/sources) in CI.

### Release profile

```toml
[profile.release]
opt-level = 3
lto = "thin"          # switch to "fat" if the size win is >5% in CI measurement
codegen-units = 1
strip = "symbols"
panic = "unwind"      # unwind so the panic hook + Drop guard restore the terminal
```

---

## 3. Module layout

```
crates/lowlvl-core/src/
├── lib.rs
├── diag/            # Diagnostic model + parsers
│   ├── mod.rs       #   Diagnostic, Severity, Span, Source, DiagnosticSet
│   ├── gcc.rs       #   GCC/Clang/avr-gcc text parser (incl. Windows drive paths, notes, include chains)
│   ├── msvc.rs      #   cl.exe `file(line,col): error C2143:` format
│   ├── linker.rs    #   `undefined reference`, `ld returned 1`, region overflow (`section .text will not fit`)
│   ├── arduino.rs   #   arduino-cli JSON `compiler_err` + `builder_result` mapping
│   └── tidy.rs      #   clang-tidy / cppcheck `--template` output
├── lex/             # C/C++/Arduino tokenizer -> TokenKind spans (line-incremental state: in-comment, in-raw-string)
├── manifest/
│   ├── lowlvl.rs    #   lowlvl.toml schema + validation
│   └── pio.rs       #   platformio.ini INI parser + ${env.x}/extends resolution + translator
├── theme/           # schema, color parsing, built-ins, validation, downsampling to 256/16 colors
├── keymap/          # Action enum, KeyChord, default map, remap from config, conflict detection
├── config.rs        # config.toml model + migration (schema_version)
├── paths.rs         # directories-based paths, sanitize_filename()
├── serial/
│   ├── ring.rs      #   fixed-capacity byte + line ring buffers
│   ├── filters.rs   #   time, hexlify, colorize, nocontrol, log2file (pure transforms)
│   ├── esp_trace.rs #   Guru Meditation / Backtrace / exception detector -> address list
│   └── plot.rs      #   Arduino plotter line protocol parser (`a:1,b:2` / space / tab / comma)
└── memory.rs        # parse `size -A`, `nm --size-sort -C`, linker region overflow

crates/lowlvl-engine/src/
├── proc.rs          # Command builder: arg arrays only, kill_on_drop, timeouts, stderr/stdout line streams
├── arduino_cli.rs   # typed wrappers: board list/listall/details, core/lib search/install, compile, upload, debug
├── toolchain/
│   ├── detect.rs    #   PATH scan + known locations (arduino15 packages, Homebrew, MSYS2, vswhere, zig)
│   ├── host.rs      #   host compile/run with pty-less piped stdin/stdout
│   └── compdb.rs    #   compile_commands.json generator for host projects
├── lsp/             # minimal JSON-RPC over stdio for clangd (init, didOpen/Change/Save, publishDiagnostics, completion, hover, definition)
├── ino_shadow.rs    # clean-room .ino -> .cpp shadow + line map so clangd can analyze sketches (see §7)
├── serial.rs        # port enumeration, open/close, hot-plug polling, handoff lock
├── doctor.rs        # environment checks -> structured report (shared by `--doctor` and TUI)
├── addr2line.rs     # batch-resolve ESP addresses with the toolchain's addr2line
├── memory.rs        # run size/nm on .elf, feed core::memory parsers
├── updater.rs       # GitHub releases, checksums.txt, verify, atomic swap + rollback
└── themes_remote.rs # fetch .toml themes (HTTPS, 64 KB cap, validate before write)

crates/lowlvl-tui/src/
├── app.rs           # App state root, dispatch(Action), event loop
├── term.rs          # TerminalGuard (RAII) + panic hook installer
├── workspace.rs     # window list, active index, re-indexing (see §5)
├── windows/         # home.rs, editor.rs, serial_monitor.rs, plotter.rs, output.rs, memory.rs, debugger.rs, managers.rs
├── overlays/        # palette.rs, picker.rs (theme/board/port), prefs.rs, find.rs, toast.rs, confirm.rs
├── diag_view/       # banner.rs, gutter.rs, toast.rs, drawer.rs — presenters of DiagnosticStore
├── editor/          # buffer (ropey), cursor/selection, undo tree (grouped edits), highlight cache, auto-indent
└── widgets/         # tab bar, status line, usage bars, braille plot
```

---

## 4. Runtime model: threads, tasks and channels

```
                       ┌──────────────────────────── main thread ────────────────────────────┐
 crossterm EventStream ─┤                                                                     │
                       │  tokio current_thread runtime                                        │
 AppEvent mpsc (bounded 1024) ─► select! { term_event, app_event, frame_tick(16 ms when dirty) }
                       │        │                                                             │
                       │        ▼                                                             │
                       │   App::dispatch(Action) ──► state mutation ──► mark dirty ──► draw()  │
                       └───────────┬─────────────────────────────────────────────────────────┘
                                   │ spawns
       ┌───────────────────────────┼────────────────────────────────────────────┐
       ▼                           ▼                                            ▼
 tokio tasks (same thread):   std::thread per open serial port:          tokio::process children:
  • toolchain detection        • blocking read(timeout 20 ms)             • arduino-cli / compilers / clangd
  • arduino-cli JSON calls     • pushes SerialChunk into bounded           • stdout/stderr streamed line-by-line
  • LSP reader/writer            channel (drop-oldest + counter on         • kill_on_drop(true)
  • updater / theme fetch        overflow; never blocks the port)
  • port hot-plug poll (1 s)   • write side via crossbeam-free std mpsc
```

Rules:

- **Single owner of state.** Only the main loop mutates `App`. Background work communicates exclusively through `AppEvent` messages (`BuildLine`, `BuildFinished`, `Diagnostics{source, set}`, `SerialData{port_id, bytes}`, `PortsChanged`, `ToolchainsDetected`, `LspReady`, `UpdateAvailable`, …). No `Arc<Mutex<App>>`.
- **Why current_thread:** one extra OS thread per serial port is cheaper than a multi-thread scheduler, keeps RSS low, and makes ordering deterministic for tests.
- **Backpressure:** serial and build output channels are bounded; overflow drops oldest and shows `⚠ N bytes dropped` in the monitor status line instead of growing memory.
- **Rendering:** draw only when dirty; plotter windows request frames at ≤ 60 FPS, others at most once per event batch.
- **Cancellation:** every job gets a `JobId`; `Esc` on the Output window or `Ctrl+.` cancels → child killed, task aborted, `JobCancelled` event.

---

## 5. Window / workspace state machine

### Data model

```rust
struct Workspace {
    windows: Vec<Window>,   // windows[0] is ALWAYS Window::Home; len() <= 9
    active: usize,          // 0-based; displayed as active + 1
    mru: Vec<WindowId>,     // for Ctrl+Tab ordering option
}

enum WindowKind { Home, Editor(EditorId), SerialMonitor(PortId), Plotter(PortId),
                  Output(JobId), Memory(ElfId), Debugger(SessionId),
                  BoardsManager, LibraryManager, Doctor, Reference }
```

Invariants (property-tested):

1. `windows[0]` is `Home` and cannot be removed or moved.
2. `1 <= windows.len() <= 9`; opening a 10th window asks to replace the least-recently-used non-dirty window.
3. `active < windows.len()`.
4. Opening a file already open focuses the existing window (no duplicates).

### Transitions

| Event | Effect |
|---|---|
| `Focus(n)` (Ctrl/Alt+n) | if `n-1 < len` → `active = n-1`, else flash "no window n" in status line |
| `Next` / `Prev` | `active = (active ± 1) mod len` |
| `Open(kind)` | focus existing match, or push and focus |
| `Close` (Ctrl+W) | on Home → no-op + hint. Dirty editor → `Confirm{Save, Discard, Cancel}` overlay. Then `remove(active)`; subsequent windows shift left (re-index), `active = min(active, len-1)` |
| `Quit` (Ctrl+Q) | collect dirty editors → single confirm listing them; stop serial threads, kill children, restore terminal |

### Modal layering

```
Mode::FirstRun(ThemePicker) ──Enter/Esc──► Mode::Normal
Mode::Normal ⇄ Overlay stack: [Palette | Picker | Prefs | Find | Confirm | Toast-expanded]
```

Overlays capture keys top-down; unhandled keys never fall through to the editor (prevents accidental edits under a dialog). Global keys (`Ctrl+Q`, window switching) are processed before the overlay unless the overlay is a text field.

### Tab bar

`[1: Home] [2: blink.ino●] [3: sensor.cpp] [4: Serial COM3] [5: Plot]` — `●` dirty, error badge `✖2` when the file has errors; truncates names with `…` on narrow terminals, collapses to `1 2 3 4 5` below 60 columns.

---

## 6. Input & keybinding strategy (terminal reality check)

Several spec'd chords are **not transmitted by most terminals in legacy mode**. The plan makes every action reachable regardless:

| Chord | Legacy POSIX terminals | With Kitty keyboard protocol (kitty, WezTerm, foot, Ghostty, recent Alacritty/iTerm2) | Windows Terminal / conhost (crossterm reads `INPUT_RECORD`s directly) |
|---|---|---|---|
| `Ctrl+1..9` | mostly lost / mapped to odd control codes | ✅ | ✅ |
| `Alt+1..9` | ✅ (ESC prefix) | ✅ | ✅ |
| `Ctrl+Tab` | ❌ | ✅ | ✅ (unless WT binds it — it does by default; documented) |
| `Ctrl+Shift+<letter>` | ❌ (indistinguishable from `Ctrl+<letter>`) | ✅ | ✅ |
| `Ctrl+,` | ❌ | ✅ | ✅ |
| `Ctrl+S` / `Ctrl+Q` | ✅ once IXON is off (raw mode does this) | ✅ | ✅ |
| `Ctrl+M` | = Enter | ✅ | ✅ |

Mitigations:

- On start, `PushKeyboardEnhancementFlags(DISAMBIGUATE_ESCAPE_CODES | REPORT_ALTERNATE_KEYS)` if `supports_keyboard_enhancement()` is true; ignored gracefully on Windows/legacy.
- Every chord in the default map has a **legacy fallback** and every action is in the **Command Palette** (`F1` always works). E.g. Prefs: `Ctrl+,` / `F10`; Serial Monitor: `Ctrl+Shift+M` / `Alt+M`; Library Manager: `Ctrl+Shift+I` / `Alt+I`; Next window: `Ctrl+Tab` / `Alt+→` / `F6`.
- The status bar shows a one-time hint when the terminal lacks enhancement ("Ctrl+digit unavailable here — use Alt+1..9").
- `--doctor` includes a **key test** (`lowlvl-cli --doctor --keys`) that prints exactly what the terminal sends.
- Keymap conflicts (two actions on one chord) are rejected at config load with a precise message; the default map is unit-tested for zero conflicts.

---

## 7. C/C++ diagnostic pipeline

```
 producers                                   normalize                    store                         presenters
 ─────────                                   ─────────                    ─────                         ──────────
 compiler stderr (gcc/clang/avr-gcc/xtensa) ─┐
 cl.exe stderr ──────────────────────────────┤
 arduino-cli --format json (compiler_err) ───┼─► core::diag parsers ─► DiagnosticSet ─► DiagnosticStore ─┬─► Bottom Banner
 clangd publishDiagnostics (LSP) ────────────┤     (pure, total,        {source, gen,      keyed by        ├─► Gutter + inline virtual text
 clang-tidy / cppcheck ──────────────────────┘      never panics)        items}            (path, source) ├─► Toast card
                                                                                           latest gen wins └─► Drawer (fuzzy filter)
```

### Model

```rust
struct Diagnostic {
    source: Source,            // Compiler | Linker | Clangd | ClangTidy | Cppcheck
    severity: Severity,        // Error | Warning | Note | Info
    path: Option<PathBuf>,     // None for some linker errors
    span: Option<Span>,        // 1-based line, optional col, optional end
    message: String,
    code: Option<String>,      // -Wunused-variable, C2143, clang-tidy check name
    notes: Vec<Related>,       // "note:" lines + "In file included from" chain
}
```

### Parser coverage (each is a test fixture)

- `path:line:col: error|warning|note|fatal error: msg [-Wflag]` and the column-less `path:line: msg`.
- Windows paths (`C:\Users\x\blink.ino:12:3:`) — split on the **last** three colons after the drive letter.
- `In file included from a.h:3,\n from b.cpp:1:` chains → `notes`.
- `In function 'void loop()':` context lines → attached as context to the next diagnostic.
- Source-excerpt + caret lines are skipped (not treated as diagnostics).
- Linker: `undefined reference to 'foo'`, `multiple definition of`, `region 'FLASH' overflowed by N bytes`, `section '.text' will not fit in region`.
- MSVC: `file(12,3): error C2143: syntax error: missing ';'`.
- Garbage / non-UTF-8 input: decoded lossily, unrecognized lines are kept as raw output only. Property test: parser never panics on arbitrary bytes.
- Always invoke compilers with `-fdiagnostics-color=never` (and `-fno-diagnostics-show-caret` where supported) to keep parsing stable; colors are re-applied from the theme.

### `.ino` handling (important design decision)

`arduino-cli` already emits `#line` directives in its preprocessed `.ino.cpp`, so **compiler** diagnostics point at the real `.ino` lines — no mapping needed for build errors.

**clangd live diagnostics on `.ino` are harder**: the official solution (`arduino-language-server`) is AGPL and must not be reused or vendored. Plan: a clean-room `ino_shadow` module builds a shadow `.cpp` (`#include <Arduino.h>` + auto-generated prototypes + concatenated tabs) with our own line map, opens *that* in clangd using arduino-cli's `--only-compilation-database` flags, and maps diagnostics back. Ships in Phase 3 behind a setting; plain `.c/.cpp/.h` get clangd from day one.

### Presenters

Preference `diagnostics.styles = ["banner", "gutter"]` (any combination of `banner | inline | toast | drawer`), toggled live from Prefs or palette. All four read the same store; jump actions (`Enter`, `F8` next, `Shift+F8` prev) operate on a single ordered cursor (errors before warnings, then by file/line) so counters like `(1/3)` agree across styles.

---

## 8. Toolchain & SDK detection

Runs as a background task at startup (cached in `cache_dir/toolchains.json`, invalidated by PATH/mtime change):

| Toolchain | Discovery |
|---|---|
| `arduino-cli` | PATH; config `arduino_cli_path`; offers Doctor install instructions (official installer link / `brew` / `winget` / `pacman`) — we never download it silently |
| Embedded GCCs | `arduino-cli core list --format json` + `arduino15/packages/*/tools/*` (avr-gcc, arm-none-eabi-gcc, xtensa-esp32*-elf-gcc, riscv32-esp-elf-gcc) |
| Host C/C++ | `clang`/`clang++`, `gcc`/`g++`, `cc`, `zig cc`; Windows: MSYS2/MinGW paths, MSVC via `vswhere.exe -latest -property installationPath` then `vcvars64.bat` **environment capture** (only `cmd /C` exception — see §12) |
| `clangd`, `clang-format`, `clang-tidy`, `cppcheck` | PATH + Homebrew LLVM prefix + `/usr/lib/llvm-*/bin` |
| `pio` | PATH + `~/.platformio/penv/bin` |
| `addr2line`, `size`, `nm`, `objdump` | resolved per-target from the same toolchain dir as the compiler used |

"SDK Bootstrap" = Doctor shows the exact non-root command for the detected OS/package manager and can run **user-level** installs (e.g. `arduino-cli core install`) after confirmation. It never runs `sudo`.

---

## 9. PlatformIO feature map (clean-room)

| PlatformIO capability | lowlvl-cli equivalent | Phase |
|---|---|---|
| `platformio.ini` envs, `extends`, `${...}` interpolation | `lowlvl.toml` `[env.*]` + `pio.rs` importer (translates `board`, `framework=arduino`, `lib_deps`, `build_flags`, `upload_port/speed`, `monitor_speed`, `monitor_filters`) | 2 |
| Non-Arduino frameworks (ESP-IDF, Zephyr, mbed) | not translated; if `pio` is installed, delegate build/upload/test to `pio run -e <env>` and parse its diagnostics | 2/3 |
| `pio device monitor` filters | `time`, `hexlify`, `colorize`, `nocontrol`, `log2file`, `esp32_exception_decoder` / `esp8266_exception_decoder` as composable stream transforms | 4 |
| `pio run -t size` / Inspect | Memory Inspector: `size -A` sections → Flash/RAM bars; `nm --size-sort -C` → top functions/globals | 4 |
| `pio check` | Code Check: `clang-tidy` (preferred) or `cppcheck --template=…`, results into DiagnosticStore | 3 |
| `pio test` | Run Tests panel: host-native test executables (exit code + stdout), or `pio test -e <env>` if present | 3 |
| Library registry | Arduino Library Manager via `arduino-cli lib search/install` (PlatformIO registry not used) | 2 |

Board-mapping table (`board = esp32dev` → `esp32:esp32:esp32`, `uno` → `arduino:avr:uno`, `seeed_xiao_esp32s3` → `esp32:esp32:XIAO_ESP32S3`, `pico` → `rp2040:rp2040:rpipico`, …) ships as data in `core/manifest/boardmap.toml`; unknown boards produce a clear "pick FQBN" prompt rather than a guess.

---

## 10. Configuration, `lowlvl.toml` and theme schema

### `config.toml`

```toml
schema_version = 1
first_run_completed = false
theme = "Terminal Native"

[editor]
tab_width = 2
insert_spaces = true
external_editor = ""          # empty → $VISUAL / $EDITOR on demand
format_on_save = false

[diagnostics]
styles = ["banner", "gutter"] # banner | inline | toast | drawer
toast_timeout_ms = 4000
lsp = "auto"                  # auto | on | off  (auto = on when clangd found and RAM >= 4 GB)

[serial]
default_baud = 115200
line_ending = "nl"            # none | nl | cr | nlcr
ring_lines = 10000
filters = ["time", "colorize"]

[updates]
auto_check_updates = true     # look for a newer lowlvl-cli after start-up
check_cooldown_hours = 6      # at most one GitHub request per 6 h (ETag-cached)
skipped_cli_version = ""      # set by [S] Skip Version on the Home banner
auto_check_board_updates = true          # check a newly connected board's core/firmware
board_update_check_cooldown_hours = 12   # per board
skipped_board_updates = []    # "core:esp32:esp32@3.1.0", "fw:<fqbn>@<version>"

[keys]                        # overrides only; Action names are stable identifiers
"build.verify" = ["ctrl+r"]
"window.next"  = ["ctrl+tab", "f6"]
```

### `lowlvl.toml` (per project)

```toml
[project]
name = "weather-node"
default_env = "xiao_esp32s3"

[env.uno_r4]
fqbn = "arduino:renesas_uno:minima"
build_flags = ["-DDEBUG=1"]
libraries = ["Adafruit BME280 Library@2.2.4"]
upload_port = "auto"
monitor_baud = 115200

[env.xiao_esp32s3]
fqbn = "esp32:esp32:XIAO_ESP32S3"
board_options = { PSRAM = "opi" }
monitor_filters = ["esp_exception_decoder", "time"]

[env.native]                  # host C/C++ target
kind = "host"
compiler = "auto"             # auto | clang | gcc | msvc | zig
std = "c++17"
sources = ["src/**/*.cpp"]
```

### Theme schema (`themes/*.toml`)

```toml
name = "Gruvbox Dark"
schema_version = 1
min_colors = 256              # 16 | 256 | truecolor — engine downsamples if terminal has less

[ui]
bg = "#282828"                # "reset" inherits the terminal background
fg = "#ebdbb2"
border = "#504945"
border_focused = "#fabd2f"
tab_active_bg = "#3c3836"
tab_active_fg = "#fabd2f"
tab_inactive_fg = "#a89984"
status_bg = "#3c3836"
status_fg = "#ebdbb2"
selection_bg = "#504945"
cursor_line_bg = "#32302f"
line_number = "#7c6f64"

[diagnostics]
error = "#fb4934"
warning = "#fabd2f"
info = "#83a598"
banner_error_bg = "#cc241d"
banner_error_fg = "#fbf1c7"
inline_text = "#928374"

[syntax]
keyword = "#fb4934"
type = "#fabd2f"
function = "#b8bb26"
string = "#b8bb26"
number = "#d3869b"
comment = { fg = "#928374", italic = true }
preprocessor = "#8ec07c"
arduino_builtin = "#83a598"   # digitalWrite, Serial, pinMode, HIGH, LOW…
operator = "#ebdbb2"

[plotter]
series = ["#fb4934", "#b8bb26", "#83a598", "#fabd2f", "#d3869b", "#8ec07c"]
axis = "#7c6f64"
```

Color values: `"reset"`, ANSI names (`"red"`, `"bright_blue"`, …), 256-index (`42`), or `#RRGGBB`. Any key may be a table `{ fg, bg, bold, italic, underline }`. Missing keys inherit from `Terminal Native`; unknown keys warn; invalid values fail validation → theme falls back to `Terminal Native` with a toast naming the file and key. Color depth detected from `COLORTERM`, `TERM`, `WT_SESSION`; truecolor → nearest xterm-256 → nearest ANSI-16 (precomputed table, tested).

Built-ins (compiled in via `include_str!`): Terminal Native, Lowlvl Dark, Arduino Classic Dark, Gruvbox Dark, Catppuccin Mocha, Dracula, Nord, Solarized Light, High Contrast Mono.

---

## 11. Licensing plan

- `LICENSE` — full Apache-2.0 text. `NOTICE` — `lowlvl-cli Copyright 2026 Emanuel Ramos` + AS-IS / hardware-damage / lawful-use disclaimer.
- SPDX header `// SPDX-License-Identifier: Apache-2.0` in every source file; `license = "Apache-2.0"` in every `Cargo.toml`.
- `cargo deny` license allow-list: Apache-2.0, MIT, BSD-2/3, ISC, Unicode-3.0, Zlib, MPL-2.0 (file-level, unmodified only). **GPL/AGPL/LGPL = ban** — CI fails if one ever enters the dependency tree.
- External tools are **never** bundled, vendored, linked or redistributed: `arduino-cli` (GPL-3.0), `arduino-language-server` (AGPL-3.0, not used at all), `clangd`/`clang-format`/`clang-tidy` (Apache-2.0 WITH LLVM-exception), GCC toolchains (GPL-3.0 with runtime exception), `cppcheck` (GPL-3.0), `pio` (Apache-2.0), OpenOCD/GDB (GPL). They are invoked as separate processes only; `THIRD_PARTY_LICENSES.md` lists each one and the generated crate license report (`cargo about`).
- Theme palettes for Gruvbox, Catppuccin, Dracula, Nord, Solarized are MIT-licensed upstream → credited in `THIRD_PARTY_LICENSES.md`.
- Offline Reference: written fresh for this project (the official Arduino reference is CC-BY-SA, which would impose share-alike on that content — avoided).
- "Arduino" is a trademark of Arduino SA; README states lowlvl-cli is unaffiliated. The theme name "Arduino Classic Dark" is descriptive — rename to "Classic Teal Dark" if you prefer to stay fully clear (see §15).

---

## 12. Security checklist

- [ ] `#![forbid(unsafe_code)]` in every crate root (CI greps for it).
- [ ] All subprocesses via `tokio::process::Command::new(exe).args([...])` — no `sh -c`, `cmd /C`, `powershell -Command`. **One reviewed exception:** capturing the MSVC environment requires running `vcvars64.bat` through `cmd.exe /d /s /c` with a fixed, non-user-controlled argument; the batch path comes from `vswhere`, is canonicalized, and must live under the Visual Studio install root. Alternative if you reject this: Windows host builds support MinGW/clang/zig only (§15).
- [ ] Executable resolution: absolute paths from detection; never execute from the project directory implicitly (prevents a planted `arduino-cli.exe` in a sketch folder from running — Windows searches CWD first).
- [ ] Arguments that start with `-` and come from user data (file names, library names) are passed after `--` where the tool supports it, or rejected.
- [ ] Path validation: every opened/written path canonicalized; theme/download filenames restricted to `[A-Za-z0-9._-]{1,64}.toml`.
- [ ] Network: HTTPS-only (`reqwest` `https_only(true)`), rustls with webpki roots, 10 s connect / 60 s total timeouts, size caps (themes 64 KB, release asset ≤ 64 MB), redirects limited to `github.com` / `objects.githubusercontent.com` / `api.github.com`.
- [ ] Updater: download archive + `checksums.txt` → verify SHA-256 → extract to temp in same dir → rename-swap (`exe` → `exe.old`, `new` → `exe`) → delete `.old` on next start; on any failure rename back. Note: SHA-256 against a file from the same release proves integrity, not authenticity — §15 proposes adding **minisign/ed25519 signature verification** (pure-Rust `ed25519-dalek`) for real authenticity.
- [ ] No telemetry; update check is opt-in.
- [ ] Never requires root/Administrator; Linux permission problems produce exact `usermod -aG dialout|uucp $USER` / udev rule instructions for the user to run.
- [ ] Parsers are total: fuzz/property tests for diagnostics, `platformio.ini`, plotter lines, ESP traces, theme TOML, LSP frames (Content-Length capped at 16 MB).
- [ ] Terminal restore: RAII `TerminalGuard` (raw mode off, leave alt screen, show cursor, pop keyboard flags) + panic hook that does the same **before** printing the panic; panic message also written to `cache_dir/crash.log`.
- [ ] `cargo audit` + `cargo deny check` in CI on every push.

---

## 13. Testing & quality gates

Every phase must pass, locally and in CI on Windows/macOS/Linux:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo audit
cargo deny check
```

Test layers:

1. **Unit + fixture tests** (core): real captured outputs from avr-gcc 7.3, arm-none-eabi-gcc 13, xtensa-esp32s3-elf-gcc, Apple clang, MinGW gcc, MSVC, arduino-cli JSON; ESP32 & ESP8266 panic dumps; `platformio.ini` samples incl. `extends` and interpolation.
2. **Property tests**: parsers never panic on arbitrary bytes; workspace invariants hold under random action sequences; keymap round-trips.
3. **Mock executables** (engine): a tiny test-only binary target (`tests/bin/fake-tool.rs`) that impersonates `arduino-cli` / `gcc` by replaying fixtures, selected via config path override — no real toolchain needed in CI.
4. **Snapshot tests** (tui): `TestBackend` frames for Home, theme picker, banner, drawer, plotter at 80×24 and 120×40, per built-in theme (insta).
5. **Perf smoke**: startup-to-first-frame and idle RSS measured in CI on Linux; fails if over budget.
6. **Manual hardware matrix** (documented checklist): Uno R3 (CH340 clone), Uno R4 Minima, ESP32-DevKitC (CP210x), XIAO ESP32S3 (native USB CDC — re-enumerates on upload, the real test for auto port handoff), Pico.

Local note: `cargo-audit` and `cargo-deny` are not installed on this machine yet; Phase 2 will install them with `cargo install --locked cargo-audit cargo-deny`.

---

## 14. Phase 2–5 deliverables (unchanged scope, with notes)

- **Phase 2:** workspace scaffold, `core` (diag parsers, lexer, manifest + pio importer, theme, keymap, config), `engine` (proc, arduino_cli, toolchain detect, host runner, compdb, serial enumeration, doctor), `--doctor` / `--version` working end-to-end, full test suite.
- **Phase 3:** TUI (term guard, workspace, Home, first-run picker, theme creator/downloader, editor, diagnostics presenters, palette, prefs), clangd LSP, build/upload/debug flows. Debugger v1 = GDB/MI pane (breakpoints, step, locals, backtrace) driving `arduino-cli debug` / `gdb` + OpenOCD; richer UI later.
- **Phase 4:** serial monitor + filters + ESP decoder, plotter, memory inspector, auto port handoff (incl. USB-CDC re-enumeration wait with timeout), self-updater.
- **Phase 5:** website, CI/CD, themes registry, docs, installers/packaging, VHS tapes, publish commands.

Proposed release-target addition: **`x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`** fully static builds alongside the `-gnu` ones, so "single static binary" holds on every Linux distro (the `-gnu` builds link glibc dynamically).

---

## 15. Decisions needed from you

Recommended defaults are marked **(rec)**; approving the plan as-is accepts all of them.

1. **Workspace split** — 3 library crates + binary **(rec)**, or one single crate with modules (simpler publishing, slower test builds).
2. **MSVC support on Windows** — allow the single reviewed `cmd.exe` call to capture `vcvars64.bat` **(rec)**, or MinGW/clang/zig only.
3. **Release authenticity** — add minisign/ed25519 signature check on top of SHA-256 **(rec)**, or SHA-256 only as spec'd.
4. **musl static Linux builds** — add **(rec)** or keep `-gnu` only.
5. **`.ino` live diagnostics via clean-room shadow + clangd** in Phase 3 **(rec)**, or compile-on-save diagnostics only for `.ino`.
6. **"New Cloud Sketch"** — Arduino Cloud has no public CLI for this; ship as a hook that opens `https://app.arduino.cc/sketches` in the browser **(rec)**, or drop it.
7. **Theme name "Arduino Classic Dark"** — keep **(rec, with unaffiliated notice)**, or rename to "Classic Teal Dark".
8. **Identity placeholders** — GitHub username and name/handle for `LICENSE`/`NOTICE`/URLs (can be supplied any time before Phase 5).
