# Community themes

Themes in this folder can be downloaded from inside lowlvl-cli without leaving
the terminal: **Command Palette (`F1`) → Download Theme**, then type the theme
name (for example `tokyo night`) or paste any `https://` URL to a theme file.
Downloaded themes are saved to your themes folder and appear in the Theme
Picker immediately.

| Theme | Colors | Description |
|---|---|---|
| Amber CRT | 256 | Retro amber phosphor monitor: one hue, meaning carried by brightness and bold. |
| Everforest Dark | truecolor | Soft green forest tones that are easy on the eyes. |
| One Dark | truecolor | Balanced dark palette popular in code editors. |
| Paper Light | truecolor | Warm off-white paper with ink-like syntax colors, for bright rooms. |
| Tokyo Night | truecolor | Cool night-city blues and purples. |

The nine built-in themes (Terminal Native, Lowlvl Dark, Arduino Classic Dark,
Gruvbox Dark, Catppuccin Mocha, Dracula, Nord, Solarized Light, High Contrast
Mono) ship inside the binary and are not repeated here.

## Submitting a theme

1. Make your theme in the app: **Theme Creator / Duplicator** starts from any
   existing theme with live preview, and saves to your themes folder.
2. Copy the file here. The file name must be the slugified theme name:
   `"My Cool Theme"` → `my-cool-theme.toml` (lowercase letters, digits and `-`).
3. Set `author` and `description` at the top of the file, and add an entry to [`index.toml`](index.toml) and the
   table above.
4. Run `cargo test -p lowlvl-core --test registry`. It checks that the theme:
   - is at most 64 KiB, valid TOML with `schema_version = 1`, and loads with
     **no warnings** (no unknown keys, every color valid);
   - does not reuse a built-in theme's name;
   - is listed in `index.toml` with the same name.
5. Open a pull request with a screenshot (Theme Picker preview is ideal).

Themes are **data only**: colors and bold/italic/underline/reverse flags. The
loader ignores nothing silently and executes nothing. See
[docs/THEMES.md](../docs/THEMES.md) for the full schema and every key.

Contributed themes are licensed under Apache-2.0, like the rest of the
repository.
