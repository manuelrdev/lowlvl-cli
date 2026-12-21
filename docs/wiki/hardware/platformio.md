---
title: PlatformIO Migration
nav: PlatformIO Migration
description: Open PlatformIO projects in lowlvl-cli, convert platformio.ini to lowlvl.toml, or keep building with PlatformIO.
---
## Three choices

When you open a folder that has a `platformio.ini` but no `lowlvl.toml`, lowlvl-cli asks whether to convert it:

| Answer | What happens |
|---|---|
| **y**, convert | a `lowlvl.toml` is written next to `platformio.ini`; builds use arduino-cli. `platformio.ini` isn't changed |
| **n**, keep it | the project builds with your installed PlatformIO (`pio`), exactly as before |
| mix | convert, and mark the environments that need PlatformIO with `kind = "pio"` |

Either way, the editor, error display, Serial Monitor, Plotter and Memory Inspector work the same.

## Converting

Three ways:

- Open the folder and answer **y**.
- Home → **Import platformio.ini…**
- From a terminal: `lowlvl-cli --import-pio path/to/project` (add `--force` to overwrite an existing `lowlvl.toml`).

Anything that can't be translated exactly is listed as a warning afterwards, so you know what to check. The converter reads the file itself; it never runs PlatformIO.

### Example

```ini title="platformio.ini"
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

becomes

```toml title="lowlvl.toml"
[project]
name = "my-project"
default_env = "esp32dev"

[env.esp32dev]
kind = "arduino"
fqbn = "esp32:esp32:esp32"
libraries = ["ArduinoJson@7.0.4"]
monitor_baud = 115200
monitor_filters = ["esp_exception_decoder", "time"]

[env.native]
kind = "host"
build_flags = ["-std=c++17", "-Wall"]
compiler = "auto"
std = "c++17"
```

with the warning *library 'ArduinoJson' version range '^7.0.4' pinned to exactly 7.0.4*.

### How settings carry over

| `platformio.ini` | `lowlvl.toml` |
|---|---|
| `[env:NAME]` | `[env.NAME]` |
| `default_envs` | `default_env` |
| `framework = arduino` + `board` | `fqbn`, looked up in a built-in board list |
| `platform = native` | `kind = "host"` (runs on your computer) |
| any other framework (ESP-IDF, STM32Cube, Zephyr…) | `kind = "pio"` (still built by PlatformIO) |
| `build_flags` | `build_flags` |
| `lib_deps` | `libraries`, pinned to a version |
| `upload_port`, `upload_speed` | same names |
| `upload_protocol` | `programmer` |
| `monitor_speed` | `monitor_baud` |
| `monitor_filters` | `monitor_filters` (the ESP decoders become `esp_exception_decoder`) |
| `extends`, the shared `[env]` section, `${…}` references | resolved while converting |
| `board_build.*`, `build_src_filter`, `extra_scripts` | not converted; listed as warnings |

> [!WARNING] Libraries aren't installed automatically yet
> The `libraries` list records what the project needs. Install each one once from the Library & Package Manager ([[Alt+I]]), or with `arduino-cli lib install "ArduinoJson@7.0.4"`. Libraries from Git URLs or local folders are skipped with a warning; install them with `arduino-cli lib install --git-url` or `--zip-path`.

> [!NOTE] Unknown boards are never guessed
> If a PlatformIO board id isn't in lowlvl-cli's list, that environment stays `kind = "pio"`, with a warning, rather than getting a wrong board. Set `fqbn` yourself (the Boards Manager shows each board's FQBN) to switch it over.

## `lowlvl.toml`

A small manifest describing how to build a project. Each `[env.NAME]` is one way to build it; Verify and Upload use `default_env`.

```toml title="lowlvl.toml"
[project]
name = "weather-node"
default_env = "xiao"

# A board, built and uploaded with arduino-cli
[env.xiao]
fqbn = "esp32:esp32:XIAO_ESP32S3"
board_options = { PSRAM = "opi", USBMode = "hwcdc" }
build_flags = ["-DDEBUG_LEVEL=2"]
libraries = ["Adafruit BME280 Library@2.2.4", "ArduinoJson"]
upload_port = "auto"
monitor_baud = 115200
monitor_filters = ["time", "colorize", "esp_exception_decoder"]

# A classic Uno through a USBasp programmer
[env.uno]
fqbn = "arduino:avr:uno"
programmer = "usbasp"
monitor_baud = 9600

# Unit tests that run on your computer
[env.native]
kind = "host"
std = "c++17"
sources = ["src/**/*.cpp", "test/**/*.cpp"]

# Anything else is handed to PlatformIO
[env.stm32_cube]
kind = "pio"
```

| Key | For | Meaning |
|---|---|---|
| `kind` | all | `"arduino"` (default), `"host"` or `"pio"` |
| `fqbn` | arduino | the board's full name, e.g. `arduino:avr:uno` |
| `board_options` | arduino | board menu choices (PSRAM, USB mode, partition scheme…) |
| `build_flags` | arduino, host | extra compiler flags |
| `libraries` | arduino | `"Name"` or `"Name@1.2.3"` |
| `upload_port` | arduino | `"auto"`, or e.g. `"COM3"`, `"/dev/ttyACM0"` |
| `programmer` | arduino | for Upload Using Programmer and Burn Bootloader |
| `monitor_baud`, `monitor_filters` | all | Serial Monitor settings for this environment |
| `compiler`, `std`, `sources` | host | which compiler, language standard and source files |

Typos are errors, not silently ignored: lowlvl-cli refuses to open a project with an invalid `lowlvl.toml` and tells you which line is wrong.

## Keeping PlatformIO

You don't have to migrate. For an environment with `kind = "pio"`, or a `platformio.ini` project you didn't convert, lowlvl-cli runs:

| Action | Runs |
|---|---|
| Verify | `pio run -e <env>` |
| Upload | `pio run -e <env> -t upload` |
| Run Tests | `pio test -e <env>` |

PlatformIO's output goes through the same error reader, so problems still appear in the editor and the drawer. To get `pio`, pick **PlatformIO Core** in the installer's extras menu, or install it however you prefer.
