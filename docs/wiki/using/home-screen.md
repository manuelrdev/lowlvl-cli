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

![Open Preferences for themes, diagnostics and updates. Press F to filter recent projects.](screenshots/home.png)

Arrows follow the tool grid. Esc closes a dialog or clears a filter first, then goes back one screen at a time. Home remembers your selection. Ctrl+W closes the tab.

Preferences and F1 switch the local CPU and RAM meter between bar, numbers and off. The telemetry_style setting is saved in config.toml. Off stops sampling.

## Opening things

| You want to… | Do this |
|---|---|
| start a new Arduino sketch | [[Ctrl+N]], or Home → New Arduino Sketch |
| start a C/C++ program for your computer | Home → New / Edit C/C++ File |
| open an existing sketch or project | [[Ctrl+O]]. Pick a sketch folder, a project folder, or a single `.ino`/`.c`/`.cpp` file |
| open from the command line | `lowlvl-cli path/to/Blink` opens it as window 2 |
| bring in a PlatformIO project | Home → Import platformio.ini… (see [PlatformIO Migration](wiki:hardware/platformio)) |
| run any command by name | [[F1]] or [[Ctrl+Shift+P]] opens the Command Palette; type part of a name |

## Quitting

[[Ctrl+Q]] quits. If any file has unsaved changes, you're asked first. Quitting also stops everything lowlvl-cli started: builds, uploads, the language server and programs you ran, including their child processes. The same happens if you close the terminal window, or the system shuts it down.

## Preferences

[[Ctrl+,]] (or [[F10]]) opens **Preferences**: theme, error styles, tab width, Serial Monitor defaults and the update checks. Changes apply immediately and are saved in `config/config.toml` in your [Developer folder](wiki:installation/developer-folder).

Use Tab to change panes and / to search. Enter edits a value or opens a tool.

![Workspace preferences](screenshots/preferences.png)
