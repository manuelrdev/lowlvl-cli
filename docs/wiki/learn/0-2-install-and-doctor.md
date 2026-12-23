---
id: "0-2-install-and-doctor"
title: "Lesson 0.2: Install & Environment Doctor"
track: "guided-learning"
module: 0
module_title: "Ready to Build"
step: 2
duration_min: 8
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["0-1-choose-your-lab"]
playground_example: "blink"
verify: "doctor"
objectives:
  - "Install lowlvl-cli and, if you want it, the simulator"
  - "Read a Doctor report and act on it"
---
If you work in the browser, you can read this lesson and install later.

## Predict

:::predict
The Environment Doctor marks each row with `OK`, `INFO`, `WARN` or `FAIL`. Which of them stop you from building a sketch?
---
Only `FAIL`. `WARN` means that something useful is missing. `INFO` is optional.
:::

## Run

:::lab
:::

:::mode playground
There is nothing to install. The playground has its own Doctor: open **Preferences** with `6` and choose **Environment Doctor** to see what a report looks like.
:::
:::mode sim
::: tabs
@@ macOS / Linux
```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --with-sim
```
@@ Windows
```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```
Then download `lowlvl-sim` for Windows from the [latest release](https://github.com/manuelrdev/lowlvl-cli/releases/latest) and unpack it.
:::

Open a **new** terminal. Start `lowlvl-cli`, press [[Alt+B]] for the Boards Manager and install **Arduino AVR**. The simulator needs this compiler too.
:::
:::mode hardware
Install lowlvl-cli:

::: tabs
@@ macOS / Linux
```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
```
@@ Windows
```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```
:::

Open a **new** terminal. Start `lowlvl-cli`, press [[Alt+B]] for the Boards Manager and install the core for your board: **Arduino AVR** for an UNO R3, **Arduino UNO R4** or **ESP32**.
:::

## Investigate

Run the Doctor in a terminal:

```sh
lowlvl-cli --doctor
```

The last line counts the results. A row that is not `OK` has a second line that starts with `↳`. It tells you what to do next, usually with a command to copy.

```output title="Example"
[INFO] cppcheck             not found — Static Code Check (alternative)
       ↳ brew install cppcheck

10 ok, 0 warnings, 0 failures
```

:::check The Doctor reports 9 ok, 2 warnings and 0 failures. What now?
(x) Continue with the course :: Nothing essential is missing. You can fix the warnings later.
( ) Install everything again :: Not needed. Even for a failure, the `↳` line is the shorter way.
( ) Buy another board :: The Doctor checks your computer. It passes without any board.
:::

## Modify

Pick one row that is not `OK` and follow its `↳` line. If every row is `OK`, unplug your board and see which row changes.

:::hint 1
Start with `FAIL`, then `WARN`. You may ignore `INFO`.
:::
:::hint 2
If the command `lowlvl-cli` is not found, you are probably still in the old terminal window.
:::
:::hint 3
Copy the command after `↳`, run it, then run the Doctor again:

```sh
lowlvl-cli --doctor
```
:::

## Make

From now on, lowlvl-cli can prepare the lessons for you. `lowlvl-cli learn` lists them, `learn start` creates a folder with the starter files, and `learn check` tests your work.

:::check
- [ ] The report ends with 0 failures, or you work in the browser
- [ ] You can say what the `↳` line is for
:::

:::deep-dive
Every check and the common problems are in [Interactive Environment Doctor](wiki:reference/doctor). The full walk-through is in [Install](wiki:installation/install).
:::
