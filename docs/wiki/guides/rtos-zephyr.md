---
title: Zephyr RTOS
nav: Zephyr
description: Set up an isolated Zephyr workspace with only the toolchains your boards need, build with west, run native_sim and QEMU, and edit prj.conf and overlays in lowlvl-cli.
---
## Install

**RTOS Manager → OS Setup → Zephyr → [[Enter]]**. lowlvl-cli lists every step and runs them only after you press [[Y]]. Zephyr needs **Python 3.10+** and Git.

1. Create a Python virtual environment in `<LOWLVL_HOME>/rtos/zephyr/.venv` and install `west` into it.
2. `west init -m https://github.com/zephyrproject-rtos/zephyr --mr v4.5.1`
3. Keep only the HALs your boards need: `west config manifest.project-filter -- -hal_.*,+hal_espressif…`
4. `west update --narrow -o=--depth=1`, then `west packages pip --install`.
5. `west sdk install --version 1.0.1` with only the toolchains for your boards (for example `riscv64-zephyr-elf`, `arm-zephyr-eabi`, `xtensa-espressif_esp32s3_zephyr-elf`).
6. ESP32 boards: `west blobs fetch hal_espressif`.

The boards are your My Boards that Zephyr supports, plus `native_sim` on Linux or `qemu_cortex_m3` elsewhere. Nothing is installed system-wide. A full SDK is several GB; a targeted one is much smaller.

## Projects

**New C/C++ or RTOS Project → RTOS Project → Zephyr** creates `CMakeLists.txt`, `prj.conf` (with the thread analyzer enabled), `app.overlay` and `src/main.c` with two `K_THREAD_DEFINE` threads. `lowlvl.toml` holds the board:

```toml
[project]
mode = "rtos"
rtos = "zephyr"

[env.main]
kind = "west"
board = "xiao_esp32c6/esp32c6/hpcore"
```

| Action | What runs |
|---|---|
| ✓ Verify | `west build -b <board> -d build -p auto .` |
| ▶ Run on a board | build, then `west flash -d build` |
| ▶ Run on `native_sim` / QEMU | build, then run `build/zephyr/zephyr.exe` in the terminal |
| Debug on a board | `west debug -d build` (GDB through the board's probe) |
| Debug on `native_sim` | the integrated debugger |

`native_sim` runs only on Linux hosts. On macOS and Windows, use `qemu_cortex_m3` or `qemu_x86_64`.

## Kernel Config

**RTOS Manager → Kernel Config** edits `prj.conf`: tick rate, preemptible priorities, the `main()` stack, the system heap, thread names, the thread analyzer (also periodic), stack sentinel, hardware stack protection, the GPIO and serial drivers, logging and the shell. Comments and unknown options stay as they are. The **Overlay snippet** rows append ready-made Devicetree fragments (an LED alias on GPIO0 pin 13, I2C0 with a sensor at 0x76, a console on UART1) to `app.overlay`.
