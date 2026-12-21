---
title: Universal Hardware & Board Essentials
nav: Hardware essentials
description: Cables, ports, 3.3 V logic, bootloader recovery, battery power and antennas for Arduino, XIAO, ESP32, RP2040, STM32 and Teensy boards.
---
These lessons apply to every board lowlvl-cli supports. They are inspired by the [Seeed Studio XIAO ESP32C6 getting-started guide](https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/) and generalized for Arduino, XIAO, ESP32, RP2040, STM32 and Teensy boards. Always check your own board's pinout and datasheet.

## USB cables and ports

Many USB-C and micro-USB cables only carry power. With such a cable the board lights up, but no port appears and lowlvl-cli shows **No Board Connected**. Use a cable you know transfers data, plug it directly into the computer rather than a hub, then press [[R]] in the dialog to rescan.

| System | Where the port shows up | If nothing appears |
|---|---|---|
| macOS | `/dev/cu.usbmodem…` or `/dev/cu.usbserial…` | Try another cable and port. Boards with CH340 or CP210x chips can need the vendor driver. |
| Windows | `COM3`, `COM4` … in Device Manager → Ports | Install the CH340 or CP210x driver if the device shows a yellow warning. |
| Linux | `/dev/ttyACM0` or `/dev/ttyUSB0` | Add yourself to `dialout` (Debian, Ubuntu, Fedora) or `uucp` (Arch), then sign out and in again. |

```sh
# Linux: see which group owns the port, then join it.
ls -l /dev/ttyACM0
sudo usermod -aG dialout "$USER"     # use uucp on Arch-based systems
```

Some boards also need a reviewed udev rule. See [board detection](wiki:hardware/boards-drivers) for details.

## 3.3 V and 5 V logic

Classic AVR boards such as the UNO R3, Nano and Mega use 5 V logic. Most modern 32-bit boards use 3.3 V logic: ESP32-C3, C6 and S3, RP2040, SAMD21, nRF52840, STM32 and Teensy 4.x. Their GPIO and ADC pins are not 5 V tolerant unless the datasheet says so.

> [!CAUTION]
> Feeding 5 V into a 3.3 V pin can damage the chip permanently. Check every sensor's output voltage before wiring it.

| You connect | To a 3.3 V board | To a 5 V board |
|---|---|---|
| 3.3 V sensor | Direct | Usually fine for inputs; check the HIGH threshold |
| 5 V sensor output | Use a level shifter or a resistor divider | Direct |
| I²C at different voltages | Use a bidirectional I²C level shifter | Use a bidirectional I²C level shifter |

## Bootloader and recovery mode

If uploads fail, or the port disappears after a bad sketch, put the board into its bootloader. The ROM bootloader cannot be overwritten by your sketch, so this almost always works.

1. Hold the **BOOT** button (labeled `B`, `BOOT` or `BOOTSEL`).
2. While holding it, connect USB, or press and release **RESET**.
3. Release **BOOT**. A new port, or a USB drive on RP2040, appears.
4. Upload **Blink** with [[Ctrl+U]]. Press **RESET** afterward if the sketch does not start.

| Board family | Recovery button |
|---|---|
| ESP32-C3, C6, S3 (XIAO and DevKit) | `BOOT`, then `RESET` |
| RP2040 (XIAO, Pico) | `BOOTSEL` while plugging in |
| SAMD21 / nRF52840 (XIAO, Arduino) | Double-tap `RESET` |
| UNO R4, Nano ESP32 | Double-tap `RESET` |
| STM32 | `BOOT0` high, then `RESET` |
| Teensy | Press the program button |

## Power, batteries and antennas

Compact boards such as XIAO and many ESP32 modules can run from USB or a single 3.7 V LiPo cell soldered to the battery pads. Check the polarity markings (`+` and `-`) before soldering; reversed cells can destroy the charger.

- On battery power, the `5V` pin of many compact boards has no voltage, because it only passes USB power through. Power 5 V parts from USB or a boost converter.
- The board charges the cell while USB is connected. Use a cell with a protection circuit.
- To measure the battery, never connect it straight to an ADC pin. Use two equal resistors (for example 200 kΩ each) as a 1:2 divider, so the pin sees half the battery voltage:

```cpp title="BatteryVoltage.ino"
const int pin = A0;  // Divider midpoint: battery+ — R — A0 — R — GND

void setup() {
  Serial.begin(115200);
}

void loop() {
  uint32_t sum = 0;
  for (int i = 0; i < 16; i++) sum += analogReadMilliVolts(pin);  // ESP32 cores
  float volts = 2.0f * sum / 16 / 1000.0f;   // Undo the 1:2 divider.
  Serial.print("battery:");
  Serial.println(volts, 2);
  delay(1000);
}
```

On boards without `analogReadMilliVolts()`, use `analogRead()` and scale by the reference voltage and ADC resolution.

Wireless boards often have a small onboard antenna and a connector for an external one. Some, such as the XIAO ESP32-C6, select between them with an RF switch pin. Use the onboard antenna by default; switch only after attaching an external antenna, and check your board's documentation for the pin.

Next: understand [baud rates and the plotter](wiki:guides/braille-plotter), or go back to the [programming guide](wiki:guides/programming-guide).

Source: hardware lessons adapted from the [Seeed Studio Wiki](https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/). Seeed Studio and XIAO are trademarks of their owners. lowlvl-cli is not affiliated with them.
