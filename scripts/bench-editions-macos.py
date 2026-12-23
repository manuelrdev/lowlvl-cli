#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Measure installed release builds of both editions on this Mac.

Opens real lowlvl-desktop windows, one at a time, with a throwaway
LOWLVL_HOME, so your settings are not touched. The disk report is a dry run.

  python3 scripts/bench-editions-macos.py lowlvl-cli lowlvl-desktop \\
      --archives CLI_BYTES DESKTOP_BYTES --out docs/benchmarks/editions-macos-arm64.json
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import ctypes
import datetime
import fcntl
import json
import math
import os
from pathlib import Path
import pty
import re
import select
import statistics
import struct
import subprocess
import tempfile
import termios
import time

CLI_RUNS, WINDOW_RUNS, STARTS = 5, 3, 15
SETTLE, IDLE = 8, 8  # startup messages stay for 6 s
SIZES = ("1280x720", "1920x1080")
START_SIZE = "1280x800"  # 2560×1600 pixels on a Retina display
LIB = ctypes.CDLL("/usr/lib/libproc.dylib")


class Usage(ctypes.Structure):  # struct rusage_info_v2 in <sys/resource.h>
    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [(n, ctypes.c_uint64) for n in (
        "user system pkg_wakeups interrupt_wakeups pageins wired resident footprint start exit "
        "child_user child_system child_pkg child_int child_pageins child_elapsed read written").split()]


def usage(pid):
    u = Usage()
    if LIB.proc_pid_rusage(pid, 2, ctypes.byref(u)):
        raise OSError("proc_pid_rusage failed")
    return u


class Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


def ticks_to_ns():
    t = Timebase()
    ctypes.CDLL(None).mach_timebase_info(ctypes.byref(t))
    return t.numer / t.denom


def stats(xs):
    xs = sorted(xs)
    return {"median": statistics.median(xs), "p95": xs[math.ceil(.95 * len(xs)) - 1], "samples": xs}


def idle(pid, wait):
    """Resident size, footprint and CPU share of one idle process."""
    wait(SETTLE)
    a, t = usage(pid), time.monotonic()
    wait(IDLE)
    b, dt = usage(pid), time.monotonic() - t
    cpu = (b.user + b.system - a.user - a.system) * ticks_to_ns() / 1e9 / dt * 100
    return {"rss_mb": b.resident / 1e6, "footprint_mb": b.footprint / 1e6, "cpu_pct": round(cpu, 3)}


def cli_idle(exe, env):
    pid, fd = pty.fork()
    if pid == 0:
        os.execve(exe, [exe, "--offline"], dict(env, TERM="xterm-256color"))
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 120, 0, 0))
    seen = bytearray()

    def wait(seconds):
        end = time.monotonic() + seconds
        while (left := end - time.monotonic()) > 0:
            if select.select([fd], [], [], left)[0]:
                seen.extend(os.read(fd, 65536))
    try:
        result = idle(pid, wait)
    finally:
        os.kill(pid, 15)
        os.close(fd)
        os.waitpid(pid, 0)
    if len(seen) < 1000:
        raise SystemExit("lowlvl-cli drew nothing")
    return result


def desktop_idle(exe, size, env):
    p = subprocess.Popen([exe, "--offline", "--size", size], env=env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        result = idle(p.pid, time.sleep)
        if p.poll() is not None:
            raise SystemExit("lowlvl-desktop quit early")
        return result
    finally:
        p.terminate()
        p.wait()


def first_frame(exe, size, env):
    text = subprocess.run([exe, "--offline", "--startup-probe", "--size", size], env=env,
                          capture_output=True, text=True, timeout=30).stdout
    m = re.search(r"painted in (\d+) ms .*?(\d+)×(\d+) px", text)
    return int(m[1]), [int(m[2]), int(m[3])]


def disk(exe):
    """What the cleaner finds in this Mac's real Arduino folders. Deletes nothing."""
    text = subprocess.run([exe, "clean", "--all", "--arduino-ide", "--dry-run"], capture_output=True,
                          text=True, stdin=subprocess.DEVNULL, check=True).stdout
    if "nothing was deleted" not in text:
        raise SystemExit("Expected a dry run")
    find = lambda pattern: re.search(pattern + r"\s+([\d.]+ [KMGT]?B)", text, re.M)[1]
    return {"lowlvl": find(r"^ +lowlvl-cli data +\S+"), "arduino_ide": find(r"^ +Arduino IDE data .*?Arduino15"),
            "reclaimable": find(r"^ +Selected:")}


def merge(rows):
    return {k: stats([r[k] for r in rows]) for k in rows[0]}


def version(exe):
    return subprocess.check_output([exe, "--version"], text=True, stdin=subprocess.DEVNULL).split()[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli")
    parser.add_argument("desktop")
    parser.add_argument("--archives", nargs=2, type=int, metavar="BYTES", required=True,
                        help="download sizes of the two published archives")
    parser.add_argument("--out", type=Path)
    a = parser.parse_args()
    cli, desktop = (str(Path(p).resolve()) for p in (a.cli, a.desktop))
    if version(cli) != version(desktop):
        raise SystemExit("The editions have different versions")
    with tempfile.TemporaryDirectory() as home:
        env = dict(os.environ, LOWLVL_HOME=home)
        # the welcome screen has an animated preview: it is not idle
        config = Path(home, "config/config.toml")
        config.parent.mkdir()
        config.write_text("schema_version = 2\nfirst_run_completed = true\n")
        starts = [first_frame(desktop, START_SIZE, env) for _ in range(STARTS + 1)][1:]
        windows = {}
        for size in SIZES:
            _, pixels = first_frame(desktop, size, env)
            windows[size] = {"pixels": pixels, **merge([desktop_idle(desktop, size, env) for _ in range(WINDOW_RUNS)])}
        with ThreadPoolExecutor(CLI_RUNS) as pool:
            terminal = merge(list(pool.map(lambda _: cli_idle(cli, env), range(CLI_RUNS))))
        data = {
            "schema": 1, "platform": "macos-arm64", "lowlvl_version": version(cli),
            "measured_date": datetime.date.today().isoformat(),
            "disk": disk(cli),
            "cli": {"binary_bytes": os.path.getsize(cli), "archive_bytes": a.archives[0],
                    "tools_bytes": sum(os.path.getsize(Path(cli).parent / t) for t in ("arduino-cli", "arduino-fwuploader")), **terminal},
            "desktop": {"binary_bytes": os.path.getsize(desktop), "archive_bytes": a.archives[1], "idle": windows,
                        "first_frame": {"pixels": starts[0][1], "ms": stats([s[0] for s in starts])}},
        }
    text = json.dumps(data, indent=2) + "\n"
    a.out.write_text(text) if a.out else print(text, end="")


if __name__ == "__main__":
    main()
