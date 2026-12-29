# Themes

lowlvl-cli ships fourteen themes, can download more from the
[community registry](../themes/), and loads your own from TOML files. Themes
are **data only**: colors and text attributes, nothing executable.

## Picking a theme

- **First run:** the Welcome screen lists every theme. `↑`/`↓` (or `j`/`k`)
  re-themes the whole UI instantly: a sample sketch with syntax highlighting,
  the error banner, borders, the status bar and a Braille plotter wave.
  `Enter` saves your choice, and `Esc` keeps **Terminal Native**.
- **Any time:** Command Palette (`F1`) → *Theme Picker*, or Home → Tools → *Theme Picker*.
  In the picker, `c` duplicates the highlighted theme into the Theme Creator and
  `d` downloads a theme.
- **One session only:** `lowlvl-cli --theme gruvbox-dark` (name or slug).
  `lowlvl-cli --list-themes` prints every available theme, and any theme file
  problems.

Built-in themes: **Terminal Native**, Lowlvl Dark, Arduino Classic Dark,
Gruvbox Dark, Catppuccin Mocha, Dracula, Nord, Solarized Light, High Contrast
Mono.

### Terminal Native

Terminal Native uses `reset` for backgrounds and only the 16 ANSI colors for
everything else. lowlvl-cli then looks exactly like your terminal's own color
scheme, including background images and transparency in Windows Terminal,
Alacritty, kitty or WezTerm. It's the default and works on every terminal.

### Color depth

lowlvl-cli detects how many colors your terminal supports from `COLORTERM`,
`TERM` and `WT_SESSION`. It then converts truecolor themes to the nearest
xterm-256 color, or the nearest of the 16 ANSI colors. Override detection with
`LOWLVL_COLORS=16`, `256` or `truecolor`. A theme's `min_colors` only documents
the depth it was designed for: it still loads on lesser terminals.

## Where theme files live

| OS | Folder |
|---|---|
| Linux, macOS | `~/.config/lowlvl-cli/themes/` (or `$XDG_CONFIG_HOME/lowlvl-cli/themes/`) |
| Windows | `%APPDATA%\lowlvl-cli\themes\` |

Every `*.toml` file there is loaded at startup. A user theme with the same name
as a built-in replaces it. A broken file is skipped, and a warning names the
file and the problem; the rest of the app is unaffected.

## Creating a theme

The easiest way is **Theme Creator / Duplicator** (palette → *Theme Creator*,
or `c` in the Theme Picker). It starts from any theme, lets you edit each color
with a live preview, and `Ctrl+S` saves it to your themes folder.

To write one by hand, create `~/.config/lowlvl-cli/themes/my-theme.toml`:

```toml
name = "My Theme"              # required, shown in the picker
author = "you"                 # optional
description = "Short summary"  # optional
schema_version = 1             # optional; must be 1 if present
min_colors = "truecolor"       # optional: "16", "256" or "truecolor"

[ui]
bg = "#1d2021"
fg = "#ebdbb2"
accent = "#fabd2f"
tab_active_fg = { color = "#fabd2f", bold = true }

[diagnostics]
error = { color = "#fb4934", bold = true }

[syntax]
comment = { color = "#928374", italic = true }

[plotter]
series = ["#fb4934", "#b8bb26", "#83a598", "#fabd2f"]
```

Any key you leave out falls back to the **Terminal Native** value, so a theme
can be as small as a few lines.

### Values

Every key holds a **color** or a **style table**.

| Color form | Example | Meaning |
|---|---|---|
| `"reset"` | `bg = "reset"` | the terminal's own default (keeps transparency) |
| ANSI name | `"red"`, `"bright_blue"` | one of the 16 colors from the user's terminal palette: `black red green yellow blue magenta cyan white`, each also as `bright_…` |
| 256-color index | `208` | xterm-256 palette entry (bare integer, 0–255) |
| Hex | `"#ff8800"` | 24-bit color (`#RRGGBB`) |

A style table can combine:

```toml
key = { color = "#ffffff", bg = "#b3263a", bold = true, italic = false, underline = false, reverse = false }
```

`fg` is accepted as an alias of `color`. For keys ending in `_bg`, `color` is
the background.

### Rules

- File size at most **64 KiB**. The file name must be a plain name ending in
  `.toml` (no paths, no hidden files).
- Unknown sections, keys or attributes produce a warning and are ignored.
- An invalid value (bad color, wrong type, `schema_version` other than 1)
  rejects the whole file, with an error naming the key.

### All keys

| Key | What it colors |
|---|---|
| `ui.bg` | window background |
| `ui.fg` | default text |
| `ui.border` | window borders |
| `ui.border_focused` | border of the focused panel |
| `ui.accent` | highlights, selected list items, links |
| `ui.muted` | hints and secondary text |
| `ui.tab_active_bg` / `ui.tab_active_fg` | the active window tab |
| `ui.tab_inactive_fg` | other window tabs |
| `ui.status_bg` / `ui.status_fg` | bottom status bar |
| `ui.selection_bg` | selected text and list rows |
| `ui.cursor_line_bg` | line under the cursor |
| `ui.line_number` / `ui.line_number_active` | gutter numbers, and the current line's number |
| `diagnostics.error` / `.warning` / `.info` | gutter marks, underlines and drawer entries |
| `diagnostics.banner_error_bg` / `.banner_error_fg` | bottom error banner |
| `diagnostics.banner_warning_bg` / `.banner_warning_fg` | bottom warning banner |
| `diagnostics.inline_text` | inline messages at the end of a line |
| `syntax.keyword` | `if`, `for`, `return`, `class`, ... |
| `syntax.type` | `int`, `uint8_t`, `String`, `bool`, ... |
| `syntax.function` | function names at call and definition sites |
| `syntax.string` | string and character literals |
| `syntax.number` | numeric literals |
| `syntax.comment` | comments |
| `syntax.preprocessor` | `#include`, `#define`, ... |
| `syntax.arduino_builtin` | `pinMode`, `digitalWrite`, `Serial`, `HIGH`, `LED_BUILTIN`, ... |
| `syntax.operator` | `+ - * / = == && ...` |
| `syntax.punctuation` | `( ) { } [ ] ; ,` |
| `syntax.identifier` | other names |
| `plotter.axis` / `plotter.label` | plotter axes and labels |
| `plotter.series` | **array** of colors for series 1, 2, 3, ... (repeats when there are more series than colors) |

## Colors across lowlvl

There are two color families, on purpose:

| Where | Accent | Second accent | Defined in |
|---|---|---|---|
| Website and wiki pages, dark | teal `#2ec4b6` | `#5ee0d3` | `website/assets/style.css`, `website/wiki/assets/wiki.css` |
| Website and wiki pages, light | teal `#0b7a70` | `#085e56` | the same files |
| lowlvl-cli, lowlvl-desktop, lowlvl-sim and the browser playground | sky blue `#38bdf8` | amber `#f59e0b` | `lowlvl-dark.toml`, or the theme you choose |

Text on a solid teal button uses `--on-accent`: dark in dark mode, white in
light mode.

`python3 scripts/check-contrast.py` measures the contrast of all these colors
(WCAG 2.1 AA: 4.5:1 for text, 3:1 for line numbers and the focused border). The
website, the wiki, Lowlvl Dark and High Contrast Mono must pass. The other
built-in themes keep the colors of the palettes they are based on, and the
script only reports their low values. If you need strong contrast, choose
**High Contrast Mono**.

## Downloading themes

Palette → **Download Theme** (or `d` in the Theme Picker), then type either:

- a **registry name** such as `tokyo night`. It's turned into
  `tokyo-night.toml` and fetched from this repository's
  [`themes/`](../themes/) folder;
- or a full **`https://` URL** to a `.toml` file (a GitHub raw link, a gist, ...).

The download uses HTTPS only (rustls), is capped at 64 KiB, must be UTF-8, and is
validated as a theme before anything is saved. The file is stored under a
sanitized name in your themes folder and appears in the picker immediately.
Plain `http://` and other schemes are refused.

## Sharing a theme

Open a pull request that adds your file to [`themes/`](../themes/). The
[registry README](../themes/README.md) lists the checks.
`cargo test -p lowlvl-core --test registry` runs them locally. The website's
theme preview and `website/assets/themes.json` are generated from the same
files.
