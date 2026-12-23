---
id: "3-1-multi-board"
title: "Lesson 3.1: Multi-Board Projects with lowlvl.toml"
track: "guided-learning"
module: 3
module_title: "Real-World Embedded Workflows"
step: 1
duration_min: 9
difficulty: "intermediate"
modes: ["sim", "cli"]
prereqs: ["1-1-blink"]
sim_project: "1-1-blink.lsim"
verify: "envs:2"
starter: "1-1-blink"
objectives:
  - "Describe two boards in one lowlvl.toml"
  - "Build the same sketch for each of them"
---
A sketch does not say which board it is for. The file `lowlvl.toml`, next to the sketch, does. Each `[env.NAME]` is one way to build the project. Verify and Upload use the one named in `default_env`.

```toml title="lowlvl.toml"
[project]
name = "beacon"
default_env = "uno"

[env.uno]
fqbn = "arduino:avr:uno"
monitor_baud = 115200
```

An **FQBN** is the full name of a board: maker, family and model.

## Predict

:::predict
The sketch uses `LED_BUILTIN` and `delay()`. Which lines must change to build it for an UNO R4 WiFi as well?
---
None in the sketch. The core of each board defines `LED_BUILTIN` for its own pin. Only `lowlvl.toml` gets a second environment.
:::

## Run

:::lab
Make a folder `beacon` with your Blink sketch as `beacon.ino` and the `lowlvl.toml` from above. Open it with `lowlvl-cli beacon`, then press [[Ctrl+R]] to verify.
:::

The build output names the board, `arduino:avr:uno`. With the simulator open, [[Ctrl+U]] flashes the same build into the simulated UNO.

## Investigate

lowlvl-cli refuses to open a project with a mistake in `lowlvl.toml` and names the line. A wrong key is an error too, so a typo never passes in silence.

:::check You write defualt_env by mistake. What happens?
( ) The first environment is used :: lowlvl-cli does not guess when it finds a key it does not know.
(x) The project does not open, and you see the line :: Unknown keys are errors.
( ) The sketch is built for every board :: Verify always builds one environment.
:::

## Modify

Add a second board. Any board whose core is installed will do.

:::hint 1
Copy the block `[env.uno]` and change two things.
:::
:::hint 2
You need a new name after `env.` and the FQBN of the other board. The Boards Manager ([[Alt+B]]) shows it.
:::
:::hint 3
```toml
[env.r4]
fqbn = "arduino:renesas_uno:unor4wifi"
monitor_baud = 115200
```
:::

## Make

Set `default_env` to the new board, save, open the folder again and press [[Ctrl+R]].

:::check
- [ ] `lowlvl.toml` has at least two `[env.…]` blocks
- [ ] The sketch builds for the first board
- [ ] The same sketch builds for the second board
:::

:::deep-dive
Every key of [lowlvl.toml](wiki:hardware/platformio#lowlvl-toml), with host programs and unit tests.
:::
