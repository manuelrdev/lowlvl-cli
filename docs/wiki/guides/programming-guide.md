---
title: Programming Introduction
description: Learn the parts of a sketch, variables, control flow and the core Arduino functions with copy-paste examples.
---
> [!TIP] Learning from the start?
> The [Learning Roadmap](wiki:roadmap/start) teaches these topics step by step, with exercises that check your work. This page stays as a quick read.

This guide teaches the basics of the Arduino language, which is C++ with a set of helper functions for pins, time and communication. It is based on the official [Arduino language reference](https://docs.arduino.cc/programming/) and written for lowlvl-cli. Paste each example into a new sketch (the **[+]** tab in Code Studio), verify with [[Ctrl+R]] and upload with [[Ctrl+U]].

## The shape of a sketch

Every sketch has two functions. `setup()` runs once after power-up or reset. `loop()` runs again and again until the board loses power.

```cpp title="Skeleton.ino"
#include <Arduino.h>   // Added for you in .ino files; needed in .cpp files.
#define LED_PIN LED_BUILTIN

// Runs once.
void setup() {
  pinMode(LED_PIN, OUTPUT);
  Serial.begin(115200);
}

// Runs forever.
void loop() {
  /* Your program goes here. */
}
```

`//` starts a comment that ends at the line end. `/* … */` can span lines. `#include` pulls in a library header. `#define` replaces a name with text before compiling; for typed values prefer `const`.

## Variables and types

A variable is a named box for a value. Choose the smallest type that fits, because small boards have little memory.

| Type | Holds | Use it for |
|---|---|---|
| `bool` | `true` or `false` | Flags such as `ledOn` |
| `uint8_t` / `byte` | 0 to 255 | Pin numbers, brightness |
| `int` | Whole numbers, 16-bit on AVR, 32-bit on ESP32 | Counters, `analogRead()` results |
| `uint32_t` / `unsigned long` | 0 to about 4.29 billion | Times from `millis()` and `micros()` |
| `float` | Numbers with decimals | Voltages, temperatures |
| `int values[4]` | A fixed list | Recent samples |
| `String` | Text that can grow | Quick messages; avoid in long-running loops |
| `char name[16]` | Fixed text buffer | Text on small boards without heap churn |

Pins use named constants. `HIGH` and `LOW` are the two digital levels. `INPUT`, `INPUT_PULLUP` and `OUTPUT` set a pin's mode. `LED_BUILTIN` is the board's built-in LED when it has one.

## Making decisions and repeating

```cpp title="ControlFlow.ino"
void setup() {
  Serial.begin(115200);
  for (int i = 0; i < 3; i++) {          // Repeat three times.
    Serial.println(i);
  }
}

void loop() {
  int reading = analogRead(A0);
  if (reading > 800) {                    // Comparison: > < >= <= == !=
    Serial.println("high");
  } else if (reading < 200 && reading > 0) {  // Boolean: && || !
    Serial.println("low");
  }
  switch (reading / 256) {                // Pick one case.
    case 0: Serial.println("quarter 1"); break;
    case 3: Serial.println("quarter 4"); break;
    default: break;
  }
  while (Serial.available() > 0) {        // Repeat while true.
    Serial.read();
  }
  delay(200);
}
```

Bitwise operators work on the individual bits of a number: `&` (and), `|` (or), `^` (xor), `~` (invert), `<<` and `>>` (shift). For example, `flags |= 1 << 3;` sets bit 3.

## Core functions

### Digital pins

```cpp
pinMode(2, INPUT_PULLUP);       // The pin reads HIGH until a button pulls it to GND.
pinMode(LED_BUILTIN, OUTPUT);
bool pressed = digitalRead(2) == LOW;
digitalWrite(LED_BUILTIN, pressed ? HIGH : LOW);
```

### Analog pins

```cpp
int raw = analogRead(A0);       // 0..1023 on 10-bit boards, up to 4095 at 12 bits.
analogReadResolution(12);       // Only on boards that support it.
analogWrite(5, 128);            // PWM: about half brightness on a PWM pin.
```

### Time

```cpp
unsigned long now = millis();   // Milliseconds since reset.
unsigned long us = micros();    // Microseconds since reset.
delay(100);                     // Pauses everything; avoid in responsive code.
```

### Math

```cpp
int percent = map(raw, 0, 1023, 0, 100);   // Rescale a range.
percent = constrain(percent, 0, 100);      // Keep it inside limits.
int smaller = min(percent, 50);
int larger = max(percent, 10);
```

### Interrupts

An interrupt runs a short function the moment a pin changes. Keep it tiny and mark shared variables `volatile`.

```cpp title="CountPulses.ino"
volatile uint32_t pulses = 0;
void onPulse() { pulses++; }

void setup() {
  Serial.begin(115200);
  pinMode(2, INPUT_PULLUP);
  attachInterrupt(digitalPinToInterrupt(2), onPulse, FALLING);
}

void loop() {
  noInterrupts();
  uint32_t n = pulses;
  interrupts();
  Serial.println(n);
  delay(500);
}
```

### Communication

`Serial` talks to the computer over USB. `print` and `println` come from the `Print` class, so the same calls work for displays and files.

```cpp
Serial.begin(115200);
Serial.print("temp:");
Serial.println(23.5, 1);        // One decimal place.
```

`Wire` talks to I²C sensors on two wires (SDA, SCL). `SPI` talks to faster devices with a clock, two data lines and a chip-select pin.

```cpp
#include <Wire.h>
Wire.begin();
Wire.beginTransmission(0x3C);   // Device address.
Wire.write(0x00);
Wire.endTransmission();
```

## Libraries you will meet

Install extra libraries in **Library Manager**. These come with most cores or are one search away.

| Library | What it does |
|---|---|
| `Wire` | I²C sensors, displays and expanders |
| `SPI` | Fast peripherals such as SD cards and TFT screens |
| `Servo` | Hobby servo position from 0 to 180 degrees (`ESP32Servo` on ESP32) |
| `WiFi` | Network access on boards with a radio, such as ESP32 and UNO R4 WiFi (`WiFiS3`) |
| `SD` | Reading and writing files on an SD card |
| `Stepper` | Simple stepper motor control |
| `LiquidCrystal` | Character LCDs such as 16×2 displays |

## Starter walkthroughs

Each of these opens from Examples ([[Opt+E]] / [[Alt+E]]). Run them in this order.

1. **Blink** turns the built-in LED on and off every half second. It proves that upload works.
2. **Button** lights the LED while a button on pin 2 is pressed. Wire the button between pin 2 and GND and use `INPUT_PULLUP`.
3. **AnalogReadSerial** prints the value of A0 ten times a second. Turn a potentiometer and watch [[Ctrl+3]].
4. **NonBlockingMillis** blinks without `delay()`, so the loop stays free for other work:

```cpp title="NonBlockingMillis.ino"
const unsigned long interval = 500;
unsigned long last = 0;
bool on = false;

void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  if (millis() - last >= interval) {   // Safe even when millis() wraps.
    last += interval;
    on = !on;
    digitalWrite(LED_BUILTIN, on);
  }
  // Other work runs here without waiting.
}
```

5. **PotentiometerLiveGraph** prints labeled numbers for the Braille Plotter. Open it, or paste this shorter version, and press [[Ctrl+4]].

```cpp title="LiveGraph.ino"
void setup() {
  Serial.begin(115200);
}

void loop() {
  int raw = analogRead(A0);
  Serial.print("raw:");
  Serial.print(raw);
  Serial.print(",volts:");
  Serial.println(raw * 3.3 / 1023.0, 3);
  delay(20);
}
```

For every function's parameters and return values, see the [language reference](wiki:reference/arduino-language). For six longer projects, see [Start programming](wiki:guides/programming-start).

Source: concepts adapted from the [Arduino Documentation](https://docs.arduino.cc/programming/). Arduino is a trademark of Arduino SA. lowlvl-cli is not affiliated with Arduino.
