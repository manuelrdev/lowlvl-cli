---
title: Keybindings (macOS / Windows / Linux)
nav: Keybindings
description: Every important shortcut, why some keys have two versions, how to use Cmd on macOS, and how to change keys.
---
![Open Preferences for themes, diagnostics and updates. Press F to filter recent projects.](screenshots/home.png)

Arrows follow the tool grid. Esc closes a dialog or clears a filter first, then goes back one screen at a time. Home remembers your selection. Ctrl+W closes the tab.

## Section shortcuts

Ctrl+1 through Ctrl+8 switch workspaces. Esc goes back. Press Esc twice for Home. Fn usually stays in the keyboard firmware, so the terminal receives Option or Alt instead.

| Section | Actions in order | macOS | Windows / Linux |
|---|---|---|---|
| Code Studio | Tabs, close, new, open, examples | `Opt+1..9` `Opt+W` `Opt+N` `Opt+O` `Opt+E` | `Alt+1..9` `Alt+W` `Alt+N` `Alt+O` `Alt+E` |
| Code Studio | Split, alternate split, plotter, link, problems | `Opt+S` `Opt+F4` `Opt+P` `Opt+L` `Opt+F8` | `Alt+S` `Alt+F4` `Alt+P` `Alt+L` `Alt+F8` |
| Serial | Pause, clear, hex, timestamps, baud, decoder | `Opt+P` `Opt+C` `Opt+H` `Opt+T` `Opt+B` `Opt+D` | `Alt+P` `Alt+C` `Alt+H` `Alt+T` `Alt+B` `Alt+D` |
| Plotter | Pause, mode, grid, reset, cursor A, cursor B, detach | `Opt+P` `Opt+M` `Opt+G` `Opt+R` `Opt+A` `Opt+B` `Opt+D` | `Alt+P` `Alt+M` `Alt+G` `Alt+R` `Alt+A` `Alt+B` `Alt+D` |
| Packages | Install, remove, Student, Firmware, Pro Probe, filter | `Opt+I` `Opt+D` `Opt+1` `Opt+2` `Opt+3` `Opt+F` | `Alt+I` `Alt+D` `Alt+1` `Alt+2` `Alt+3` `Alt+F` |
| Preferences | Themes, doctor, update, plotter, search | `Opt+T` `Opt+D` `Opt+U` `Opt+P` `Opt+F` | `Alt+T` `Alt+D` `Alt+U` `Alt+P` `Alt+F` |

## Run a sketch

Open an example with Opt+E or Alt+E. Ctrl+R verifies and Ctrl+U uploads the current text without saving. Ctrl+S saves your own copy.

![Built-in Examples](screenshots/examples.png)

With several tabs, press Enter for the highlighted file or choose a number. Click × to close a tab. The adjacent tab takes focus. Closing the last tab opens a blank sketch.

![Select Tab to Compile / Upload](screenshots/run-picker.png)

## The short version

| Action | Keys |
|---|---|
| Command Palette (every action, searchable) | [[F1]] or [[Ctrl+Shift+P]] |
| Go to window 1–8 | [[Ctrl+1]]…[[Ctrl+8]] |
| Next / previous window | [[Ctrl+Tab]] / [[Ctrl+Shift+Tab]], or [[F6]] / [[Shift+F6]] |
| Close tab | [[Ctrl+W]] |
| New sketch / open / save | [[Ctrl+N]] / [[Ctrl+O]] / [[Ctrl+S]] |
| Verify (compile) | [[Ctrl+R]] or [[F5]] |
| Upload / Run | [[Ctrl+U]] or [[F9]] |
| Stop a running job | [[Ctrl+.]] or [[Alt+.]] |
| Next / previous problem | [[F8]] / [[Shift+F8]] |
| Serial Monitor / Plotter | [[Ctrl+Shift+M]] / [[Ctrl+Shift+L]], [[F1]] |
| Boards / Library & Package Manager | [[Ctrl+Shift+B]] / [[Ctrl+Shift+I]], or [[Alt+B]] / [[Alt+I]] |
| Select board & port | [[F1]] |
| Find / replace | [[Ctrl+F]] / [[Ctrl+H]] |
| Auto format | [[Ctrl+T]] |
| Preferences | [[Ctrl+,]] or [[F10]] |
| All shortcuts, inside the app | [[Ctrl+Shift+K]] or [[Alt+K]] |
| Quit | [[Ctrl+Q]] |

The **Keyboard Shortcuts** screen ([[Alt+K]]) shows the complete list, including any keys you changed. The full table is also in [`docs/KEYBINDINGS.md`](https://github.com/manuelrdev/lowlvl-cli/blob/main/docs/KEYBINDINGS.md).

## Why many keys have two versions

Terminals are old technology. Many of them can't send chords like [[Ctrl+1]], [[Ctrl+Tab]] or [[Ctrl+Shift+M]]: they arrive as a plain `1`, a `Tab`, or nothing. So most actions have a second key that works everywhere: [[F6]], [[Alt+M]] and so on.

Modern terminals (kitty, WezTerm, Ghostty, foot, recent Alacritty, iTerm2 with one setting) support an improved keyboard mode. lowlvl-cli turns it on automatically, and then the Arduino-IDE-style chords work too. The Home screen always shows the version that works in **your** terminal.

## Your system

::: tabs
@@ macOS
### Option is Alt

On a Mac, [[Alt]] is the **Option** key. For [[Alt]] shortcuts to work, the terminal must send Option as "Meta" instead of typing special characters like `¡` or `™`:

| Terminal | Setting |
|---|---|
| Terminal.app | *Settings → Profiles → Keyboard →* **Use Option as Meta key** |
| iTerm2 | *Settings → Profiles → Keys →* **Left Option key: Esc+** |
| Ghostty | add `macos-option-as-alt = true` to its config |
| WezTerm, kitty | work as-is |

If you can't change the terminal setting, lowlvl-cli still understands the special characters Option types. For example, Option+5 types `∞` in Terminal.app, and lowlvl-cli reads it as [[Opt+5]]. Letters such as `å` or `ç` are still typed as text in the editor and in search fields. To turn this off, set `macos_option_symbols = false` in `config.toml`.

On any system, pressing [[Esc]] and then a digit within one second also works as [[Alt]] + that digit, outside text fields.

### Ctrl works with zero setup

Every shortcut on this page uses [[Ctrl]], [[Alt]] or function keys, and they work on a Mac out of the box (with the Option setting above for [[Alt]]). You don't need to configure anything else.

### Cmd keys

lowlvl-cli also understands [[⌘]] **Cmd** for the everyday actions, *if the terminal passes Cmd on*: see [below](#macos-and-the-cmd-key).
@@ Windows
### Use Windows Terminal

Windows Terminal (the default on Windows 11) sends almost every chord, so the [[Ctrl]] shortcuts work. The old console window works too, with fewer colors.

### Chords Windows Terminal keeps

By default Windows Terminal uses a few chords for itself, so lowlvl-cli never sees them: [[Ctrl+Tab]], [[Ctrl+Shift+P]], [[Ctrl+Shift+F]], [[Ctrl+Shift+M]] and some others. Either use the second key ([[F6]], [[F1]], [[Alt+R]], [[Alt+M]]), or unbind them: open *Settings → Open JSON file* and add to `"actions"`:

```json title="settings.json"
{ "command": "unbound", "keys": "ctrl+shift+p" },
{ "command": "unbound", "keys": "ctrl+shift+m" },
{ "command": "unbound", "keys": "ctrl+tab" }
```
@@ Linux
### Which terminals send everything

kitty, WezTerm, Ghostty, foot and recent Alacritty support the improved keyboard mode, so every [[Ctrl]] chord works. GNOME Terminal, Konsole, xterm and the Linux console don't, so use the second key ([[F6]], [[Alt+M]], …). The Home screen shows which ones apply.

### Inside tmux or screen

tmux doesn't pass the improved keys through by default. The [[Alt]] and function-key versions always work. With tmux 3.5 or newer you can try `set -g extended-keys on` and `set -g extended-keys-format csi-u` in `~/.tmux.conf`.
:::

## macOS and the Cmd key

On macOS these actions also answer to **Cmd**:

| Cmd | Action | Cmd | Action |
|---|---|---|---|
| [[⌘+1]]…[[⌘+8]] | go to window 1–8 | [[⌘+W]] | close tab |
| [[⌘+Q]] | quit and stop every task | [[⌘+N]] | new sketch |
| [[⌘+O]] | open | [[⌘+S]] / [[⌘+Shift+S]] | save / save as |
| [[⌘+R]] | verify | [[⌘+U]] | upload / run |
| [[⌘+F]] | find | [[⌘+Z]] / [[⌘+Shift+Z]] | undo / redo |
| [[⌘+,]] | preferences | [[⌘+Shift+P]] | command palette |

> [!WARNING] ⌘Q closes the whole terminal?
> Most Mac terminals keep [[⌘+Q]], [[⌘+W]] and [[⌘+1]]…[[⌘+8]] for their own windows and tabs, so pressing them quits or closes the **terminal**, not lowlvl-cli. Use [[Ctrl+Q]] and [[Ctrl+W]], which always work, or tell your terminal to pass the Cmd keys on, as shown below. lowlvl-cli still stops every task it started if the terminal closes.

For Cmd to reach lowlvl-cli, the terminal must support the improved keyboard mode **and** not use the key itself. Unbind the keys you want:

::: tabs
@@ Ghostty
Add to `~/.config/ghostty/config`, then reload the config ([[⌘+Shift+,]]):

```text title="~/.config/ghostty/config"
keybind = cmd+w=unbind
keybind = cmd+q=unbind
keybind = cmd+r=unbind
keybind = cmd+digit_1=unbind
keybind = cmd+digit_2=unbind
keybind = cmd+digit_3=unbind
keybind = cmd+digit_4=unbind
keybind = cmd+digit_5=unbind
keybind = cmd+digit_6=unbind
keybind = cmd+digit_7=unbind
keybind = cmd+digit_8=unbind
keybind = cmd+digit_9=unbind
```
@@ iTerm2
1. *Settings → Profiles → Keys →* turn on **Report keys using CSI u**.
2. *Settings → Keys → Key Bindings*: click **+** for each of [[⌘+W]], [[⌘+R]] and [[⌘+1]]…[[⌘+8]], press the key, and set *Action* to **Ignore**. (iTerm2's own menu shortcuts like [[⌘+Q]] can be changed in macOS *System Settings → Keyboard → Keyboard Shortcuts → App Shortcuts*.)
3. Open a new iTerm2 tab.
@@ WezTerm
Add to `~/.wezterm.lua`:

```lua title="~/.wezterm.lua"
local wezterm = require("wezterm")
local config = wezterm.config_builder()
config.enable_kitty_keyboard = true

config.keys = {}
for _, key in ipairs({ "w", "q", "r", "1", "2", "3", "4", "5", "6", "7", "8", "9" }) do
  table.insert(config.keys, { key = key, mods = "CMD", action = wezterm.action.DisableDefaultAssignment })
end

return config
```
:::

Once it works, the Home screen and menus show the `Cmd+…` labels. Terminals without the improved keyboard mode (Terminal.app, for example) can't send Cmd at all; the [[Ctrl]] keys are the way there.

## Keys inside windows

| Where | Keys |
|---|---|
| Editor | [[Ctrl+A]] select all · [[Ctrl+C]] / [[Ctrl+X]] / [[Ctrl+V]] copy, cut, paste · [[Shift]]+arrows select · [[Ctrl]]+arrows move by word · [[Tab]] / [[Shift+Tab]] indent · [[Ctrl+/]] toggle comment · [[Ctrl+G]] go to line · [[Ctrl+Space]] complete · [[F12]] go to definition · [[F2]] hover info |
| Find / Replace | [[Enter]] next · [[Shift+Enter]] previous · [[Alt+C]] match case · [[Alt+A]] replace all · [[Esc]] close |
| Problems drawer | type to filter · [[Enter]] jump · [[Esc]] close · [[Ctrl+J]] toggle |
| Serial Monitor | [[Enter]] send · [[↑]] / [[↓]] earlier commands · [[F3]] baud · [[F4]] line ending · [[Ctrl+E]] timestamps · [[Ctrl+X]] hex · [[Ctrl+D]] log to file · [[Ctrl+K]] disconnect/reconnect · [[Ctrl+L]] clear |
| Serial Plotter | [[Space]] pause · [[+]] / [[-]] zoom time · [[F3]] baud · [[Alt+B]] baud or suggested rate · [[Alt+M]] Minimal / Advanced · [[Ctrl+L]] clear |
| Preferences | Preferences opens on the left. Use ↑ and ↓ to browse, → to enter settings and ← to return. Press Enter or Space, or click to change a value. Press / to search. |
| Board update prompt | [[Y]] update · [[N]] / [[Esc]] later |
| Dialogs | [[Y]] / [[N]] answer · [[Enter]] OK · [[Esc]] cancel |

## Changing keys

Add a `[keys]` table to `config/config.toml` in your Developer folder. Each entry replaces **all** default keys for that action:

```toml title="config/config.toml"
[keys]
"build.verify" = ["f7", "ctrl+r"]
"tools.serial_monitor" = ["ctrl+alt+m"]
"window.focus.2" = ["ctrl+2"]
```

Modifiers are `ctrl`, `alt`, `shift` and (macOS) `cmd`, joined with `+`, then a key: a letter, digit or punctuation, `f1`…`f12`, `tab`, `enter`, `esc`, `space`, `backspace`, `delete`, `home`, `end`, `pageup`, `pagedown` or an arrow (`up`, `down`, `left`, `right`). The action ids are listed on the Keyboard Shortcuts screen and in `docs/KEYBINDINGS.md`.

> [!NOTE]
> If an entry has a typo, an unknown action or two actions on the same key, lowlvl-cli tells you on start and uses the default keys until it's fixed. It never half-applies a broken keymap.

## Code Studio toolbar

```text
Tab / Shift+Tab    next / previous editor (2+ files)
Opt+S / Alt+S      split
Ctrl+S / Cmd+S     save
Ctrl+W / Cmd+W     close
Alt+R / Alt+H      RTOS/GDB / Hex/Mem/SVD
Home → F           All → Sketches → C/C++
```

![Code Studio toolbar](screenshots/studio.png)
