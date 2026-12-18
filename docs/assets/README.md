# Screenshots and demo

| File | How it's made |
|---|---|
| `theme-picker.svg`, `home.svg`, `doctor.svg`, `editor-error.svg` | `scripts/capture-svg.py`: the real binary in a pseudo-terminal, rendered to SVG. Each scene runs from a Developer folder under a temporary HOME whose `bin/` holds stand-ins for the tools the installer puts there (arduino-cli, arduino-fwuploader, clang-format, clang-tidy; they only answer the version query). Update checks are answered from a seeded cache, so nothing goes online |
| `plotter.svg`, `progress.svg` | The snapshot example renders the real application with sample serial data and a simulated board download. |
| CPU and RAM | Static sample readings for illustration when process data is unavailable. These are not benchmarks. |
| `demo.gif`, `*.png` | `demo.tape` with [VHS](https://github.com/charmbracelet/vhs) |

The README uses the SVGs. They're small, sharp at any zoom, and render on
GitHub without extra tools.

## SVG capture (macOS / Linux, no extra tools besides Python)

```sh
cargo build --release
python3 -m venv .venv && .venv/bin/pip install pyte
.venv/bin/python scripts/capture-svg.py --bin target/release/lowlvl-cli --out docs/assets
```

The script starts `lowlvl-cli` at 152×42 with a temporary config folder, sends
key presses, and converts the emulated screen (colors, bold, italic) to SVG.
The capture script drives Home, Doctor and a C++ compile error through the
terminal. It renders the other two scenes with the snapshot example. The
website copies live in `website/assets/screenshots/`.

## VHS (animated GIF and PNG stills)

```sh
brew install vhs            # or: go install github.com/charmbracelet/vhs@latest
vhs docs/assets/demo.tape
```

`demo.tape` covers the first-run theme picker, Home, the editor with the error
banner, the Boards and Library Managers, and the Serial Plotter. It needs
`arduino-cli` with the `arduino:avr` core. See the comments at the top of the
tape for the optional board.

## Manual capture (Windows, or any terminal)

1. Make the terminal 152×42 and set a monospace font with Braille glyphs
   (Cascadia Mono, JetBrains Mono).
2. Run with a temporary config folder so the first-run picker appears:
   `LOWLVL_CONFIG_DIR=/tmp/lowlvl-shot lowlvl-cli` (PowerShell:
   `$env:LOWLVL_CONFIG_DIR="$env:TEMP\lowlvl-shot"; lowlvl-cli`).
3. Windows Terminal: *Settings → Actions → Export text* gives plain text.
   For images, use the Snipping Tool (`Win+Shift+S`). On macOS, use
   `Cmd+Shift+4`, then `Space` to capture the window.
