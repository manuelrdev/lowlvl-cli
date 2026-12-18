---
title: Home Screen & Workspaces
nav: Home Screen & Workspaces
description: How windows work in lowlvl-cli, what the Home screen shows, and how to move between sketches, monitors and tools.
---
## Windows, not menus

Everything in lowlvl-cli opens as a numbered **window**, shown as a tab along the top:

```output title="Tabs"
 1: Home   2: Blink.ino   3: Serial Monitor   4: Serial Plotter
```

- **Window 1 is always Home.** It can't be closed.
- Each sketch, file, Serial Monitor, Serial Plotter, Boards Manager and so on opens as the next window.
- Jump to a window with [[Ctrl+1]]…[[Ctrl+9]] (or [[Alt+1]]…[[Alt+9]]). [[Ctrl+Tab]] / [[F6]] goes to the next one.
- [[Ctrl+W]] closes the current window and takes you back to Home. If the file has unsaved changes, you're asked first. Closing a Serial Monitor frees its port.

Think of the windows as one workspace: a sketch, its monitor and its plotter side by side in tabs, a key apart.

## The Home screen

```output title="Home (wide terminal)"
╭─ 1: Home ──────────────────────────────────────────────────────────────╮
│  .-----.   lowlvl-cli   Arduino & C/C++ Terminal IDE                   │
│  | ^_^ |   "XIAO ESP32S3 on /dev/cu.usbmodem1101 - ready to build & fla│
│ /|_____|\  Updates  up to date                                         │
│   d   b    Folder   ~/Developer/lowlvl-cli                             │
╰────────────────────────────────────────────────────────────────────────╯
╭─ START ──────────────────────────╮╭─ SYSTEM STATUS ────────────────────╮
│ ── CREATE ───────────────────────││ ● arduino-cli 1.6.1                 │
│ ▸ New Arduino Sketch       Ctrl+N││ ● host C/C++: clang                 │
│   New C/C++ Project              ││ ● clangd: running                   │
│   New Single C/C++ File          │╰─────────────────────────────────────╯
│ ── OPEN ─────────────────────────│╭─ QUICK KEYS ───────────────────────╮
│   Open Project / Sketchbook…     ││ Ctrl+1..9     switch window         │
│   Import platformio.ini…         ││ Ctrl+W        close, back to Home   │
```

It has four parts.

### The robot

The little robot at the top tells you, in one line, what's going on. Its face changes with it:

| Face | Means |
|---|---|
| `o_o` | idle: nothing connected yet, or a tool is missing (it tells you which) |
| `^_^` | a board is connected and ready to build and flash |
| `o.O` | busy: a build, upload or program is running |
| `x_x` | the last build has errors. It tells you how many, and which key jumps to the first |

Next to it: whether a lowlvl-cli update is available, and which Developer folder is in use.

### START

The actions you need most, grouped as **Create**, **Open**, **Tools** and **Help**, then your **Recent** projects. Move with [[↑]] / [[↓]] and press [[Enter]]. The shortcut for each item is shown on the right, so you learn the keys as you go.

### System status

A quick health check: arduino-cli, your C/C++ compiler, clangd, and the connected board. A `○` marks something to look at; run **Environment Doctor** from START → Tools for the details.

### Quick keys

The six keys worth remembering. They're shown as your terminal can send them: if your terminal can't send [[Ctrl+1]], it shows [[Alt+1]] instead. On macOS it adds a short note about [[⌘+Q]] and [[⌘+W]] (see [Keybindings](wiki:using/keybindings#macos-and-the-cmd-key)).

> [!TIP]
> Narrow terminal? Home switches to a single column below about 90 columns, and the robot's banner shortens. Everything is still there; scroll the START list with the arrow keys.

## Opening things

| You want to… | Do this |
|---|---|
| start a new Arduino sketch | [[Ctrl+N]], or START → New Arduino Sketch |
| start a C/C++ program for your computer | START → New C/C++ Project (a folder with `src/`) or New Single C/C++ File |
| open an existing sketch or project | [[Ctrl+O]]. Pick a sketch folder, a project folder, or a single `.ino`/`.c`/`.cpp` file |
| open from the command line | `lowlvl-cli path/to/Blink` opens it as window 2 |
| bring in a PlatformIO project | START → Import platformio.ini… (see [PlatformIO Migration](wiki:hardware/platformio)) |
| run any command by name | [[F1]] or [[Ctrl+Shift+P]] opens the Command Palette; type part of a name |

## Quitting

[[Ctrl+Q]] quits. If any file has unsaved changes, you're asked first. Quitting also stops everything lowlvl-cli started: builds, uploads, the language server and programs you ran, including their child processes. The same happens if you close the terminal window, or the system shuts it down.

## Preferences

[[Ctrl+,]] (or [[F10]]) opens **Preferences**: theme, error styles, tab width, Serial Monitor defaults and the update checks. Changes apply immediately and are saved in `config/config.toml` in your [Developer folder](wiki:installation/developer-folder).
