---
title: RTOS Board Catalog
nav: RTOS Board Catalog & MMU Rule
description: Which boards run FreeRTOS, Zephyr, QNX and VxWorks in lowlvl-cli, and why QNX and VxWorks need a processor with an MMU.
---
The catalog ships inside lowlvl-cli (`assets/catalog/rtos-boards.json`), so it works offline. Browse it in **RTOS Manager → Board Catalog**:

- [[/]] searches by name, vendor, CPU, alias or Zephyr target.
- [[F]] filters by RTOS (all → FreeRTOS → Zephyr → QNX → VxWorks).
- [[M]] shows only your **My Boards**.
- [[Enter]] shows a board's details. With an RTOS filter active, it starts a new project for that board.

The **Boards Manager** shows the same RTOS summary for every board in its details pane.

## The MMU rule

QNX and VxWorks are process-based operating systems. Each program runs in its own protected memory space, so they need a CPU with a **memory management unit (MMU)**. Microcontrollers (ESP32, RA4M1, STM32, RP2040, nRF, AVR) have none. On those, use FreeRTOS or Zephyr, which run tasks in one shared address space.

For QNX or VxWorks, use a Raspberry Pi 4/5, an NXP i.MX 8M board, a PolarFire SoC or HiFive Unmatched, or QEMU. lowlvl-cli refuses an MCU target for them and explains why.

## Boards

| Board | Kind | CPU | MMU | FreeRTOS | Zephyr target | QNX | VxWorks |
|---|---|---|---|---|---|---|---|
| Seeed XIAO ESP32-C6 | MCU | RISC-V | – | ✔ ESP32 core | `xiao_esp32c6/esp32c6/hpcore` | – | – |
| Seeed XIAO ESP32-S3 | MCU | Xtensa | – | ✔ ESP32 core | `xiao_esp32s3/esp32s3/procpu` | – | – |
| Arduino UNO R4 WiFi / Minima | MCU | Cortex-M4 | – | ✔ Arduino_FreeRTOS | `arduino_uno_r4@wifi` / `@minima` | – | – |
| Arduino UNO R3 | MCU | AVR | – | community library | – | – | – |
| ST Nucleo-F401RE / F446RE | MCU | Cortex-M4F | – | ✔ | `nucleo_f401re` / `nucleo_f446re` | – | – |
| WeAct Black Pill F411CE | MCU | Cortex-M4F | – | ✔ | `blackpill_f411ce` | – | – |
| Raspberry Pi Pico / Pico 2 | MCU | Cortex-M0+ / M33 | – | ✔ | `rpi_pico` / `rpi_pico2/rp2350a/m33` | – | – |
| Nordic nRF52840 DK / nRF5340 DK | MCU | Cortex-M4F / M33 | – | community | `nrf52840dk/nrf52840` / `nrf5340dk/nrf5340/cpuapp` | – | – |
| SiFive HiFive1 Rev B | MCU | RISC-V | – | ✔ | `hifive1_revb` | – | – |
| Raspberry Pi 4 Model B | SBC | Cortex-A72 | ✔ | community | `rpi_4b` | BSP | SDK |
| Raspberry Pi 5 | SBC | Cortex-A76 | ✔ | – | `rpi_5` | BSP | – |
| NXP i.MX 8M Mini / Plus EVK | SBC | Cortex-A53 (+M4/M7) | ✔ | M core (MCUXpresso) | `imx8mm_evk/mimx8mm6/m4` / `imx8mp_evk/mimx8ml8/m7` | BSP | commercial |
| Microchip PolarFire SoC Icicle | SBC | RISC-V U54 | ✔ | vendor | `mpfs_icicle/polarfire/u54` | – | commercial |
| SiFive HiFive Unmatched | SBC | RISC-V U74 | ✔ | – | `hifive_unmatched/fu740/s7` | – | commercial |
| QEMU x86-64 | Sim | x86-64 | ✔ | – | `qemu_x86_64` | `mkqnximage` | SDK |
| QEMU AArch64 (virt) | Sim | Cortex-A53 | ✔ | – | `qemu_cortex_a53` | `mkqnximage` | – |
| QEMU i.MX6 SABRE Lite | Sim | Cortex-A9 | ✔ | – | – | – | SDK |
| QEMU Cortex-M3 (MPS2) | Sim | Cortex-M3 | – | ✔ | `qemu_cortex_m3` | – | – |
| Zephyr `native_sim` | Sim | this computer | – | – | `native_sim` (Linux) | – | – |
| FreeRTOS POSIX / Win32 simulator | Sim | this computer | – | ✔ | – | – | – |

"BSP" and "SDK" mean the vendor's board support package or the free non-commercial SDK. "commercial" means it's available only with a paid licence.
