# Student quickstart

Ten levels take you from Ohm's law to your own firmware. The `lowlvl` program
gives you the exercises and checks your work. It runs on your computer, needs
no account and sends nothing anywhere.

The lessons and exercises are free for non-commercial use (CC BY-NC-SA 4.0).

## 1. Install

macOS and Linux:

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --with-sim --with-learn
```

Windows (PowerShell):

```powershell
$env:LOWLVL_WITH_LEARN = 1; irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```

On Windows, also download `lowlvl-sim` from the
[releases page](https://github.com/manuelrdev/lowlvl-cli/releases/latest). The
first exercise needs it.

If the installer says that the release does not contain `lowlvl-learn` yet,
build it with [Rust](https://rustup.rs/):

```sh
cargo install --git https://github.com/manuelrdev/lowlvl-cli lowlvl-learn
```

## 2. Set up a folder

Open a new terminal:

```sh
mkdir embedded-course
cd embedded-course
lowlvl init
```

`lowlvl init` lists the tools it has found. For the first two levels you need
only the simulator.

## 3. Your first exercise

```sh
lowlvl read 1
lowlvl start l1-first-circuit
lowlvl open l1-first-circuit
```

Draw the circuit, save it, and check it:

```sh
lowlvl check l1-first-circuit
```

Each line of the answer is one check. A ✘ says what was measured and what was
expected.

## Commands

| Command | What it does |
|---|---|
| `lowlvl roadmap` | Shows all levels, exercises and your progress |
| `lowlvl read 3` | Shows the lesson of level 3. `--web` opens it in the browser |
| `lowlvl start <exercise>` | Creates the files in `workspace/<exercise>/` |
| `lowlvl open <exercise>` | Opens the circuit of an exercise in the simulator |
| `lowlvl check <exercise>` | Checks your answer. `--all` checks everything you have started |
| `lowlvl watch <exercise>` | Checks again each time you save |
| `lowlvl hint <exercise>` | Shows the next of three hints |
| `lowlvl reset <exercise>` | Brings the original files back and keeps a copy of yours |

The next level opens when you have passed all exercises of the one before it.

## Tools for later levels

| Levels | You need | Where to get it |
|---|---|---|
| 1, 2 | `lowlvl-sim` | Installer option `--with-sim`, or the releases page |
| 3 to 10 | C and C++ compiler | The installer sets it up |
| 5, 6, 7, 9, 10 | Arduino AVR Boards | Boards Manager of `lowlvl-cli` |
| 8, 9 | RISC-V compiler | The esp32 boards in the Boards Manager, or the package `gcc-riscv64-unknown-elf` on Debian and Ubuntu |

You need no hardware. If you have an Arduino UNO, most programs of levels 5 and
6 run on it too.

## If something does not work

| Problem | Solution |
|---|---|
| `lowlvl: command not found` | Open a new terminal. The installer adds the folder to your PATH |
| "this folder is not set up" | Change to your course folder, or run `lowlvl init` in a new one |
| "there is no exercise" | `lowlvl roadmap` shows the exact names |
| A compiler is missing | Install it from the table above and run `lowlvl init` again |
| A check fails and you do not see why | Read the first ✘ only. The others often follow from it |
| You are stuck | `lowlvl hint`, up to three times. The third one is almost the answer |

Your progress is in `.lowlvl/progress.json` and your work in `workspace/`. Copy
both to move to another computer.

Never work on circuits that are connected to mains power.
