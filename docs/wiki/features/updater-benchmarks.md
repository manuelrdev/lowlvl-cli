---
title: Self-Updater & Benchmarks
description: Check the update manually. After verification and replacement, restart the app when prompted. Run --bench with a release build. Review both local files before sharing.
---

```text
lowlvl-cli --bench

scripts/bench-macos.sh
scripts/bench-linux.sh
pwsh -File scripts/bench-windows.ps1
```

Seven new processes render to a 120×36 virtual terminal. The first launch keeps OS caches. The next six give the median and p95 to first frame, excluding display latency. RSS uses Home and a disconnected monitor. Missing readings stay blank.

| `OS / CPU` | `first_frame_ms` | `ram_monitor_open_mb` | `binary_mb` | `UTC` |
|---|---|---|---|---|
| `macos-arm64` | Pending local run | — | — | — |
| `macos-x64` | Pending local run | — | — | — |
| `linux-x64` | Pending local run | — | — | — |
| `linux-arm64` | Pending local run | — | — | — |
| `windows-x64` | Pending local run | — | — | — |
