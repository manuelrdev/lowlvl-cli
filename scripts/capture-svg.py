#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Capture lowlvl-cli screens as SVG (the fallback for docs/assets/demo.tape).

    python3 -m venv .venv && .venv/bin/pip install pyte
    .venv/bin/python scripts/capture-svg.py --bin target/release/lowlvl-cli --out docs/assets

Runs the real binary in a pseudo-terminal (macOS/Linux), drives it with key
presses, reads the screen through the `pyte` terminal emulator and writes one
SVG per scene. No network access; config and projects live in a temp folder.

So the pictures show a machine set up by the installer rather than a bare CI
box, every scene runs from a Developer folder (`~/Developer/lowlvl-cli` under a
temporary HOME), the capture answers the terminal's keyboard-enhancement query
the way kitty, WezTerm, foot and Ghostty do, and that folder's `bin/` holds
small stand-ins for the tools the installer puts there (arduino-cli,
arduino-fwuploader, clang-format, clang-tidy). They only answer the version
query, with the versions the installer pins. Host compilers and clangd are
whatever this machine has, and the doctor scene checks them for real.
"""
import argparse
import fcntl
import html
import json
import subprocess
import os
import re
import pathlib
import pty
import select
import shutil
import signal
import struct
import tempfile
import termios
import time

import pyte

COLS, ROWS = 152, 42
CELL_W, CELL_H = 8.4, 18
FONT = "'Cascadia Mono','JetBrains Mono','SF Mono',Menlo,'DejaVu Sans Mono',Consolas,monospace"
# Palette used for ANSI colors and the terminal's default colors (Terminal Native).
DEFAULT_FG, DEFAULT_BG = "#d0d4dc", "#16181d"
ANSI = {
    "black": "#1d1f24", "red": "#e06c75", "green": "#98c379", "brown": "#e5c07b",
    "yellow": "#e5c07b", "blue": "#61afef", "magenta": "#c678dd", "cyan": "#56b6c2",
    "white": "#c8ccd4", "brightblack": "#5c6370", "brightred": "#ff7b86",
    "brightgreen": "#b5e890", "brightbrown": "#ffd68a", "brightyellow": "#ffd68a",
    "brightblue": "#7cc4ff", "brightmagenta": "#de95f0", "brightcyan": "#7fd8e2",
    "brightwhite": "#ffffff",
}

ESC = "\x1b"
DOWN, ENTER = f"{ESC}[B", "\r"
F5 = f"{ESC}[15~"
F10 = f"{ESC}[21~"
ALT_2 = f"{ESC}2"


def color(value: str, default: str) -> str:
    if value in ("default", "", None):
        return default
    if value in ANSI:
        return ANSI[value]
    v = value.lower()
    if len(v) == 6 and all(c in "0123456789abcdef" for c in v):
        return "#" + v
    return default


class Term:
    def __init__(self, binary, args, env):
        self.screen = pyte.Screen(COLS, ROWS)
        self.stream = pyte.ByteStream(self.screen)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            # Render true color in the isolated capture terminal even in monochrome CI.
            os.environ.pop("NO_COLOR", None)
            os.environ.update(env)
            os.execv(binary, [binary, *args])
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            r, _, _ = select.select([self.fd], [], [], 0.05)
            if not r:
                continue
            try:
                data = os.read(self.fd, 65536)
            except OSError:
                return
            if not data:
                return
            self.stream.feed(data)
            if b"\x1b[?u" in data:  # keyboard-enhancement query: answer like kitty
                os.write(self.fd, b"\x1b[?1u")
            if b"\x1b[6n" in data:  # cursor position query
                os.write(self.fd, b"\x1b[1;1R")
            if b"\x1b[c" in data:  # device attributes query
                os.write(self.fd, b"\x1b[?62;c")

    def keys(self, text, wait=0.5):
        os.write(self.fd, text.encode())
        self.pump(wait)

    def close(self):
        # lowlvl-cli handles SIGTERM by stopping its tasks and restoring the
        # terminal, which writes to the pty: keep reading until it has exited.
        try:
            os.kill(self.pid, signal.SIGTERM)
            end = time.time() + 5
            while time.time() < end:
                if os.waitpid(self.pid, os.WNOHANG) != (0, 0):
                    break
                self.pump(0.1)
            else:
                os.kill(self.pid, signal.SIGKILL)
                os.waitpid(self.pid, 0)
        except (ProcessLookupError, ChildProcessError):
            pass
        os.close(self.fd)

    def svg(self, title):
        w, h = COLS * CELL_W, ROWS * CELL_H
        out = [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w + 24:.0f} {h + 52:.0f}" '
            f'font-family="{FONT}" font-size="14" role="img" aria-label="{html.escape(title)}">',
            f"<title>{html.escape(title)}</title>",
            f'<rect width="100%" height="100%" rx="10" fill="{DEFAULT_BG}"/>',
            '<circle cx="20" cy="16" r="6" fill="#ff5f57"/><circle cx="40" cy="16" r="6" fill="#febc2e"/>'
            '<circle cx="60" cy="16" r="6" fill="#28c840"/>',
            '<g transform="translate(12 36)">',
        ]
        texts = []
        for y in range(ROWS):
            row = self.screen.buffer[y]
            x = 0
            while x < COLS:
                ch = row[x]
                fg = color(ch.fg, DEFAULT_FG)
                bg = color(ch.bg, DEFAULT_BG)
                if ch.reverse:
                    fg, bg = bg, fg
                key = (fg, bg, ch.bold, ch.italics, ch.underscore)
                start, run = x, []
                while x < COLS:
                    c = row[x]
                    cf, cb = color(c.fg, DEFAULT_FG), color(c.bg, DEFAULT_BG)
                    if c.reverse:
                        cf, cb = cb, cf
                    if (cf, cb, c.bold, c.italics, c.underscore) != key:
                        break
                    run.append(c.data or " ")
                    x += 1
                if bg != DEFAULT_BG:
                    out.append(
                        f'<rect x="{start * CELL_W:.1f}" y="{y * CELL_H:.1f}" width="{len(run) * CELL_W:.1f}" '
                        f'height="{CELL_H}" fill="{bg}"/>'
                    )
                text = "".join(run)
                if text.strip():
                    attrs = f'fill="{fg}"'
                    if key[2]:
                        attrs += ' font-weight="bold"'
                    if key[3]:
                        attrs += ' font-style="italic"'
                    if key[4]:
                        attrs += ' text-decoration="underline"'
                    texts.append(
                        f'<text x="{start * CELL_W:.1f}" y="{y * CELL_H + 13.5:.1f}" {attrs} '
                        f'textLength="{len(run) * CELL_W:.1f}" lengthAdjust="spacingAndGlyphs" '
                        f'xml:space="preserve">{html.escape(text)}</text>'
                    )
        out.extend(texts)
        out.append("</g></svg>")
        return "\n".join(out) + "\n"


# Stand-ins for the tools the installer puts in <root>/bin: version answers only.
STUBS = {
    "arduino-cli": (
        'case "$1" in\n'
        '  version) echo "arduino-cli  Version: 1.6.1 Commit: docs Date: 2026-01-01" ;;\n'
        '  board) echo \'{"detected_ports":[]}\' ;;\n'
        '  core) echo \'{"platforms":[]}\' ;;\n'
        "  *) exit 0 ;;\n"
        "esac\n"
    ),
    "arduino-fwuploader": 'echo "arduino-fwuploader  Version: 2.4.1 Commit: docs Date: 2026-01-01"\n',
    "clang-format": 'echo "clang-format version 23.1.8"\n',
    "clang-tidy": 'printf "LLVM (http://llvm.org/):\\n  LLVM version 23.1.7\\n"\n',
}


def developer_folder(home: pathlib.Path) -> pathlib.Path:
    """A Developer folder as the installer lays it out, with stand-in tools."""
    root = home / "Developer" / "lowlvl-cli"
    for d in ("bin", "config", "themes", "arduino-data", "sketches", "logs"):
        (root / d).mkdir(parents=True, exist_ok=True)
    for name, body in STUBS.items():
        stub = root / "bin" / name
        stub.write_text("#!/bin/sh\n" + body, encoding="utf-8")
        stub.chmod(0o755)
    records = []
    for name in STUBS:
        records.extend((f"[dependencies.{name}]", f'files = ["bin/{name}"]'))
    (root / "config" / "installed-manifest.toml").write_text(
        "\n".join(records) + "\n", encoding="utf-8"
    )
    return root


def config(dir_: pathlib.Path, theme: str, first_run_done: bool, version: str):
    dir_.mkdir(parents=True, exist_ok=True)
    # Update checks stay at their defaults (on), but a fresh cached answer
    # ("latest is this version") means nothing contacts GitHub and no banner shows.
    (dir_ / "cache").mkdir(exist_ok=True)
    (dir_ / "cache" / "update-check.json").write_text(json.dumps({
        "last_update_check": int(time.time()),
        "etag": "",
        "body": json.dumps({"tag_name": f"v{version}", "body": "", "assets": []}),
    }), encoding="utf-8")
    (dir_ / "config.toml").write_text(
        "schema_version = 1\n"
        f"first_run_completed = {'true' if first_run_done else 'false'}\n"
        f'theme = "{theme}"\n'
        "[diagnostics]\nstyles = [\"banner\", \"inline\"]\nlsp = \"off\"\n"
        "[updates]\n",
        encoding="utf-8",
    )


BROKEN_CPP = """#include <cstdio>

// Blink-style state machine, compiled and run on this computer.
static int ledState = 0;

int toggle(int pin) {
    ledState = !ledState;
    std::printf("pin %d -> %s\\n", pin, ledState ? "HIGH" : "LOW");
    return ledState
}

int main() {
    for (int i = 0; i < 4; ++i) {
        toggle(13);
    }
    return 0;
}
"""


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--website-out", default="website/assets/screenshots")
    args = ap.parse_args()
    binary = str(pathlib.Path(args.bin).resolve())
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    version = subprocess.run([binary, "--version"], capture_output=True, text=True,
                             check=True).stdout.split()[1]
    # Short path: it appears in compiler messages on screen.
    tmp = pathlib.Path(tempfile.mkdtemp(prefix="ll-", dir="/tmp" if os.path.isdir("/tmp") else None))
    base_env = {"TERM": "xterm-256color", "COLORTERM": "truecolor",
                "LINES": str(ROWS), "COLUMNS": str(COLS)}
    # Only system folders on PATH, so nothing from this machine's own installs
    # (Homebrew, an earlier lowlvl-cli) shows up; the Developer folder's bin/ is
    # found through LOWLVL_HOME, as after a real install.
    system_path = "/usr/bin:/bin:/usr/sbin:/sbin"

    def scene(name, title, cfg_theme, first_run_done, steps, argv=(), wait=1.5, program=None):
        print(f"capturing {name}...", flush=True)
        home = tmp / f"home-{name}"
        root = developer_folder(home)
        config(root / "config", cfg_theme, first_run_done, version)
        env = {**base_env, "HOME": str(home), "LOWLVL_HOME": str(root),
               "PATH": f"{root / 'bin'}:{system_path}"}
        t = Term(program or binary, list(argv), env)
        t.pump(wait)
        for keys, wait in steps:
            t.keys(keys, wait)
        # Snapshot examples and restricted hosts may lack process statistics.
        # Keep illustrative readings entirely outside the shipping executable.
        top = t.screen.display[0]
        if "CPU [░░░░░] –%" in top:
            sample = " CPU [█░░░░] 1.2%  RAM [██░░░] 18.4 MB "
            start = top.index(" CPU [")
            label = top[:start].rstrip()
            hint = re.search(r"(?:Cmd|Ctrl)\+1\.\.5.*$", label)
            prefix = (hint.group() + "  ") if hint else ""
            col = COLS - len(sample) - len(prefix)
            assert not top[:hint.start() if hint else start].rstrip()[col:]
            t.stream.feed((f"\x1b[1;{col+1}H\x1b[0;48;2;19;22;32;38;2;123;136;161m"
                           f"{prefix}\x1b[38;2;74;222;128m{sample}\x1b[0m").encode())
            title += " (illustrative CPU and RAM)"
        (out / f"{name}.svg").write_text(t.svg(title), encoding="utf-8")
        t.close()
        print(out / f"{name}.svg", flush=True)

    try:
        scene("home", "lowlvl-cli Home window", "Lowlvl Dark", True, [])
        scene("theme-picker", "Choose Your Theme with live syntax and plot preview",
              "Lowlvl Dark", True, [(DOWN, 0.15)] * 2 + [(ENTER, 0.7)])
        proj = tmp / "blink-host"
        proj.mkdir()
        (proj / "main.cpp").write_text(BROKEN_CPP, encoding="utf-8")
        scene("doctor", "lowlvl-cli interactive Environment Doctor",
              "Lowlvl Dark", True,
              [(DOWN, 0.2)] * 3 + [(ENTER, 2.0)])
        scene("editor-error", "lowlvl-cli editor with the error banner after Verify",
              "Lowlvl Dark", True, [(F5, 4.0), (ALT_2, 0.8)], argv=[str(proj / "main.cpp")])

        # The Serial Plotter: macOS can't open a pseudo-terminal as a serial
        # port (no baud-rate ioctl), so this frame comes from the real PlotView
        # fed with label:value lines, printed by the plotter_snapshot example.
        snapshot = pathlib.Path(binary).parent / "examples" / "plotter_snapshot"
        if not snapshot.exists() or snapshot.stat().st_mtime < pathlib.Path(binary).stat().st_mtime:
            subprocess.run(["cargo", "build", "--release", "--locked", "-p", "lowlvl-tui",
                            "--example", "plotter_snapshot"], check=True)
        scene("plotter", "lowlvl-cli live Unicode Braille Serial Plotter",
              "Lowlvl Dark", True, [], wait=1.5, program=str(snapshot))

        scene("progress", "Board SDK download progress", "Lowlvl Dark", True, [],
              argv=["progress"], program=str(snapshot))
        website_out = pathlib.Path(args.website_out)
        website_out.mkdir(parents=True, exist_ok=True)
        for name in ("home", "theme-picker", "editor-error", "doctor", "plotter", "progress"):
            shutil.copyfile(out / f"{name}.svg", website_out / f"{name}.svg")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
