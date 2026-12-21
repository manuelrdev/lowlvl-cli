---
title: STM32 & ARM Cortex-M Programming Guide
nav: STM32 & ARM Cortex-M Guide
description: Clocks, GPIO, interrupts, timers, ADC with DMA, UART, I2C, SPI and SWD debugging on STM32 boards with lowlvl-cli.
---
A practical path from your first STM32 blink to timers, DMA and SWD debugging, using lowlvl-cli. For deeper reading, the [DeepBlue Embedded STM32 tutorials](https://deepbluembedded.com/stm32-arm-programming-tutorials/) and ST's reference manuals cover every peripheral register by register.

## Which board?

| Board | MCU | Good for |
|---|---|---|
| Blue Pill | `STM32F103C8` (Cortex-M3, 72 MHz, 64 KB flash) | Cheap first board. Needs an ST-Link or a USB-serial adapter to upload. |
| Black Pill | `STM32F401CC` / `STM32F411CE` (Cortex-M4F, 84–100 MHz) | Native USB, a floating-point unit and more RAM. |
| Nucleo-64 | `STM32F446RE`, `STM32G431RB`, `STM32L476RG`… | A built-in ST-Link: plug in one USB cable and upload or debug. |

Many Blue Pill boards carry clone chips. If uploads fail with an ID error, the chip is probably not a genuine `STM32F103`.

## Set up STM32duino

1. Open **5: Libs & Pkgs** → **2: Packages**, search for `stm32`, and press [[Enter]] on **STM32 MCU based boards**. lowlvl-cli opens the Boards Manager and asks before downloading anything. Press [[Y]].
2. Pick your board in Code Studio, for example `STMicroelectronics:stm32:GenF1` for a Blue Pill.
3. Optional: install the **STM32 ST-Link / OpenOCD Pack** from the same Packages list. Its `probe` command checks that the ST-Link is connected, and `targets` prints the OpenOCD configuration for your STM32 family.

```bash
arduino-cli core install STMicroelectronics:stm32 \
  --additional-urls https://github.com/stm32duino/BoardManagerFiles/raw/main/package_stmicroelectronics_index.json
```

## Clocks (RCC)

Every peripheral runs from a clock tree managed by the Reset and Clock Control (RCC) block. A crystal (HSE) or the internal oscillator (HSI) feeds a PLL that multiplies it up to the system clock. STM32duino configures the clock tree for you, so `F_CPU` and `millis()` are correct. Peripherals on the slower APB1 bus get half the system clock on many parts, which matters when you calculate timer and UART rates.

```cpp
void setup() {
  Serial.begin(115200);
  Serial.print("SystemCoreClock = ");
  Serial.println(SystemCoreClock);   // e.g. 72000000 on a Blue Pill
}
void loop() {}
```

## GPIO: push-pull and open-drain

Push-pull drives the pin both high and low and suits LEDs and logic signals. Open-drain only pulls low and lets a resistor pull the line high, so several devices can share one wire, as on I2C.

```cpp
const int LED = PC13;            // Blue Pill LED: lit when the pin is LOW
void setup() {
  pinMode(LED, OUTPUT);          // push-pull
  pinMode(PA0, INPUT_PULLUP);    // button to GND
  pinMode(PB6, OUTPUT_OPEN_DRAIN);
}
void loop() {
  digitalWrite(LED, digitalRead(PA0) == LOW ? LOW : HIGH);
}
```

## External interrupts (EXTI)

The EXTI controller turns a pin edge into an interrupt. Keep the handler short: set a flag and do the work in `loop()`. Lines are shared by pin number, so `PA1` and `PB1` cannot both use an interrupt.

```cpp
volatile bool pressed = false;
void onPress() { pressed = true; }
void setup() {
  Serial.begin(115200);
  pinMode(PA0, INPUT_PULLUP);
  attachInterrupt(digitalPinToInterrupt(PA0), onPress, FALLING);
}
void loop() {
  if (pressed) { pressed = false; Serial.println("pressed"); }
}
```

## Timers, PWM and input capture

General-purpose timers count clock ticks. A prescaler divides the clock, and the auto-reload value sets the period. The same timer can generate PWM on its channels or capture the time of an input edge to measure a frequency.

```cpp
HardwareTimer *t = new HardwareTimer(TIM2);
void tick() { digitalToggle(PC13); }
void setup() {
  pinMode(PC13, OUTPUT);
  t->setOverflow(2, HERTZ_FORMAT);   // interrupt twice per second
  t->attachInterrupt(tick);
  t->resume();
  analogWriteFrequency(20000);       // 20 kHz PWM, quiet for motors
  analogWrite(PA8, 128);             // 50 % duty on TIM1 channel 1
}
void loop() {}
```

## ADC and DMA

The ADC converts a voltage between 0 V and 3.3 V into a 12-bit number (0–4095). Reading many samples one by one keeps the CPU busy. DMA copies each result into memory by itself, which keeps sampling steady while your code runs. Start with `analogRead()`, then move to the HAL's `HAL_ADC_Start_DMA()` when you need a fixed sample rate.

```cpp
void setup() {
  Serial.begin(115200);
  analogReadResolution(12);
}
void loop() {
  int raw = analogRead(PA1);
  Serial.println(raw * 3.3f / 4095.0f, 3);   // volts, for the Braille Plotter
  delay(10);
}
```

Open the **4: Plotter** tab to watch the voltage live.

## UART, I2C and SPI

| Bus | Wires | Typical use |
|---|---|---|
| UART | TX, RX (+ GND) | Serial Monitor, GPS modules, other MCUs |
| I2C | SDA, SCL with pull-ups | Sensors, small displays, EEPROM |
| SPI | SCK, MOSI, MISO, CS | Fast displays, SD cards, radios |

```cpp
HardwareSerial Serial2(PA3, PA2);   // RX, TX on USART2
#include <Wire.h>
#include <SPI.h>
void setup() {
  Serial2.begin(9600);
  Wire.begin();                     // PB7 = SDA, PB6 = SCL on a Blue Pill
  SPI.begin();                      // PA5 = SCK, PA6 = MISO, PA7 = MOSI
}
void loop() {}
```

To check a bus you can't see, export a capture from a logic analyzer as CSV and decode it with the **Logic & Protocol Decoders** package: `uart FILE.csv 9600`, `i2c FILE.csv` or `spi FILE.csv`.

## Flash, RAM and SWD debugging

- After **Verify**, open the **Firmware Memory Inspector** from Home to see how much flash and RAM each symbol uses.
- With an ST-Link on the SWD pins (SWDIO, SWCLK, GND, 3.3 V), set **Preferences → Embedded & Probes → Probe backend** to `probe-rs` or `OpenOCD`. The **Probes / RTT / SWO** and **RTOS/GDB** packages add RTT streaming, halting and stepping.
- A HardFault usually means a bad pointer, a stack overflow or an unaligned access. The **Hex/Mem/SVD** package decodes the CFSR and HFSR fault registers: `fault CFSR [HFSR]`.

## Next steps

- [Embedded examples](wiki:guides/embedded-examples) for ready-to-run sketches.
- [Arduino & embedded C/C++ language reference](wiki:reference/language-reference) for every function used above.
- [Learn embedded electronics](wiki:guides/learn-electronics) for resistors, pull-ups and PWM.
