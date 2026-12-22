# SPDX-License-Identifier: Apache-2.0
"""Capture real Ratatui frames, with demonstration inputs, at DPR 2."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def color(raw, fallback):
    if raw.startswith("Rgb"):
        return "#" + bytes(map(int, re.findall(r"\d+", raw))).hex()
    return fallback


def frame(path, tmp):
    rows = [line.split("\t", 3) for line in path.read_text().splitlines()]
    assert len(rows) == 152 * 42
    for i in range(0, len(rows), 152):
        line = "".join(cell[3] for cell in rows[i:i+152])
        # Redact the temporary fixture directory without shifting other cells.
        for match in re.finditer(r"(?:/private)?/(?:var/folders|tmp|Users|home)/.*?/\.tmp[\w-]+", line):
            for cell, ch in zip(rows[i+match.start():i+match.end()], "$LOWLVL_HOME".rjust(len(match[0]))):
                cell[3] = ch
    text = "".join(row[3] for row in rows)
    assert not re.search(r"/(Users|var/folders|tmp|home)/", text), path
    if path.name == "studio":
        assert "#pre " not in text and "Link A ↔ B" not in text
        for part in ["adc::Sample", "Run (Ctrl+U)", "Verify (Ctrl+R)", "./sensor",
                     "Process exited with code 0"]:
            assert part in text, part
    if path.name == "bridge":
        assert all(key in text for key in ["namespace adc {", "constexpr float vref = 3.3f;", "#pragma once"])
    if path.name == "split-plotter":
        assert "adc::Sample" in text and any(0x2800 <= ord(c) <= 0x28ff for c in text)
    if path.name == "run-picker":
        assert "Select Tab to Compile / Upload" in text and "[2] sensor.cpp" in text
    if path.name == "no-board":
        assert all(part in text for part in ["No Board Connected", "[R] Rescan Ports", "[B] Boards Manager", "[Esc] Close"])
    if path.name == "libraries":
        assert all(part in text for part in ["Library & Package Manager", "[1: Libraries]", "[2: Packages]",
                                             "ArduinoJson", "[ARDUINO INDEX]", "[Enter] Install / Update",
                                             "[A] Insert #include", "Libs & Pkgs"])
    if path.name == "packages":
        assert all(part in text for part in ["[2: Packages]", "ESP32", "Logic",
                                             "[LOWLVL PKG]", "[3RD-PARTY]"])
    if path.name == "install-confirm":
        assert all(part in text for part in ["Install FastLED", "[Y] Yes, Install", "[N] No, Cancel"])
    if path.name == "boards-search":
        assert all(part in text for part in ["xiao", "Seeed", "[3RD-PARTY]"])
    if path.name == "changelog":
        assert all(part in text for part in ["What's New", "[Enter / Esc] Close", "[D] Don't show again"])
    if path.name == "my-boards":
        assert all(part in text for part in ["Boards Manager · My Boards", "My Boards (4)", "XIAO-ESP32-S3",
                                             "● Connected", "[A] Browse All Platform Boards", "[C] Clean Storage"])
    if path.name == "storage":
        assert all(part in text for part in ["Storage & Cleanup", "Installer archives (staging/)",
                                             "ESP32 chip SDKs", "keeps esp32c6, esp32s3", "[Enter] Clean Selected"])
    if path.name == "debugger":
        assert all(part in text for part in ["Debugger · LLDB (DAP)", "[F10] Step Over", "[Locals]",
                                             "this->raw = 4095", "Mode: C/C++", "●"])
    if path.name == "rtos-manager":
        assert all(part in text for part in ["[3: RTOS]", "[Board Catalog]", "XIAO ESP32-C6",
                                             "xiao_esp32c6/esp32c6/hpcore", "MMU"])
    if path.name == "home":
        assert all(part in text for part in ["Library & Pkg Mgr", "Env Doctor", "RTOS Manager", "Circuit Sim",
                                             "New C/C++ or RTOS Project"])
    if path.name == "doctor":
        assert all(tool in text for tool in ["clang-format", "cppcheck", "Arduino cores", "gdb"])
    data = [[color(f, "#e2e8f0"), color(b, "#0c0e14"), bold, ch] for f,b,bold,ch in rows]
    (tmp / (path.name + ".json")).write_text(json.dumps(data))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work, tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["cargo", "test", "--locked", "-p", "lowlvl-tui", "capture_studio", "--", "--ignored"],
                       env=dict(os.environ, LOWLVL_CAPTURE_DIR=work, LOWLVL_COLORS="truecolor"), cwd=ROOT, check=True)
        for path in Path(work).iterdir():
            frame(path, Path(tmp))
        renderer = ["swift", "scripts/render-studio-macos.swift"] if os.getenv("LOWLVL_RENDERER") == "coretext" else ["node", "scripts/render-studio.js"]
        subprocess.run([*renderer, tmp], cwd=ROOT, check=True)
        # The same frames through lowlvl-desktop's own CPU renderer (fontdue +
        # procedural Braille/box glyphs), exactly as its window draws them.
        desktop = ROOT / "website/assets/desktop"
        desktop.mkdir(exist_ok=True)
        subprocess.run(["cargo", "build", "--locked", "--release", "-p", "lowlvl-desktop"], cwd=ROOT, check=True)
        for name in ["home", "my-boards", "storage", "split-plotter"]:
            subprocess.run([str(ROOT / "target/release/lowlvl-desktop"), "--render-frame", str(Path(tmp) / (name + ".json")),
                            "--cols", "152", "--scale", "2", "--out", str(desktop / (name + ".png"))], cwd=ROOT, check=True)
        subprocess.run([sys.executable, "scripts/check-playground-parity.py", "--record-capture"],
                       cwd=ROOT, check=True)
