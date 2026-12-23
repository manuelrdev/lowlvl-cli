#!/usr/bin/env python3
"""Redraw the lowlvl-sim pictures of the website and wiki.

Every picture comes from `lowlvl-sim --render`, with an empty settings folder,
so it shows a built-in theme under its own name.
"""
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "website/assets/sim"
LEARN = ROOT / "learn/solutions"
SHOTS = {
    "breadboard.png": ["--template", "0", "--run", "0.6"],
    "scope.png": ["--template", "0", "--run", "0.6", "--tab", "5"],
    "schematic.png": ["--template", "3", "--run", "0.5", "--tab", "2"],
    "pcb.png": ["--template", "3", "--tab", "3"],
    "h-bridge-light.png": ["--template", "3", "--run", "0.5", "--theme", "Fritzing Classic Light"],
    "first-circuit.png": ["--run", "0.1", str(LEARN / "l1-first-circuit/first.lsim")],
    "ammeter.png": ["--run", "0.1", str(LEARN / "l1-break-the-branch/meter.lsim")],
    "time-constant.png": ["--run", "0.2", str(LEARN / "l2-time-constant-lab/rc.lsim")],
}


def main():
    subprocess.run(["cargo", "build", "--release", "--locked", "-p", "lowlvl-sim"], cwd=ROOT, check=True)
    with tempfile.TemporaryDirectory() as home:
        env = {**os.environ, "LOWLVL_HOME": home}

        def shoot(item):
            name, args = item
            done = subprocess.run(
                [str(ROOT / "target/release/lowlvl-sim"), "--render", str(OUT / name), "--scale", "2", *args],
                env=env, check=True, capture_output=True, text=True,
            )
            # a theme that is not installed is reported here
            if done.stderr.strip():
                raise SystemExit(f"{name}: {done.stderr.strip()}")
            return name

        with ThreadPoolExecutor(3) as pool:
            for name in pool.map(shoot, SHOTS.items()):
                print(name)


if __name__ == "__main__":
    main()
