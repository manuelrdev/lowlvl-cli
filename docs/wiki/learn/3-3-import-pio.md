---
id: "3-3-import-pio"
title: "Lesson 3.3: Migrate from PlatformIO"
track: "guided-learning"
module: 3
module_title: "Real-World Embedded Workflows"
step: 3
duration_min: 7
difficulty: "intermediate"
modes: ["cli"]
prereqs: ["3-1-multi-board"]
verify: "envs:2"
objectives:
  - "Convert a platformio.ini into a lowlvl.toml"
  - "Check what the converter reports"
---
PlatformIO describes projects in `platformio.ini`. lowlvl-cli reads this file and writes a `lowlvl.toml` next to it. The original stays as it is, so you can go back at any time.

If you have no PlatformIO project, make a folder `imported` and save this file in it:

```ini title="platformio.ini"
[platformio]
default_envs = uno

[env]
framework = arduino
monitor_speed = 9600

[env:uno]
platform = atmelavr
board = uno

[env:esp32dev]
platform = espressif32
board = esp32dev
lib_deps = bblanchon/ArduinoJson@^7.0.4
```

## Predict

:::predict
The section `[env]` has no name. What becomes of its two settings?
---
They are copied into every environment. In PlatformIO, `[env]` holds the shared settings. In `lowlvl.toml`, each environment stands on its own.
:::

## Run

:::lab
```sh
lowlvl-cli --import-pio imported
```
:::

```output title="Result"
wrote imported/lowlvl.toml (2 environments)
note: env:esp32dev: library 'ArduinoJson' version range '^7.0.4' pinned to exactly 7.0.4
```

## Investigate

Each `note` is something to check. Here the range `^7.0.4` became the exact version 7.0.4, so that every build uses the same library.

The converter only writes the file. It does not download libraries. Install them in the Library & Package Manager ([[Alt+I]]).

:::check A board is not in the list of lowlvl-cli. What does the converter do?
( ) It picks a similar board :: A wrong board can build and then fail in ways that are hard to find.
( ) It stops :: The other environments are still useful, so it goes on.
(x) It keeps PlatformIO for that environment and tells you :: The environment gets `kind = "pio"`, until you set an `fqbn`.
:::

## Modify

Give the UNO a faster serial port: 115200 baud. Change only `lowlvl.toml`.

:::hint 1
The setting has a different name than in PlatformIO.
:::
:::hint 2
`monitor_speed` became `monitor_baud`.
:::
:::hint 3
```toml
[env.uno]
kind = "arduino"
fqbn = "arduino:avr:uno"
monitor_baud = 115200
```
:::

## Make

Import a project of your own, or change the example so that it has a third environment, and import it again with `--force`.

:::check
- [ ] `lowlvl.toml` has two environments
- [ ] You read every note
- [ ] `platformio.ini` is unchanged
:::

:::deep-dive
The table of all settings is in [PlatformIO Migration](wiki:hardware/platformio).
:::
