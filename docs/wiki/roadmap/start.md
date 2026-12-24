---
title: Learning Roadmap
description: Ten levels from Ohm's law to your own firmware. A command-line checker tests every exercise.
---
The roadmap teaches embedded systems in ten levels. Each level has one lesson and a set of exercises. The `lowlvl` program creates the exercise files, checks your work and opens the next level.

It is a free learning tool for students. The lessons and exercises use the CC BY-NC-SA 4.0 license, so they may not be used commercially.

If you have never written a sketch, begin with [Guided Learning](wiki:learn). Its lessons take 5 to 10 minutes each and link to the matching levels here.

## Get started

Install `lowlvl` together with the circuit simulator:

::: tabs
@@ macOS / Linux
```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --with-sim --with-learn
```
@@ Windows
```powershell
$env:LOWLVL_WITH_LEARN = 1; irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```
:::

If the installer says that the release does not contain `lowlvl-learn` yet, build it with [Rust](https://rustup.rs/):

```sh
cargo install --git https://github.com/manuelrdev/lowlvl-cli lowlvl-learn
```

Then choose a folder for your work and set it up:

```sh
mkdir embedded-course
cd embedded-course
lowlvl init
```

`lowlvl init` also shows which compilers it has found.

## Work on an exercise

```sh
lowlvl read 1
lowlvl start l1-led-resistor
lowlvl check l1-led-resistor
```

1. Read the lesson of the level.
2. Start an exercise. Its files appear in `workspace/`.
3. Edit the files marked `TODO`, then check them.
4. If you are stuck, `lowlvl hint` gives you up to three hints.

`lowlvl open` shows the circuit of an exercise in the simulator. `lowlvl watch` checks again each time you save. `lowlvl reset` brings the original files back and keeps a copy of yours.

## Six kinds of exercises

Copying a circuit teaches little. Many exercises therefore start with an empty desk or with a device that has failed. The list in each level names the kind:

- **Bench lab:** set up a multimeter or an oscilloscope, then measure in the simulator.
- **Breadboard build:** wire a schematic on an empty breadboard. Every layout that works passes.
- **Blank desk:** you get only the requirements and choose parts, pins and values.
- **Fault finding:** something failed. Find the cause from the measurements.
- **Thought to code:** turn a requirement into tested C or C++.
- **Mini-capstone:** the last exercise of a level uses everything in it.

[How an Engineer Thinks](wiki:roadmap/engineering-playbook) shows the steps from a requirement to a working device. Read it before Level 2 and keep it open.

## How levels open

Level 1 is open. Every other level opens when you have passed all required exercises of the level before it. `lowlvl roadmap` shows your progress, which is stored only on your computer.

## What you need

Circuits and firmware run in the built-in simulator, so you need no hardware. Some levels need another program:

| Levels | Tool | Where to get it |
|---|---|---|
| 1, 2, 5, 6, 7 | `lowlvl-sim` | [Circuit Simulator](wiki:guides/circuit-simulator) |
| 3 to 10 | C and C++ compiler | [C/C++ setup guide](wiki:guides/cpp-ide-guide) |
| 5, 6, 7, 9, 10 | Arduino AVR Boards | [Boards Manager](wiki:hardware/boards-drivers) |
| 8, 9 | RISC-V compiler | The esp32 boards in the Boards Manager, or your package manager |

> [!WARNING] Real circuits
> The exercises use low voltages in a simulator. Never work on circuits that are connected to mains power.
