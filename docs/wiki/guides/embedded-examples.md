---
title: Embedded firmware labs
nav: Embedded firmware labs
description: Start with simulated signals. Replace them with calibrated readings at a known sample interval.
---
## Arduino Blink

```cpp
// Home → New / Edit Arduino Sketch → Blink/Blink.ino
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);
}
void loop() {
  static unsigned long n = 0;
  static unsigned long next = 0;
  if ((long)(millis() - next) < 0) return;
  next += 10;
  digitalWrite(LED_BUILTIN, (n / 50) % 2);
  float wave = sin(2.0 * PI * (n % 20) / 20.0);
  Serial.print("V:");
  Serial.print(1.65 + wave + (n % 2 ? 0.01 : -0.01), 3);
  Serial.print(" mA:");
  Serial.println(5.0 + wave, 3);
  ++n;
}
```

```text
Ctrl+S → Alt+P → board + port → Ctrl+R (verify) → Ctrl+U (upload)
Ctrl+Shift+M → 115200 baud → V:1.640 mA:5.000
Packages → lowlvl-mod-memhex → hexlify serial.log → 56 3a 31 2e ...
```

## Oscilloscope controls

Place cyan A and amber B on matching edges. The shaded span shows one period. Timing uses sample arrival times, which can include USB delays.

```text
Ctrl+Shift+L → p → Braille Plotter
Minimal → Advanced → axes + grid + cursors → 10000 µs/sample
Space → pause → wheel over glitch → drag to pan → R to reset
A → ←/→ → B → ←/→     Δt ≈ 200 ms → 1/0.2 s = 5 Hz
CH1 = V, CH2 = mA     Vpp ≈ 2 V, Ipeak ≈ 6 mA
1..4 → traces    T → trigger    [ ] → threshold    D → logic
```

## FreeRTOS / Zephyr

```cpp
// FreeRTOS task, INCLUDE_uxTaskGetStackHighWaterMark = 1
Serial.print("TASK,uart,Running,");
Serial.println(uxTaskGetStackHighWaterMark(NULL));
```

```text
Packages → lowlvl-mod-rtos → I → Enter → Alt+R → tasks tasks.csv
TASK,uart,Running,12
QUEUE,samples,Ready,8
MUTEX,bus,Locked,uart

FreeRTOS watermark ≤ 16 words → CHECK STACK (heuristic)
Zephyr → export the same CSV format, convert bytes to stack words
Repeat under peak load → compare minimum free words → inspect call stack
configCHECK_FOR_STACK_OVERFLOW = 2 → implement vApplicationStackOverflowHook
OpenOCD + RTOS support → threads firmware.elf 3333 → stack firmware.elf 3333
```

## CMSIS-SVD

The bit calculator changes a local copy. Check the device manual before reading registers with side effects.

```text
Packages → lowlvl-mod-memhex → I → Enter → Alt+H
svd stm32f4.svd GPIOA.MODER 0x00000001 → MODER0 = 1
flip 0x00000001 1 → 0x00000003
live 0x20000000 3333 → RAM via local GDB server (check memory map)
fault 0x02000000 0x40000000 → Division by zero → inspect stacked PC
```

## Split editor and build output

```cpp
// sensor.hpp
#pragma once
#include <cstdint>
constexpr float volts(uint16_t raw) {
    return 3.3f * (raw & 0x0fff) / 4095.0f;
}
```

```cpp
// sensor.cpp
#include "sensor.hpp"
#include <cassert>
int main() {
    assert(volts(0) == 0);
    assert(volts(4095) > 3.29f);
    assert(volts(0xffff) == volts(4095));
}
```

```text
Ctrl+O → sensor.hpp → Ctrl+O → sensor.cpp → F4
Tab / Shift+Tab → Ctrl+S in each file → sensor.cpp → Upload/Run
exit 0 → change first assertion to volts(0) == 1 → run again → assertion failure
```

![Split editor and build output](screenshots/studio.png)
