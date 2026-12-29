# `lowlvl.toml` projects and PlatformIO migration

lowlvl-cli opens three kinds of folders:

| Folder contains | Opens as |
|---|---|
| `Name/Name.ino` (an Arduino sketch) | a sketch: board and port come from the selector, or from `lowlvl.toml` if present |
| `lowlvl.toml` | a project with one or more **environments** |
| `platformio.ini` but no `lowlvl.toml` | asks: **y** translates it to `lowlvl.toml`, **n** opens it as-is and builds with your `pio` |
| plain `.c`/`.cpp` files | a host C/C++ project (compiled and run on this computer) |

## `lowlvl.toml`

A small, PlatformIO-inspired manifest. Each `[env.NAME]` table is one way to
build the project. Verify (`Ctrl+R`) and Upload (`Ctrl+U`) use
`project.default_env`, or the first environment.

```toml
[project]
name = "weather-node"
default_env = "xiao_esp32s3"

# An Arduino board, built and uploaded with arduino-cli.
[env.xiao_esp32s3]
fqbn = "esp32:esp32:XIAO_ESP32S3"
board_options = { PSRAM = "opi", USBMode = "hwcdc" }
build_flags = ["-DDEBUG_LEVEL=2"]
libraries = ["Adafruit BME280 Library@2.2.4", "ArduinoJson"]
upload_port = "auto"
monitor_baud = 115200
monitor_filters = ["time", "colorize", "esp_exception_decoder"]

# Classic AVR with an external programmer.
[env.uno]
fqbn = "arduino:avr:uno"
programmer = "usbasp"
monitor_baud = 9600

# Unit tests compiled and run on this computer.
[env.native]
kind = "host"
compiler = "auto"          # auto | clang | gcc | zig
std = "c++17"
sources = ["src/**/*.cpp", "test/**/*.cpp"]

# Anything else is delegated to PlatformIO Core.
[env.stm32_cube]
kind = "pio"
```

### `[project]`

| Key | Type | Meaning |
|---|---|---|
| `name` | string | display name |
| `default_env` | string | environment used by Verify/Upload (default: the first one) |

### `[env.NAME]`

Environment names may contain letters, digits, `_` and `-`.

| Key | Applies to | Meaning |
|---|---|---|
| `kind` | all | `"arduino"` (default), `"host"` or `"pio"` |
| `fqbn` | arduino | fully qualified board name, e.g. `arduino:avr:uno`. Required for `arduino` |
| `board_options` | arduino | table of board menu options, appended to the FQBN (`esp32:esp32:XIAO_ESP32S3:PSRAM=opi,USBMode=hwcdc`) |
| `build_flags` | arduino, host | extra compiler flags (array) |
| `libraries` | arduino | `"Name"` or `"Name@1.2.3"`: the project's library dependencies. lowlvl-cli doesn't install them automatically yet, so install them once from the Library Manager (`Ctrl+Shift+I`) or with `arduino-cli lib install "Name@1.2.3"` |
| `upload_port` | arduino | `"auto"` or a port such as `COM3` or `/dev/ttyACM0` |
| `upload_speed` | arduino | upload baud rate, when the core supports it |
| `programmer` | arduino | programmer id for Upload Using Programmer / Burn Bootloader |
| `monitor_baud` | all | Serial Monitor / Plotter baud rate |
| `monitor_filters` | all | any of `time`, `hexlify`, `colorize`, `nocontrol`, `log2file`, `esp_exception_decoder` |
| `compiler` | host | `auto`, `clang`, `gcc` or `zig` |
| `std` | host | language standard, e.g. `c11` or `c++17` |
| `sources` | host | source globs relative to the project |

Unknown keys are errors, so typos don't go unnoticed: lowlvl-cli refuses to
open a project whose `lowlvl.toml` is invalid, and names the problem.

## Importing `platformio.ini`

Three ways:

- open the folder in lowlvl-cli and answer **y**;
- Home → *Import platformio.ini…* (or the palette);
- non-interactive: `lowlvl-cli --import-pio path/to/project`. Add `--force`
  to overwrite an existing `lowlvl.toml`.

The importer is a clean-room reader written for lowlvl-cli. It never runs
PlatformIO and never changes `platformio.ini`. It understands sections,
multi-line values, `;`/`#` comments, the shared `[env]` section, `extends`, and
`${section.key}` / `${this.key}` interpolation. `${sysenv.*}` is left as-is.
Everything that can't be translated exactly is listed as a warning after the
import.

### How options are translated

| `platformio.ini` | `lowlvl.toml` |
|---|---|
| `[env:NAME]` | `[env.NAME]` (characters outside `A-Z a-z 0-9 _ -` become `_`, with a warning) |
| `default_envs` | `project.default_env` (first one that exists) |
| `platform = native` | `kind = "host"`, `compiler = "auto"`. `-std=` from `build_flags` becomes `std` |
| `framework = arduino` + `board` | `fqbn` from the [board map](../crates/lowlvl-core/src/manifest/boardmap.toml). Unknown boards stay `kind = "pio"` with a warning |
| any other framework (ESP-IDF, STM32Cube, Zephyr, ...) | `kind = "pio"` |
| `build_flags` | `build_flags`, split like a shell would (quotes respected, nothing executed) |
| `lib_deps = owner/Name@^1.2.3` | `libraries = ["Name@1.2.3"]`. Ranges are pinned to the base version (warning). Git URLs and local paths are skipped (warning: install them with `arduino-cli lib install --git-url` / `--zip-path`) |
| `upload_port`, `upload_speed` | same keys |
| `upload_protocol` | `programmer`, except `serial`, `esptool` and `picotool`, which are the default upload method |
| `monitor_speed` | `monitor_baud` |
| `monitor_filters` | `esp32_exception_decoder` / `esp8266_exception_decoder` → `esp_exception_decoder`. `time`, `hexlify`, `colorize`, `nocontrol` and `log2file` are kept. `default`/`direct` are dropped. Others: warning |
| `build_src_filter` / `src_filter` | not translated (warning). Set `sources` by hand |
| `board_build.*`, `board_upload.*` | not translated (warning). Use `board_options` |
| everything else (`extra_scripts`, `test_*`, `debug_*`, ...) | ignored |

### Example

```ini
; platformio.ini
[platformio]
default_envs = esp32dev

[env]
framework = arduino
monitor_speed = 115200
lib_deps = bblanchon/ArduinoJson@^7.0.4

[env:esp32dev]
platform = espressif32
board = esp32dev
monitor_filters = esp32_exception_decoder, time

[env:native]
platform = native
build_flags = -std=c++17 -Wall
```

becomes (this is the importer's actual output)

```toml
# Imported from platformio.ini by lowlvl-cli 0.1.0
[project]
name = "my-project"
default_env = "esp32dev"

[env.esp32dev]
kind = "arduino"
fqbn = "esp32:esp32:esp32"
libraries = ["ArduinoJson@7.0.4"]
monitor_baud = 115200
monitor_filters = [
    "esp_exception_decoder",
    "time",
]

[env.native]
kind = "host"
build_flags = [
    "-std=c++17",
    "-Wall",
]
libraries = ["ArduinoJson@7.0.4"]
monitor_baud = 115200
compiler = "auto"
std = "c++17"
```

with the warning *"library 'ArduinoJson' version range '^7.0.4' pinned to
exactly 7.0.4"*. Here `native` inherits `framework` and `lib_deps` from the
shared `[env]` section, just as it does in PlatformIO. Delete what you don't
need.

## Keeping PlatformIO

You don't have to migrate. With `kind = "pio"`, or when you open a
`platformio.ini` project without importing it, lowlvl-cli runs your installed
PlatformIO Core:

| Action | Runs |
|---|---|
| Verify | `pio run -e <env>` |
| Upload | `pio run -e <env> -t upload` |
| Run Tests | `pio test -e <env>` |

Output goes through the same diagnostics parser, so errors still appear in the
editor, the banner and the problems drawer. The Serial Monitor, Plotter and
Memory Inspector work the same for every kind of environment.

## Board map

`crates/lowlvl-core/src/manifest/boardmap.toml` maps PlatformIO board ids to
arduino-cli FQBNs (Uno, Nano, Mega, Leonardo, Micro, Nano Every, Due, Uno R4,
Nano 33 BLE, ESP32/S2/S3/C3 dev kits, NodeMCU, D1 mini, Seeed XIAO variants,
Pico / Pico W, Teensy 4.x, Blue Pill and Nucleo boards). Contributions are
welcome: unknown boards are never guessed.
