---
title: Self-Updater & Benchmarks
description: Check the update manually. After verification and replacement, restart the app when prompted. Run --bench with a release build. Review both local files before sharing.
---

[Auto Updates & Board Firmware](wiki:hardware/updates)

The maintainer measured startup and memory on the machines listed below. Download bars compare published archives. A dash means no reading was available. Your own results stay local.

## Run a local benchmark

Run the command for your platform or use the installed CLI. Both files go to the benchmark folder under LOWLVL_HOME. Use --out to choose a different directory.

```output title="LOWLVL_HOME"
~/Developer/lowlvl-cli/benchmark/
C:\Developer\lowlvl-cli\benchmark\
```

```sh
lowlvl-cli --bench
```

```sh title="macOS"
curl -fsSL https://raw.githubusercontent.com/manuelrdev/lowlvl-cli/main/scripts/bench-macos.sh | bash
```

```sh title="Linux"
curl -fsSL https://raw.githubusercontent.com/manuelrdev/lowlvl-cli/main/scripts/bench-linux.sh | bash
```

```powershell title="Windows"
irm https://raw.githubusercontent.com/manuelrdev/lowlvl-cli/main/scripts/bench-windows.ps1 | iex
```

## Test devices and results

Seven new processes render to a 120×36 virtual terminal. The first launch keeps OS caches. The next six give the median and p95 to first frame, excluding display latency. RSS uses Home and a disconnected monitor. Missing readings stay blank.

| `OS / CPU` | `GPU` | `RAM (GiB)` | `Storage` | `Version / UTC` |
|---|---|---|---|---|
| `macos-arm64 27.3 · Apple M2 Pro (10 logical)` | `Apple M2 Pro` | 16.00 | `SSD` | `v0.3.5 · 2026-12-18` |
| `macos-x64` | Pending local run | — | — | — |
| `linux-x64 · AMD Ryzen 7 9800X3D (4 logical)` | — | 7.52 | — | `v0.3.4 · 2026-12-18` |
| `linux-arm64` | Pending local run | — | — | — |
| `windows-x64 10.0.26300 · AMD Ryzen 7 9800X3D (16 logical)` | `AMD Radeon Graphics` | 31.18 | `NVMe SSD` | `v0.3.4 · 2026-12-18` |

| `OS` | `First frame (ms)` | `p95 (ms)` | `Monitor RAM (MB)` | `Binary (MB)` | `Download (MB) / release` |
|---|---|---|---|---|---|
| `macos-arm64` | 11.40 | 12.41 | 8.31 | 8.94 | `4.46 · v0.4.0` |
| `macos-x64` | Pending local run | — | — | — | `4.82 · v0.4.0` |
| `linux-x64` | 2.72 | 2.93 | 5.20 | 11.11 | `5.01 · v0.4.0` |
| `linux-arm64` | Pending local run | — | — | — | `4.55 · v0.4.0` |
| `windows-x64` | 7.36 | 7.60 | 10.49 | 10.79 | `4.61 · v0.4.0` |
