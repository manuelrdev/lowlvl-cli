# Terminal screenshots

Run `npm ci`, `npx playwright install chromium` and `python3 scripts/capture-studio.py`
from the repository root. Rust renders 152 × 42 Ratatui frames. Chromium draws each
cell at a fixed position on a 2× grid and writes identical PNGs here and under
`website/assets/screenshots/`. Run `python3 scripts/build-wiki.py` afterwards.

The scenes use sample projects, diagnostics, package inputs, tool versions,
download progress, CPU and RAM readings and serial samples. The comparison
charts use the separate reviewed benchmark catalog.
