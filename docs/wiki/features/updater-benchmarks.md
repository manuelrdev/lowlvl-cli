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

{{bench:devices}}

{{bench:results}}

Each row shows the version it was measured with. Rows for other systems stay at their older version until someone measures them again. Download sizes are from the current release.

## Both editions on a MacBook Pro

`{{bench:machine}}`

| | lowlvl-cli | lowlvl-desktop |
|---|---|---|
| Binary size | `{{bench:cli-binary}}` | `{{bench:desktop-binary}}` |
| Download size | `{{bench:cli-archive}}` | `{{bench:desktop-archive}}` |
| Idle memory (RSS) | `{{bench:cli-rss}}` | — |
| Idle memory footprint, 1280×720 window | — | `{{bench:desktop-small}}` |
| Idle memory footprint, 1920×1080 window | — | `{{bench:desktop-large}}` |
| Idle CPU | `{{bench:cli-cpu}}` | `{{bench:desktop-cpu}}` |
| Startup to first painted frame | `{{bench:cli-start}}` | `{{bench:desktop-start}}` |

The laptop's screen is smaller than a 1920×1080 window, so macOS shrinks it. The sizes in pixels are what was really drawn.

| Disk | |
|---|---|
| Arduino data on this Mac | `{{bench:disk-total}}` |
| Reclaimable with `lowlvl-cli clean --all --arduino-ide` | `{{bench:disk-reclaim}}` |

This Mac was cleaned before, so little is left to reclaim. The first cleanup, with v1.2.0, found 18.6 GB in 31.4 GB. See [My Boards & Storage Cleanup](wiki:features/storage-cleanup).

Idle numbers are medians after 8 seconds on the Home screen, with 5 runs of lowlvl-cli and 3 of each lowlvl-desktop window. The desktop start is the median of 15 runs. Other programs were running on the computer.
