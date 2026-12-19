---
title: Packages and optional modules
nav: Packages and optional modules
description: Install only what you need. Optional tools run in separate processes and require Python 3.
---
![Packages and optional modules](screenshots/packages.png)

Select a command, type only its arguments and confirm twice. Use paths without spaces.

```text
Home → Packages  /  Preferences → Environment & Packages → Packages
/ → search → Enter    ↑ ↓ → inspect    Space → mark multiple
S → Student (Arduino + Hex)    E → Senior (debug + probes + analysis + ARM + Hex)
I → Enter → download tool.py → SHA-256 → packages/installed.toml
Enter → open installed tool → ↑ ↓ command → arguments → Enter → Enter
Esc → catalog    D → Enter → remove unchanged managed files only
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
