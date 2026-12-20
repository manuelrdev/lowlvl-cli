---
title: Themes & Live Preview
nav: Themes & Live Preview
description: Pick a theme with a live preview, make your own in a few lines of TOML, and download more.
---
## Picking a theme

The first time you start lowlvl-cli, the Welcome screen lists every theme. As you move with [[↑]] / [[↓]] (or [[j]] / [[k]]), the **whole screen re-colors instantly**: a sample sketch with syntax colors, an error banner, borders, the status bar and a plotter wave. [[Enter]] keeps the highlighted theme; [[Esc]] keeps **Terminal Native**.

Open Live Theme Picker from Preferences → Appearance or F1. Tab switches to Customize. Edit bg, accent and accent2 with #RRGGBB values. Enter saves themes/custom.toml and applies it. Esc restores the previous theme.

![Theme picker with live code, errors and plot](screenshots/theme-picker.png)

For one session only, start with `lowlvl-cli --theme gruvbox-dark`. `lowlvl-cli --list-themes` lists all of them.

> [!TIP]
> You can try every built-in theme in the [browser studio](site:#playground) without installing anything.

## Built-in themes

| Theme | Style |
|---|---|
| **Terminal Native** | uses your terminal's own colors and background (the default) |
| Lowlvl Dark | dark, teal accents |
| Arduino Classic Dark | inspired by the Arduino IDE's dark look |
| Gruvbox Dark | warm, retro |
| Catppuccin Mocha | soft pastels |
| Dracula | purple and pink |
| Nord | cool blues |
| Solarized Light | light, low contrast |
| High Contrast Mono | black and white, for accessibility and projectors |

```text
Cyberpunk Neon    Ocean Waves    Crimson Ember
Emerald Matrix    Sunset Vapor
```

More are a download away (see below): Amber CRT, Everforest Dark, One Dark, Paper Light, Tokyo Night and anything others share.

### Why Terminal Native is the default

Terminal Native only uses your terminal's 16 standard colors and its own background. lowlvl-cli then looks like the rest of your terminal, including transparency and background images, and works on every terminal, even very basic ones.

### Colors on older terminals

Presets use true color by default. For older terminals set LOWLVL_COLORS to 256 or 16, or select Terminal Native.

## Making your own

### With the Theme Creator

Command Palette → **Theme Creator / Duplicator**, or [[c]] in the Theme Picker. Start from any theme, select a color, press [[Enter]] to change it and watch the preview update. [[Ctrl+S]] saves it to your themes folder, and it appears in the picker right away.

### By hand

A theme is a small text file. Create `themes/my-theme.toml` in your [Developer folder](wiki:installation/developer-folder):

```toml title="themes/my-theme.toml"
name = "My Theme"
author = "you"
schema_version = 1

[ui]
bg = "#1d2021"
fg = "#ebdbb2"
accent = "#fabd2f"
tab_active_fg = { color = "#fabd2f", bold = true }

[syntax]
keyword = "#fb4934"
string = "#b8bb26"
comment = { color = "#928374", italic = true }
arduino_builtin = "#8ec07c"

[diagnostics]
error = { color = "#fb4934", bold = true }
banner_error_bg = "#cc241d"

[plotter]
series = ["#fb4934", "#b8bb26", "#83a598", "#fabd2f"]
```

Anything you leave out is taken from Terminal Native, so a theme can be just a few lines.

**Colors** can be written as:

| Form | Example | Meaning |
|---|---|---|
| hex | `"#ff8800"` | an exact color |
| color name | `"red"`, `"bright_blue"` | one of your terminal's 16 colors |
| number | `208` | an entry of the 256-color palette |
| `"reset"` | `bg = "reset"` | the terminal's own default (keeps transparency) |

A **style** adds text attributes: `{ color = "#ffffff", bg = "#b3263a", bold = true, italic = true, underline = true }`.

The main keys:

| Section | Keys |
|---|---|
| `[ui]` | `bg`, `fg`, `accent`, `muted`, `border`, `border_focused`, `selection_bg`, `cursor_line_bg`, `line_number`, `line_number_active`, `status_bg`, `status_fg`, `tab_active_bg`, `tab_active_fg`, `tab_inactive_fg` |
| `[syntax]` | `keyword`, `type`, `function`, `string`, `number`, `comment`, `preprocessor`, `arduino_builtin`, `operator`, `punctuation`, `identifier` |
| `[diagnostics]` | `error`, `warning`, `info`, `banner_error_bg`, `banner_error_fg`, `banner_warning_bg`, `banner_warning_fg`, `inline_text` |
| `[plotter]` | `axis`, `label`, `series` (a list of colors) |

The complete reference is [`docs/THEMES.md`](https://github.com/manuelrdev/lowlvl-cli/blob/main/docs/THEMES.md).

> [!NOTE] Themes are only colors
> A theme file can't run anything. It's limited to 64 KB, and a broken file is skipped with a message naming the problem, so a bad theme can never stop lowlvl-cli from starting.

## Downloading themes

Command Palette → **Download Theme** (or [[d]] in the Theme Picker), then type:

- a name from the community collection, like `tokyo night`, or
- a full `https://` link to a `.toml` file, such as a GitHub raw link or a gist.

The file is checked as a theme before it's saved, and appears in the picker immediately. Only HTTPS links are accepted.

## Sharing a theme

Themes in the community collection live in the repository's [`themes/`](https://github.com/manuelrdev/lowlvl-cli/tree/main/themes) folder. Open a pull request that adds your file; the folder's README lists the checks it must pass. Once merged, everyone can download it by name, and it shows up in the website's theme list.
