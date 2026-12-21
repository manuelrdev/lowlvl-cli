---
title: Supported Boards & USB Drivers
nav: Boards & USB Drivers
description: Which boards work, how to install their cores, and how to get a board's USB port recognized on each system.
---
## Which boards work

<!-- board-cards -->

Every board that arduino-cli supports, which is every board the Arduino IDE 2 supports: official Arduino boards, ESP32 and ESP8266, Seeed XIAO, Raspberry Pi Pico, STM32, Teensy and hundreds more from third-party cores.

The **Boards Manager** ([[Ctrl+Shift+B]] / [[Alt+B]]) has ★ presets that add the right download source and install the core in one step:

![Boards Manager](screenshots/boards.png)

| Preset | Covers |
|---|---|
| Arduino AVR | Uno R3, Nano, Mega 2560, Leonardo, Micro |
| Arduino UNO R4 | UNO R4 Minima, UNO R4 WiFi |
| Espressif ESP32 | ESP32, S2, S3, C3, C6 dev kits; **Seeed XIAO ESP32-C3 / S3 / C6**; Arduino Nano ESP32 |
| Espressif ESP8266 | NodeMCU, Wemos D1 mini |
| Seeed XIAO SAMD21 | Seeed XIAO SAMD21 |
| Raspberry Pi Pico / RP2040 | Pico, Pico W, and other RP2040/RP2350 boards (Earle Philhower's core) |
| STM32 | Nucleo, Blue Pill, Black Pill (STM32duino) |
| Teensy | Teensy 3.x and 4.x (PJRC) |

![Library & Package Manager with the Libraries section and the Details pane](screenshots/libraries.png)

Boards Manager starts with installed platforms only. Press [[/]] to search the full local catalog, then Enter for online discovery. Press Esc to clear search. Use **+ Import Custom Board** for an unlisted definition.

Espressif devices sharing USB 303A:1001 can use different chips. Let detection settle for at least 1.5 seconds. With the port free, a local esptool probe can identify ESP32-S3 or ESP32-C6. Silicon alone cannot identify a carrier. Confirm XIAO-ESP32-S3, XIAO-ESP32-C6 or the appropriate generic module once with the correct port selected. The portable app remembers a serial-number match in `config/known-boards.toml`.

Verify and Upload use the detected target for that port ahead of stale project settings. A chip mismatch can trigger one corrected build and upload. Check the active port and board name before retrying manually. An Arduino UNO R4 WiFi uses the Renesas UNO core. ESP32 cores use the Espressif package manager and skip Arduino connectivity firmware checks.

See [the XIAO setup guide](wiki:guides/programming-start) for available indexes and example projects. A core is installed once per board family and kept in `arduino-data/` in your [Developer folder](wiki:installation/developer-folder).

> [!TIP]
> After installing a core, pick your board with **Select Board & Port** ([[Alt+P]]). Boards with a native USB chip (UNO R4, ESP32-S3, RP2040…) are usually recognized automatically when plugged in.

## Why local commands can run offline

The portable configuration keeps your registered board URLs in `arduino-data/arduino-cli.yaml`. For detection and compilation, lowlvl-cli generates `cache/arduino-local.yaml` with only the indexes already on disk. This prevents a missing Seeed or RP2040 index from triggering downloads when working on ESP32. An explicit index refresh uses the full configuration. After an installation, the next command picks up the new index automatically.

## Getting the port to show up

When you plug in a board, a **serial port** should appear: `COM3` on Windows, `/dev/cu.usbmodem…` on macOS, `/dev/ttyACM0` or `/dev/ttyUSB0` on Linux. If it doesn't, it's almost always one of three things: the cable, a driver, or (on Linux) permissions.

> [!WARNING] Try another cable first
> Many USB cables, especially those that came with power banks and gadgets, only carry power. A board on a charge-only cable lights up but never shows a port. Also try a port directly on the computer, not on a hub.

::: tabs
@@ Windows
Open **Device Manager → Ports (COM & LPT)** while plugging the board in to see its COM number.

| Chip / board | Driver |
|---|---|
| UNO R3/Mega (16U2), Leonardo/Micro, UNO R4, Nano ESP32, ESP32-S2/S3/C3/C6 native USB, RP2040, Teensy | built into Windows 10/11, nothing to install |
| CH340 / CH341 / CH9102 (most clones, many ESP32/ESP8266 boards) | usually installed by Windows Update; otherwise WCH's CH341SER driver |
| CP2102 / CP2104 (NodeMCU, many ESP32 DevKits) | Silicon Labs "CP210x Universal Windows Driver" |
| FTDI FT232R (older boards, USB-serial adapters) | FTDI VCP driver, usually from Windows Update |

**UNO R4 shows as "Unknown device"?** Install the *Arduino UNO R4* core once from the Boards Manager; it includes the signed driver files. In bootloader mode (double-tap reset) the R4 uses a separate interface that arduino-cli handles, so don't replace its driver with Zadig.

A yellow ⚠ next to a clone board's port often means a counterfeit chip that the newest vendor driver refuses. Rolling back to an older driver usually fixes it.
@@ macOS
Boards appear as `/dev/cu.*` (for example `/dev/cu.usbmodem1101` or `/dev/cu.usbserial-110`). lowlvl-cli only lists the `cu.` devices, which are the right ones for uploading. No permissions are needed.

| Chip / board | Driver |
|---|---|
| Native USB boards (UNO R4, Leonardo, ESP32-S3/C3, RP2040, Teensy, 16U2) | built in |
| CH340 / CH9102 | built into macOS 11 and later. If ports appear twice, remove old WCH drivers |
| CP210x | built into macOS 11 and later |
| FTDI | built in |

Still nothing? Check *System Information → USB* to see whether the Mac sees the board at all.
@@ Linux
Boards appear as `/dev/ttyACM0` (native USB) or `/dev/ttyUSB0` (USB-serial chips). Drivers are built into the kernel. What's needed is **permission**:

| Distro | Serial group |
|---|---|
| CachyOS, Arch, Manjaro | `uucp` |
| Fedora, Ubuntu, Debian, Mint, Raspberry Pi OS | `dialout` |

The installer adds you to the right group and installs udev rules, after asking. Group changes take effect after you **log out and back in**. To do it by hand:

```sh
sudo usermod -aG dialout "$USER"     # uucp on Arch/CachyOS
```

Check with `id -nG`; the group should be listed.

**The port appears for a second, then disappears (Ubuntu, CH340 boards):** the `brltty` braille-display service grabs the adapter. If you don't use a braille display, remove it: `sudo apt remove brltty`.

**Uploads fail right after plugging in, or the first lines are missing:** ModemManager is probing the board. The installer's udev rules stop that. Without them: `sudo systemctl disable --now ModemManager` (if you don't use a mobile-broadband modem).
:::

## Recognized automatically

When a board with a known USB ID is plugged in, lowlvl-cli fills in the board and port for you. This works for most boards with their own USB chip: Arduino UNO R3 and R4, Mega, Leonardo, Nano Every, Nano ESP32, Nano 33 and Nano RP2040 Connect, MKR and Zero boards, Seeed XIAO SAMD21, nRF52840 and RP2040, Raspberry Pi Pico and Pico 2, ESP32-S3/C3/C6 boards with native USB, and STM32 Nucleo boards. Boards behind a generic USB-serial chip (CH340, CP2102, FTDI) all look alike to the computer, so for those, set the board once with [[Alt+P]] or in the project's `lowlvl.toml`.

## Raspberry Pi and other small computers

lowlvl-cli runs well on a Raspberry Pi 4 or 5 with the 64-bit OS: use the installer, or the `aarch64-unknown-linux-musl` archive. Compiling for ESP32 is the slow part, not lowlvl-cli; on a Pi with 1–2 GB of RAM, add swap before building ESP32 sketches.

You can also leave the Pi next to your board and connect over SSH: everything, including the Serial Monitor and Plotter, works the same in an SSH session.
