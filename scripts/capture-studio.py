# SPDX-License-Identifier: Apache-2.0
"""Export Ratatui TestBackend cells at two device pixels per CSS pixel."""
import html
import os
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
WIDTH = 152
HEIGHT = 42


def color(s, fallback):
    if s.startswith("Rgb"):
        return "#" + bytes(map(int, re.findall(r"\d+", s))).hex()
    return fallback


def svg(frame):
    cells = [row.split("\t", 3) for row in frame.read_text().splitlines()]
    assert len(cells) == WIDTH * HEIGHT
    out = ['<svg xmlns="http://www.w3.org/2000/svg" width="3080" height="1552" '
           'viewBox="0 0 1540 776" font-family="Menlo,DejaVu Sans Mono,monospace" '
           'font-size="16" xml:space="preserve">',
           '<rect width="100%" height="100%" fill="#0f172a"/>']
    for y in range(HEIGHT):
        row = cells[y * WIDTH:(y + 1) * WIDTH]
        # Keep all column positions while redacting machine-specific roots.
        line = "".join(c[3] for c in row)
        for m in re.finditer(r"(?:/private)?/(?:var/folders|tmp|Users|home)/.*?/(?:\.tmp[^/ │]+|tasks-capture)", line):
            for cell, ch in zip(row[m.start():m.end()], "$LOWLVL_HOME".rjust(len(m[0]))):
                cell[3] = ch
        for bg in (True, False):
            start = 0
            while start < WIDTH:
                end = start + 1
                attr = slice(1, 2) if bg else slice(0, 3)
                while end < WIDTH and row[end][attr] == row[start][attr]:
                    end += 1
                fg, back, bold, _ = row[start]
                x, top, size = 10 + start * 10, 10 + y * 18, (end - start) * 10
                if bg:
                    out.append(f'<rect x="{x}" y="{top}" width="{size}" height="18" fill="{color(back, "#0f172a")}"/>')
                else:
                    text = "".join(c[3] for c in row[start:end])
                    if text.strip():
                        weight = ' font-weight="bold"' if bold == "1" else ""
                        out.append(f'<text x="{x}" y="{top+14}" fill="{color(fg, "#e2e8f0")}"{weight} textLength="{size}" lengthAdjust="spacingAndGlyphs">{html.escape(text)}</text>')
                start = end
    result = "\n".join(out + ["</svg>", ""])
    assert not re.search(r"/(Users|var/folders|tmp|home)/", result)
    for folder in ("docs/assets", "website/assets/screenshots"):
        (ROOT / folder / (frame.name + ".svg")).write_text(result, encoding="utf8")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["cargo", "test", "-p", "lowlvl-tui", "capture_studio", "--", "--ignored"],
                       env=dict(os.environ, LOWLVL_CAPTURE_DIR=tmp, LOWLVL_COLORS="truecolor"),
                       cwd=ROOT, check=True)
        for frame in Path(tmp).iterdir():
            svg(frame)
