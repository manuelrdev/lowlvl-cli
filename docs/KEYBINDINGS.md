# Keybinding cheatsheet

Every action is also in the **Command Palette** (`F1`, or `Ctrl+Shift+P`),
which shows the current key next to each entry. **Keyboard Shortcuts**
(`Alt+K`) shows this table inside the app, including your own remaps.

## Why most keys have two chords

Classic terminals cannot send `Ctrl+1..9`, `Ctrl+Tab`, `Ctrl+,` or
`Ctrl+Shift+<letter>`: they arrive as plain digits, `Tab` or nothing at all.
lowlvl-cli turns on the kitty keyboard protocol when the terminal reports
support for it (for example kitty, WezTerm, foot, Ghostty and recent Alacritty),
and then the Arduino-IDE-style chords work. On Windows the console delivers
them natively, but **Windows Terminal reserves some chords for itself** by
default (`Ctrl+Tab`, `Ctrl+Shift+P`, `Ctrl+Shift+F`, `Ctrl+Shift+M`, ...):
unbind them in its settings or use the fallbacks. Everywhere else use the
fallback chord listed second (`Alt+1..9`, `F6`, `Alt+M`, ...). The Home screen always shows the chord that
works in your terminal.

On macOS, `Alt` is the Option key. In Terminal.app enable *Profiles → Keyboard →
Use Option as Meta key*; in iTerm2 set *Left Option key: Esc+*.

## macOS: Cmd keys

On macOS the common actions also answer to **Cmd**, placed in front of the
Ctrl/Alt chords below (which keep working with no setup):

| Cmd | Action | Cmd | Action |
|---|---|---|---|
| `Cmd+1..9` | go to window 1-9 | `Cmd+W` | close window, back to Home |
| `Cmd+Q` | quit and stop every task | `Cmd+N` | new sketch |
| `Cmd+O` | open | `Cmd+S` / `Cmd+Shift+S` | save / save as |
| `Cmd+R` | verify | `Cmd+U` | upload / run |
| `Cmd+F` | find | `Cmd+Z` / `Cmd+Shift+Z` | undo / redo |
| `Cmd+,` | preferences | `Cmd+Shift+P` | command palette |

A terminal passes Cmd on only if it speaks the kitty keyboard protocol (Ghostty,
kitty, WezTerm, iTerm2 with *Report keys using CSI u*) **and** doesn't use the
key itself. Most terminals keep Cmd+Q, Cmd+W and Cmd+1..9 for their own
windows and tabs. The Home screen shows `Cmd+…` labels only when the terminal
reports enhanced keys; otherwise it shows the Ctrl chords.

To let lowlvl-cli have them, unbind them in the terminal:

```text
# Ghostty (~/.config/ghostty/config)
keybind = cmd+w=unbind
keybind = cmd+q=unbind
keybind = cmd+digit_1=unbind   # ... through cmd+digit_9

-- WezTerm (~/.wezterm.lua)
config.keys = { { key = "w", mods = "CMD", action = wezterm.action.DisableDefaultAssignment } }
```

In iTerm2, remove the shortcuts under *Settings → Keys → Key Bindings* and turn
on *Settings → Profiles → Keys → Report keys using CSI u*.

## Process cleanup

**Close Window** (`Ctrl+W`, `Cmd+W`) never closes Window 1 (Home); in any other
window it asks to save unsaved changes, releases that window's serial port,
stops its job, renumbers the other windows and returns to Home.

**Quit** (`Ctrl+Q`, `Cmd+Q`), a SIGTERM/SIGHUP, or closing the terminal stops
everything lowlvl-cli started: clangd, arduino-cli and the compilers or
uploaders it launched, and programs you ran from the IDE together with their
own child processes. Then it restores the terminal.

## Remapping

Add a `[keys]` table to `config.toml` (see [REFERENCE.md](REFERENCE.md#configtoml)).
Each entry replaces **all** default chords of that action:

```toml
[keys]
"build.verify" = ["f7", "ctrl+r"]
"tools.serial_monitor" = ["ctrl+alt+m"]
"window.focus.2" = ["alt+2"]
```

Chord syntax: modifiers `ctrl`, `alt`, `shift` joined with `+`, then a key:
a letter, digit or punctuation, `f1`..`f12`, `tab`, `enter`, `esc`, `space`,
`backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, `up`,
`down`, `left`, `right`. If any entry has an unknown action id, an invalid chord
or a conflict, lowlvl-cli reports it on start and uses the default keymap until
it is fixed.

## Global actions (defaults)

The table below is generated from the source code (`cargo test` fails if it
drifts).

<!-- BEGIN GENERATED: keymap -->

### Windows & navigation

| Action | Keys | Config id |
|---|---|---|
| Go to Window 1 | `Ctrl+1` / `Alt+1` | `window.focus.1` |
| Go to Window 2 | `Ctrl+2` / `Alt+2` | `window.focus.2` |
| Go to Window 3 | `Ctrl+3` / `Alt+3` | `window.focus.3` |
| Go to Window 4 | `Ctrl+4` / `Alt+4` | `window.focus.4` |
| Go to Window 5 | `Ctrl+5` / `Alt+5` | `window.focus.5` |
| Go to Window 6 | `Ctrl+6` / `Alt+6` | `window.focus.6` |
| Go to Window 7 | `Ctrl+7` / `Alt+7` | `window.focus.7` |
| Go to Window 8 | `Ctrl+8` / `Alt+8` | `window.focus.8` |
| Go to Window 9 | `Ctrl+9` / `Alt+9` | `window.focus.9` |
| Next Window | `Ctrl+Tab` / `F6` / `Alt+Right` | `window.next` |
| Previous Window | `Ctrl+Shift+Tab` / `Shift+F6` / `Alt+Left` | `window.prev` |
| Close Window | `Ctrl+W` | `window.close` |
| Command Palette | `Ctrl+Shift+P` / `F1` | `palette.open` |

### File

| Action | Keys | Config id |
|---|---|---|
| New Sketch / File | `Ctrl+N` | `file.new` |
| New C/C++ Project | palette (`F1`) | `file.new_project` |
| New Single C/C++ File | palette (`F1`) | `file.new_file` |
| Import platformio.ini | palette (`F1`) | `file.import_pio` |
| New Cloud Sketch | `Ctrl+Alt+N` | `file.new_cloud` |
| Built-In Examples | palette (`F1`) | `file.examples` |
| Open… | `Ctrl+O` | `file.open` |
| Save | `Ctrl+S` | `file.save` |
| Save As… | `Ctrl+Shift+S` / `Alt+Shift+S` | `file.save_as` |
| Archive Sketch (.zip) | palette (`F1`) | `file.archive` |
| Show Sketch Folder | `Ctrl+Alt+K` | `file.show_folder` |
| Cycle CPU / RAM telemetry (bar, numbers, off) | palette (`F1`) | `app.telemetry` |
| Preferences | `Ctrl+,` / `F10` | `app.preferences` |
| Quit | `Ctrl+Q` | `app.quit` |

### Editor

| Action | Keys | Config id |
|---|---|---|
| Undo | `Ctrl+Z` | `edit.undo` |
| Redo | `Ctrl+Y` / `Ctrl+Shift+Z` | `edit.redo` |
| Find | `Ctrl+F` | `edit.find` |
| Find and Replace | `Ctrl+H` | `edit.replace` |
| Auto Format | `Ctrl+T` | `edit.format` |
| Open in $EDITOR | palette (`F1`) | `edit.external` |
| Toggle Comment | `Ctrl+/` / `Alt+/` | `edit.toggle_comment` |
| Go to Line | `Ctrl+G` | `edit.goto_line` |
| Trigger Completion | `Ctrl+Space` / `Alt+Space` | `edit.complete` |
| Go to Definition | `F12` | `edit.goto_definition` |
| Show Hover Info | `F2` | `edit.hover` |

### Build, upload & debug

| Action | Keys | Config id |
|---|---|---|
| Verify / Compile | `Ctrl+R` / `F5` | `build.verify` |
| Upload / Run | `Ctrl+U` / `F9` | `build.upload` |
| Upload Using Programmer | `Ctrl+Shift+U` / `Alt+U` | `build.upload_programmer` |
| Export Compiled Binary | `Ctrl+Alt+S` | `build.export_binary` |
| Burn Bootloader | palette (`F1`) | `build.burn_bootloader` |
| Cancel Running Job | `Ctrl+.` / `Alt+.` | `build.cancel` |
| Start Debugger | palette (`F1`) | `build.debug` |

### Tools

| Action | Keys | Config id |
|---|---|---|
| Serial Monitor | `Ctrl+Shift+M` / `Alt+M` | `tools.serial_monitor` |
| Serial Plotter | `Ctrl+Shift+L` / `Alt+L` | `tools.serial_plotter` |
| Library Manager | `Ctrl+Shift+I` / `Alt+I` | `tools.library_manager` |
| Boards Manager | `Ctrl+Shift+B` / `Alt+B` | `tools.boards_manager` |
| Select Board & Port | `Alt+P` | `tools.select_board` |
| Select Port | palette (`F1`) | `tools.select_port` |
| Get Board Info | palette (`F1`) | `tools.board_info` |
| Reload Board Data | palette (`F1`) | `tools.reload_boards` |
| Firmware Memory Inspector | palette (`F1`) | `tools.memory_inspector` |
| Static Code Check | palette (`F1`) | `tools.code_check` |
| Run Tests | palette (`F1`) | `tools.run_tests` |
| Environment Doctor | palette (`F1`) | `tools.doctor` |
| Theme Picker | palette (`F1`) | `tools.theme_picker` |
| Theme Creator / Duplicator | palette (`F1`) | `tools.theme_creator` |
| Download Theme | palette (`F1`) | `tools.theme_download` |

### Problems

| Action | Keys | Config id |
|---|---|---|
| Next Problem | `F8` | `diag.next` |
| Previous Problem | `Shift+F8` | `diag.prev` |
| Toggle Problems Drawer | `Ctrl+J` / `Alt+D` | `diag.toggle_drawer` |

### Help

| Action | Keys | Config id |
|---|---|---|
| Support / Save local bug report | palette (`F1`) | `support.bug_report` |
| Keyboard Shortcuts | `Ctrl+Shift+K` / `Alt+K` | `help.keys` |
| Arduino & C/C++ Reference | `Ctrl+Shift+F` / `Alt+R` | `help.reference` |
| About / License | palette (`F1`) | `help.about` |
| Check for Updates | palette (`F1`) | `help.check_updates` |

<!-- END GENERATED: keymap -->

## Keys inside windows

| Where | Keys |
|---|---|
| Home, update banner | `U` update lowlvl-cli now (verified) · `S` skip this version · `Esc` later (the `⬆` badge stays) |
| Preferences | `↑` / `↓` move in the active pane · `→` settings · `←` categories · `Enter` / `Space` or click to activate · `/` search |
| Board update recovery | `R` accept the Rosetta license, install and retry on Apple Silicon · `Esc` cancel · `Enter` open a saved failure log |
| Board update prompt | `←` / `→` / `Tab` choose · `Enter` confirm · `Y` Yes · `N` / `Esc` No |
| Editor | `Ctrl+A` select all · `Ctrl+C` / `Ctrl+X` / `Ctrl+V` copy, cut, paste · `Shift+arrows` select · `Ctrl+arrows` move by word · `Tab` / `Shift+Tab` indent / outdent · `Home` / `End` · `PgUp` / `PgDn` |
| Find / Replace | `Enter` next · `Shift+Enter` previous · `Alt+C` match case · `Tab` switch field · `Enter` replace · `Alt+A` replace all · `Esc` close |
| Problems drawer | type to filter · `Enter` jump to location · `Ctrl+J` focus · `Esc` close |
| Serial Monitor | `Enter` send · `↑` / `↓` recall sent commands · `F3` baud rate · `F4` line ending · `Ctrl+E` timestamps · `Ctrl+X` hex view · `Ctrl+D` log to file · `Ctrl+K` disconnect / reconnect · `Ctrl+L` clear · `PgUp` / `PgDn`, `Shift+↑` / `Shift+↓` scroll |
| Serial Plotter | `Space` pause / resume · `+` / `-` zoom the time window · `F3` baud rate · `Ctrl+K` disconnect / reconnect · `Ctrl+L` clear |
| Memory Inspector | `Tab` sections / symbols · `↑` / `↓` / `PgUp` / `PgDn` · type to filter symbols · `Esc` clear filter |
| Library / Boards Manager | type to search · `Enter` search or install · `Alt+H` insert `#include` (libraries) |
| Theme Picker | `↑` / `↓` or `j` / `k` live preview · `Enter` apply · `Esc` cancel (first run: Terminal Native) · `c` duplicate / edit · `d` download |
| Theme Creator | `Enter` edit a color · `Ctrl+S` save · `Esc` cancel |
| Dialogs | `y` / `n` answer · `Enter` OK · `Esc` cancel |
