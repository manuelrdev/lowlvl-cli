---
title: FreeRTOS
nav: FreeRTOS
description: Install the FreeRTOS kernel, create simulator and Arduino FreeRTOS projects, tune FreeRTOSConfig.h and watch tasks live in lowlvl-cli.
---
## Install

**RTOS Manager → OS Setup → FreeRTOS → [[Enter]]**, then [[Y]]. lowlvl-cli downloads the official **FreeRTOS-Kernel V11.3.3** release from GitHub (5.1 MB, MIT licence). It checks the archive's SHA-256 hash and unpacks the kernel into `<LOWLVL_HOME>/rtos/freertos/FreeRTOS-Kernel`. Projects find it through `FREERTOS_KERNEL_PATH`, or through that folder automatically.

## Templates

**Home → New C/C++ or RTOS Project → RTOS Project → FreeRTOS**, then a target:

| Target | Template |
|---|---|
| FreeRTOS POSIX simulator (Linux, macOS) | CMake + the `GCC_POSIX` port: runs on this computer, so no board is needed |
| FreeRTOS Win32 simulator (Windows) | CMake + the `MSVC_MINGW` port |
| ESP32 boards (XIAO ESP32-C6/S3) | Arduino sketch: FreeRTOS is built into the ESP32 core (`xTaskCreate`) |
| UNO R4 WiFi / Minima | Arduino sketch with `Arduino_FreeRTOS.h` and `vTaskStartScheduler()` |
| UNO R3 (AVR) | Arduino sketch with the community *FreeRTOS* library (listed in `lowlvl.toml`) |
| ST Nucleo / Black Pill (STM32) | Arduino sketch with the *STM32duino FreeRTOS* library (`STM32FreeRTOS.h`) |
| Raspberry Pi Pico (RP2040/RP2350) | Arduino sketch: FreeRTOS SMP is built into the Pico core |

The simulator template starts three tasks, `sensor`, `logger` and `monitor`, which print `lowlvl:task` and `lowlvl:trace` lines. Press ▶ Run, then open the **Task Inspector** and **Trace Timeline** panels of the RTOS Manager to watch them.

Boards that run FreeRTOS only through a vendor SDK (nRF, i.MX 8, PolarFire) aren't scaffolded. Use Zephyr for those boards, or create a C/C++ project with the vendor's SDK.

## Kernel Config

**RTOS Manager → Kernel Config** edits the project's `FreeRTOSConfig.h` in place and keeps your comments and spacing. Toggles flip with [[Enter]]. Numbers open an input box, and lowlvl-cli checks the range before saving:

- preemption, tick rate, maximum priorities, minimal stack depth, total heap size;
- stack-overflow checking (0–2), mutexes, recursive mutexes, software timers;
- trace facility and run-time statistics, which the Task Inspector uses.

The last row switches the CMake heap scheme (`FREERTOS_HEAP` 1–5). `heap_4` (coalescing first fit) suits most programs. Rebuild after a change.

## Print task data

```c
// Any FreeRTOS program can feed the Task Inspector:
printf("lowlvl:task name=%s state=%s prio=%u stack=%u used=%u\n",
       pcTaskGetName(NULL), "running", uxTaskPriorityGet(NULL),
       STACK_WORDS, STACK_WORDS - uxTaskGetStackHighWaterMark(NULL));
```

`vTaskList()` and `vTaskGetRunTimeStats()` output works as it is.
