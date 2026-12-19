#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Validate private measurements. Only explicitly reviewed JSON enters the site."""
import argparse
import datetime
import hashlib
import io
import json
import math
from pathlib import Path
import re
import statistics
import subprocess
import tarfile
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
LOGS = ROOT / "docs/benchmarks"
SITE = ROOT / "website/assets/benchmarks.json"
WIKI = ROOT / "docs/wiki/features/updater-benchmarks.md"
METRICS = "first_frame_ms fresh_process_ms ram_home_mb ram_monitor_open_mb idle_cpu_pct".split()
FIELDS = set(METRICS + ("schema os_family os_version arch cpu_model cpu_logical_cores gpu_model "
                        "ram_total_gb storage_type lowlvl_version build_profile measured_date_utc "
                        "binary_bytes binary_mb download_bytes cold_first_frame_ms").split())
TARGETS = {"macos-arm64": "aarch64-apple-darwin", "macos-x64": "x86_64-apple-darwin",
           "linux-x64": "x86_64-unknown-linux-musl", "linux-arm64": "aarch64-unknown-linux-musl",
           "windows-x64": "x86_64-pc-windows-msvc"}
WORDS = set("Apple AMD Intel NVIDIA Ryzen Core Pro Max Ultra Radeon GeForce RTX GTX RX Graphics XT Ti Arc Iris UHD Xeon Navi Silicon".split())


def require(ok, message):
    if not ok:
        raise ValueError(message)


def number(n):
    return type(n) in (int, float) and math.isfinite(n) and 0 <= n < 1e12


def validate(d):
    require(set(d) == FIELDS and d["schema"] == 1 and d["build_profile"] == "release", "Unexpected fields or profile")
    key = d["os_family"] + "-" + d["arch"]
    require(key in TARGETS, "Unsupported platform")
    for name in ("cpu_model", "gpu_model"):
        parts = d[name].split(" ")
        if parts == ["Unknown"]:
            continue
        require(0 < len(parts) <= 6 and parts[0] in WORDS, "Unknown model prefix")
        for token in parts:
            require(token in WORDS or (re.fullmatch(r"[iMXDHKUFGT0-9-]{1,10}", token)
                    and 1 <= sum(x.isdigit() for x in token) <= 5), "Unsafe hardware field")
    require(d["storage_type"] in ("NVMe SSD", "SSD", "HDD", "Unknown"), "Unexpected storage")
    require(re.fullmatch(r"Unknown|[0-9]{1,6}(?:\.[0-9]{1,6}){0,2}", d["os_version"]), "Invalid OS version")
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", d["lowlvl_version"]), "Invalid version")
    date = datetime.date.fromisoformat(d["measured_date_utc"])
    require(date.isoformat() == d["measured_date_utc"], "Expected ISO date")
    for k in ("cpu_logical_cores", "binary_bytes", "download_bytes"):
        if k == "download_bytes" and d[k] is None:
            continue
        require(type(d[k]) is int and 0 < d[k] < 1e10, "Invalid count")
    require(d["ram_total_gb"] is None or number(d["ram_total_gb"]), "Invalid memory")
    require(d["binary_mb"] == d["binary_bytes"]/1e6 and number(d["cold_first_frame_ms"]), "Invalid measurements")
    for k in METRICS:
        stats = d[k]
        if stats is None and k not in METRICS[:2]:
            continue
        require(isinstance(stats, dict) and set(stats) == {"samples", "median", "p95"}, "Invalid distribution")
        xs = stats["samples"]
        require(isinstance(xs, list) and 1 <= len(xs) <= 100 and all(number(x) for x in xs), "Invalid sample")
        require(number(stats["median"]) and number(stats["p95"]) and
                math.isclose(statistics.median(xs), stats["median"]) and
                sorted(xs)[math.ceil(.95*len(xs))-1] == stats["p95"], "Statistics do not match samples")
    require(sorted(d["fresh_process_ms"]["samples"]) == sorted([d["cold_first_frame_ms"], *d["first_frame_ms"]["samples"]]), "Inconsistent first launch")
    return key


def read_url(url):
    with urllib.request.urlopen(url, timeout=30) as response:
        data = response.read(64*1024*1024+1)
        require(len(data) <= 64*1024*1024, "Release asset too large")
        return data


def releases():
    # Run only on the publishing host. No visitor requests go to GitHub APIs.
    base = "https://github.com/manuelrdev/lowlvl-cli/releases/latest/download/"
    sums = read_url(base + "checksums.txt").decode()
    result = {}
    for key, target in TARGETS.items():
        ext = ".zip" if key.startswith("windows") else ".tar.gz"
        match = re.search(r"^([a-f0-9]{64}) +(lowlvl-cli-([0-9]+\.[0-9]+\.[0-9]+)-" +
                          re.escape(target + ext) + r")$", sums, re.M)
        require(match, "Missing archive for " + key)
        digest, name, version = match.groups()
        data = read_url(base + name)
        require(hashlib.sha256(data).hexdigest() == digest, "Archive digest mismatch")
        if ext == ".zip":
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                size = archive.getinfo(name[:-4]+"/lowlvl-cli.exe").file_size
        else:
            with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
                member = archive.getmember(name[:-7]+"/lowlvl-cli")
                require(member.isfile(), "Missing executable")
                size = member.size
        result[key] = dict(name=name, version=version, digest=digest, target=target, size=len(data), binary_bytes=size)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reviewed", nargs="+", type=Path, default=[], help="explicitly include reviewed local files in public output")
    parser.add_argument("--release", action="store_true", help="read official archive metadata from GitHub")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    tracked = subprocess.check_output(["git","ls-files","docs/benchmarks/bench-*.json"], cwd=ROOT, text=True)
    approved = {ROOT / p for p in tracked.splitlines()}
    approved.update(path.resolve() for path in args.reviewed)
    public = {}
    for path in sorted(set(LOGS.glob("bench-*.json")) | approved):
        require(path.parent == LOGS and not path.is_symlink(), "Expected a regular local benchmark log")
        data = json.loads(path.read_text(encoding="utf8"))
        key = validate(data)
        require(path.name == f"bench-{key}.json", "Unexpected filename")
        # Never auto-publish a fresh run over a previously reviewed log.
        if path in approved:
            if path.resolve() not in [p.resolve() for p in args.reviewed]:
                data = json.loads(subprocess.check_output(["git","show",":"+path.relative_to(ROOT).as_posix()], cwd=ROOT))
                require(validate(data) == key, "Invalid staged record")
            public[key] = data
    catalog = {"measurements": public, "releases": releases() if args.release else json.loads((ROOT / "scripts/release-sizes.json").read_text()),
               "arduino": {"macos":["macOS_arm64.dmg",198369391],"windows":["Windows_64bit.exe",160327776],
                           "linux":["Linux_64bit.AppImage",205407957]}, "arduino_version":"2.3.11"}
    rows = ["| `OS / CPU` | `GPU` | `RAM (GiB)` | `Storage` | `Version / UTC` |",
            "|---|---|---|---|---|"]
    metrics = ["| `OS` | `First frame (ms)` | `p95 (ms)` | `Monitor RAM (MB)` | `Binary (MB)` | `Download (MB) / release` |",
               "|---|---|---|---|---|---|"]
    for key in TARGETS:
        d = public.get(key)
        asset = catalog["releases"].get(key)
        archive = f"`{asset['size']/1e6:.2f} · v{asset['version']}`" if asset else "—"
        if not d:
            rows.append(f"| `{key}` | Pending local run | — | — | — |")
            metrics.append(f"| `{key}` | Pending local run | — | — | — | {archive} |")
            continue
        if d["download_bytes"]:
            archive = f"`{d['download_bytes']/1e6:.2f} · v{d['lowlvl_version']}`"
        platform = key if d["os_version"] == "Unknown" else f"{key} {d['os_version']}"
        cpu = f"{platform} · {d['cpu_model']} ({d['cpu_logical_cores']} logical)"
        gpu = "—" if d["gpu_model"] == "Unknown" else f"`{d['gpu_model']}`"
        storage = "—" if d["storage_type"] == "Unknown" else f"`{d['storage_type']}`"
        ram = f"{d['ram_total_gb']:.2f}" if d["ram_total_gb"] else "—"
        rows.append(f"| `{cpu}` | {gpu} | {ram} | {storage} | `v{d['lowlvl_version']} · {d['measured_date_utc']}` |")
        monitor = d["ram_monitor_open_mb"]
        rss = f"{monitor['median']:.2f}" if monitor else "—"
        frame = d["first_frame_ms"]
        metrics.append(f"| `{key}` | {frame['median']:.2f} | {frame['p95']:.2f} | {rss} | {d['binary_mb']:.2f} | {archive} |")
    doc = WIKI.read_text(encoding="utf8").split("\n| `OS / CPU`")[0].rstrip()
    doc += "\n\n" + "\n".join(rows) + "\n\n" + "\n".join(metrics) + "\n"
    for path,text in ((WIKI,doc),(SITE,json.dumps(catalog,indent=2,ensure_ascii=False)+"\n")):
        if args.check:
            require(path.read_text(encoding="utf8") == text, "Stale benchmark output")
        else:
            path.write_text(text,encoding="utf8")
    print(f"Validated benchmarks. {len(public)} approved records.")


if __name__ == "__main__":
    main()
