---
title: Library & Package Manager
nav: Library & Package Manager
description: One tab for Arduino libraries, lowlvl-cli packages and third-party board support. Every install asks first.
---
![Library & Package Manager with the Libraries section and the Details pane](screenshots/libraries.png)

Tab **5: Libs & Pkgs** has two sections that share one Details pane. Press [[1]] or [[2]], [[Tab]], or [[←]] / [[→]] to switch, or click **[1: Libraries]** or **[2: Packages]**. Home has one card for both: **Library & Pkg Mgr**.

| Section | What it lists |
|---|---|
| **1: Libraries** | Installed libraries, a starter list of 38 popular libraries, and the whole Arduino Library Registry (10,000+ libraries) as you type. |
| **2: Packages** | The 10 lowlvl-cli packages below, plus 41 third-party board platforms such as Espressif ESP32, Seeed XIAO, RP2040, STM32, Teensy, Adafruit and SparkFun. |

## Search

Press [[/]] and type. After a short pause, lowlvl-cli searches the registry index that arduino-cli keeps on disk, so search works offline and uses about 6 MB of memory for a moment. If there is no index yet, it asks arduino-cli instead. Search matches names, authors, descriptions and categories.

## Details pane

Every item shows the same Details pane: its source badge (`[ARDUINO INDEX]`, `[GITHUB]`, `[3RD-PARTY]` or `[LOWLVL PKG]`), whether it is installed, a description, and a grid with the author, category, version, architectures, dependencies, size and URL. A box at the bottom shows how to use it: the `#include` line and a short example for a library, the commands for a package, and the board list for a platform. Scroll it with [[PgUp]] / [[PgDn]] or the mouse wheel.

The buttons under the Details pane work with the mouse or with their key: **[Enter] Install / Update**, **[D] Uninstall**, **[A] Insert #include** and **[G] Install From GitHub URL**.

## Every install asks first

Browsing and searching never download anything. Before any install, a dialog shows where the files come from, the exact command it runs, the size and the dependencies.

![Install prompt with Yes, Install and No, Cancel buttons](screenshots/install-confirm.png)

Press [[Y]] or click **[Y] Yes, Install** to go ahead. Press [[N]], [[Esc]] or click **[N] No, Cancel** to stop. Nothing is downloaded.

## Packages

Packages are small Python 3 tools that run in their own process only while you use them, so they add nothing to the app's idle memory.

![Library & Package Manager with the Packages section](screenshots/packages.png)

```text
Home → Library & Pkg Mgr → 2  /  Preferences → Environment & Packages → Packages
/ → search    ↑ ↓ → inspect    Space → mark multiple
S → Student    E → Firmware    P → ARM/RISC-V Pro
Enter → [Y] → download tool.py → SHA-256 → packages/installed.toml
Enter → open installed tool → ↑ ↓ command → arguments → Enter → Enter
D → Enter → remove unchanged managed files only
```

The same packages install from a shell:

```bash
lowlvl-cli --list-packages
lowlvl-cli --install-package lowlvl-pkg-esp32-helper
```

Review the code before running it. A checksum verifies file contents. Packages run with your permissions.

## RTOS/GDB

```text
lowlvl-mod-rtos   Alt+R
tasks tasks.csv                  FreeRTOS / Zephyr snapshot
threads firmware.elf 3333        localhost GDB server with RTOS support
stack firmware.elf 3333          SP, backtrace, locals
halt / step / resume             firmware.elf 3333
qemu firmware.elf                LM3S6965EVB only, 10 s limit
```

![Task and queue snapshot](screenshots/rtos.png)

## Hex/Mem/SVD

```text
lowlvl-mod-memhex   Alt+H
dump firmware.bin 0x40         hex + ASCII, 512 bytes
hexlify serial.log             raw bytes from a saved capture
word 0xAA                      decimal + binary + hex
calc 0xff and 0x0f             15
flip 0x10 3                    0x18
svd board.svd GPIOA.MODER 0x1
live 0x20000000 3333           64 bytes via Python-enabled ARM GDB
fault 0x02000000 0x40000000    DIVBYZERO + FORCED
esp app.elf 0x40081234         Xtensa addr2line
```

![Register bit calculator](screenshots/memhex.png)

## SWD / JTAG

```text
lowlvl-pkg-probes
Preferences → Embedded & Probes → SWD / JTAG → clock (kHz)
list                           probe-rs list
rtt STM32F401RE firmware.elf   probe-rs attach, bounded capture
swo itm.bin                    saved ITM stimulus packets
openocd stm32f4x               CMSIS-DAP target discovery
jlink                          JLinkExe -ShowEmuList
```

## C++ / ELF

```text
lowlvl-pkg-static-analysis
tidy sensor.cpp                clang-tidy
check sensor.cpp               cppcheck
stack sensor.su                g++ -fstack-usage -c sensor.cpp
symbols firmware.elf           llvm-nm
```

## Arduino / ARM / RISC-V

```text
lowlvl-pkg-arduino-student
list → arduino:avr | arduino:renesas_uno | esp32:esp32
libraries → DHT + Adafruit GFX + SSD1306

lowlvl-pkg-arm-riscv
compilers → arm-none-eabi-gcc / riscv-none-elf-gcc
list → STMicroelectronics:stm32 | arduino:mbed_rp2040
       arduino:mbed_nano (Nano 33 BLE) | esp32:esp32 (C6/S3)

Arduino CLI → configure vendor indexes → core update-index
arduino-cli core list
arduino-cli lib list
arduino-cli core uninstall arduino:avr    # only if unused by other projects
```

## ESP32 Helper

```text
lowlvl-pkg-esp32-helper   (uses esptool from the ESP32 core)
chips               supported chips and their flash/USB features
tools               where esptool and the ESP32 core are installed
chip-id PORT        read the chip type and revision
flash-id PORT       read the flash size and vendor
read-mac PORT       read the factory MAC address
boards              common ESP32 and XIAO FQBNs
```

## STM32 ST-Link / OpenOCD

```text
lowlvl-pkg-stm32-stlink   (uses st-info, st-flash and openocd when installed)
probe               detect a connected ST-Link
tools               which ST-Link and OpenOCD tools are on PATH
targets             OpenOCD target configs per STM32 family
openocd F4          print the openocd command line for a family
reset               reset the target through the probe
```

## RP2040 Picotool & UF2

```text
lowlvl-pkg-rp2040-picotool   (uses picotool when installed)
uf2-check FILE.uf2  validate blocks, family ID and target address
families            UF2 family IDs (RP2040, RP2350, ESP32-S2/S3, SAMD…)
info / reboot       picotool info and reboot
bootsel             how to enter BOOTSEL mode
```

## Logic & Protocol Decoders

Export a capture from a logic analyzer (for example PulseView or Saleae Logic) as CSV with a time column and one column per channel.

```text
lowlvl-pkg-logic-decoders   (Python standard library only)
uart FILE.csv 9600 [CH]                   → 48 69 | Hi
i2c FILE.csv [SCL SDA]                    → S · addr 0x3C W ACK · 0xA5 ACK · P
spi FILE.csv [CLK MOSI MISO CS]           → MOSI 9F · MISO EF
```
