---
title: Home Screen & Workspaces
description: How windows work in lowlvl-cli, what the Home screen shows, and how to move between sketches, monitors and tools.
---
## Windows, not menus

Use the numbered tabs to switch workspaces.

Esc goes back. Press Esc twice within 400 ms to return Home. Switching tabs closes transient managers.

```output title="Tabs"
 1: Home   2: Code Studio   3: Serial   4: Plotter   5: Libs & Pkgs   6: Preferences
 7: RTOS/GDB   8: Hex/Mem/SVD
```

- **Window 1 is always Home.** It can't be closed.
- Code Studio groups open files.
- Tabs 7 and 8 are optional. To add them, open window 5, press `2` for Packages and install **RTOS/GDB** or **Hex/Mem/SVD**. Until then, their keys and the command palette (F1) tell you so.
- In a terminal narrower than 125 columns, tabs shrink to their numbers and only the open one keeps its name.
- Ctrl+1 through Ctrl+8 switch workspaces.
- Opt+W or Alt+W closes a code tab. Closing the last tab opens a blank sketch.

Think of the windows as one workspace: a sketch, its monitor and its plotter side by side in tabs, a key apart.

The board name and port take priority. On narrow screens the brand icon disappears to leave room for long port names.

Use + to import a board. Use G in the Library & Package Manager to add a GitHub repository.

![Import Custom Board](screenshots/custom-board.png)

Open two projects, press F4 and choose Link A ↔ B. Set different ports before opening the serial link.

![Link A ↔ B](screenshots/bridge.png)

![Preferences](screenshots/preferences.png)

## The Home screen

![Open Preferences for themes, diagnostics and updates. Press F to filter recent projects.](screenshots/home.png)

Arrows follow the tool grid. Esc closes a dialog or clears a filter first, then goes back one screen at a time. Home remembers your selection. Ctrl+W closes the tab.

Preferences and F1 switch the local CPU and RAM meter between bar, numbers and off. The telemetry_style setting is saved in config.toml. Off stops sampling. The RAM bar is full at 64 MB in a terminal and at 256 MB in lowlvl-desktop, which also holds its window's pixels. It turns to the warning color at 60% and to the error color at 85%.

## Opening things

| You want to… | Do this |
|---|---|
| start a new Arduino sketch | [[Ctrl+N]], or Home → New Arduino Sketch |
| start a C/C++ program for your computer | Home → New C/C++ or RTOS Project ([C/C++ IDE guide](wiki:guides/cpp-ide-guide)) |
| open an existing sketch or project | [[Ctrl+O]]. Pick a sketch folder, a project folder, or a single `.ino`/`.c`/`.cpp` file |
| open from the command line | `lowlvl-cli path/to/Blink` opens it as window 2 |
| bring in a PlatformIO project | Home → Import platformio.ini… (see [PlatformIO Migration](wiki:hardware/platformio)) |
| run any command by name | [[F1]] or [[Ctrl+Shift+P]] opens the Command Palette; type part of a name |

## Quitting

[[Ctrl+Q]] quits. If any file has unsaved changes, you're asked first. Quitting also stops everything lowlvl-cli started: builds, uploads, the language server and programs you ran, including their child processes. The same happens if you close the terminal window, or the system shuts it down.

## Preferences

[[Ctrl+,]] (or [[F10]]) opens **Preferences**: theme, error styles, tab width, Serial Monitor defaults and the update checks. Changes apply immediately and are saved in `config/config.toml` in your [Developer folder](wiki:installation/developer-folder).

Preferences opens on the left. Use ↑ and ↓ to browse, → to enter settings and ← to return. Press Enter or Space, or click to change a value. Press / to search.

![Workspace preferences](screenshots/preferences.png)
