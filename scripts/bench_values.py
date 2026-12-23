# SPDX-License-Identifier: Apache-2.0
"""The benchmark numbers as text, all from website/assets/benchmarks.json."""
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
PLATFORMS = ("macos-arm64", "macos-x64", "linux-x64", "linux-arm64", "windows-x64")


def load():
    return json.loads((ROOT / "website/assets/benchmarks.json").read_text(encoding="utf8"))


def mb(n):
    return f"{n:.1f} MB" if n < 100 else f"{n:.0f} MB"


def values(catalog):
    """Names used as {{bench:name}} in the wiki and <!--b:name--> elsewhere."""
    e = catalog["editions"]
    host = catalog["measurements"][e["platform"]]
    if host["lowlvl_version"] != e["lowlvl_version"]:
        raise SystemExit("The Mac's two benchmark records are from different versions")
    cli, desk, disk = e["cli"], e["desktop"], e["disk"]
    small, large = desk["idle"]["1280x720"], desk["idle"]["1920x1080"]
    size = lambda px: f"{px[0]}×{px[1]} px"
    frame, start = host["first_frame_ms"], desk["first_frame"]
    cpus = sorted(w["cpu_pct"]["median"] for w in (small, large))
    amount = lambda t: float(t.split()[0])
    asset = catalog["releases"][e["platform"]]
    exact = lambda n: f"{n / 1e6:.2f} MB"
    return {
        "version": f"v{e['lowlvl_version']}",
        "machine": f"v{e['lowlvl_version']} · {e['measured_date']} · {host['cpu_model']} · "
                   f"{host['ram_total_gb']:.0f} GB · macOS {host['os_version']}",
        "cli-binary": mb(cli["binary_bytes"] / 1e6), "desktop-binary": mb(desk["binary_bytes"] / 1e6),
        "cli-with-tools": mb((cli["binary_bytes"] + cli["tools_bytes"]) / 1e6),
        "cli-archive": mb(cli["archive_bytes"] / 1e6), "desktop-archive": mb(desk["archive_bytes"] / 1e6),
        "cli-rss": mb(cli["rss_mb"]["median"]),
        "desktop-small": f"{mb(small['footprint_mb']['median'])} ({size(small['pixels'])})",
        "desktop-large": f"{mb(large['footprint_mb']['median'])} ({size(large['pixels'])})",
        "cli-cpu": f"{cli['cpu_pct']['median']:.1f} %", "desktop-cpu": f"{cpus[0]:.1f}–{cpus[1]:.1f} %",
        "cli-start": f"{frame['median']:.1f} ms (p95 {frame['p95']:.1f} ms)",
        "desktop-start": f"{start['ms']['median']:.0f} ms (p95 {start['ms']['p95']:.0f} ms, {size(start['pixels'])})",
        "disk-total": f"{amount(disk['lowlvl']) + amount(disk['arduino_ide']):.1f} GB "
                      f"({amount(disk['lowlvl'])} + {amount(disk['arduino_ide'])})",
        "disk-reclaim": disk["reclaimable"],
        # First paint and no-JavaScript values. website/assets/app.js replaces
        # them with the visitor's platform, in the same format.
        "release": f"v{asset['version']}",
        "hero-frame": f"{frame['median']:.2f} ms", "hero-ram": f"{host['ram_monitor_open_mb']['median']:.2f} MB",
        "hero-download": exact(asset["size"]), "hero-binary": exact(asset["binary_bytes"]),
        "hero-machine": f"macOS · arm64 · {host['cpu_model']} · v{host['lowlvl_version']} · {host['measured_date_utc']}",
        "ide-download": exact(catalog["arduino"]["macos"][1]),
    }


def tables(catalog):
    """The two result tables of the benchmark page, as wiki Markdown."""
    devices = ["| `OS / CPU` | `GPU` | `RAM (GiB)` | `Storage` | `Version / UTC` |", "|---|---|---|---|---|"]
    results = ["| `OS` | `Measured version` | `First frame (ms)` | `p95 (ms)` | `Monitor RAM (MB)` | `Binary (MB)` | "
               "`Download (MB) / release` |", "|---|---|---|---|---|---|---|"]
    for key in PLATFORMS:
        d, asset = catalog["measurements"].get(key), catalog["releases"].get(key)
        archive = f"`{asset['size'] / 1e6:.2f} · v{asset['version']}`" if asset else "—"
        if not d:
            devices.append(f"| `{key}` | Pending local run | — | — | — |")
            results.append(f"| `{key}` | Pending local run | — | — | — | — | {archive} |")
            continue
        known = lambda text: "—" if text == "Unknown" else f"`{text}`"
        platform = key if d["os_version"] == "Unknown" else f"{key} {d['os_version']}"
        ram = f"{d['ram_total_gb']:.2f}" if d["ram_total_gb"] else "—"
        version = f"v{d['lowlvl_version']}"
        devices.append(f"| `{platform} · {d['cpu_model']} ({d['cpu_logical_cores']} logical)` | {known(d['gpu_model'])} | "
                       f"{ram} | {known(d['storage_type'])} | `{version} · {d['measured_date_utc']}` |")
        monitor, frame = d["ram_monitor_open_mb"], d["first_frame_ms"]
        rss = f"{monitor['median']:.2f}" if monitor else "—"
        results.append(f"| `{key}` | `{version}` | {frame['median']:.2f} | {frame['p95']:.2f} | {rss} | "
                       f"{d['binary_mb']:.2f} | {archive} |")
    return {"devices": "\n".join(devices), "results": "\n".join(results)}


def expand(text, catalog):
    """Fill {{bench:name}} in a wiki page."""
    found = {**values(catalog), **tables(catalog)}

    def one(m):
        if m[1] not in found:
            raise SystemExit(f"unknown benchmark value {m[0]}")
        return found[m[1]]
    return re.sub(r"\{\{bench:([a-z-]+)\}\}", one, text)


def fill(text, catalog):
    """Refresh <!--b:name-->…<!--/b--> in the website and the README."""
    found = values(catalog)
    return re.sub(r"<!--b:([a-z-]+)-->.*?<!--/b-->", lambda m: f"<!--b:{m[1]}-->{found[m[1]]}<!--/b-->", text)
