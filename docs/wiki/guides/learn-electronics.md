---
title: Learn Embedded Electronics & Tutorials
description: Sensors and actuators, Ohm's law, pull-ups, PWM and five step-by-step tutorials from Blink to an I2C scanner.
---
> [!TIP] Learning from the start?
> The [Learning Roadmap](wiki:roadmap/start) teaches these topics step by step, with exercises that check your work. This page stays as a quick read.

How a microcontroller senses and controls the world, the few formulas you really need, and five tutorials that build on each other. The [Arduino Learn hub](https://docs.arduino.cc/learn/) goes further into each topic.

## Inputs, outputs and the microcontroller

A microcontroller reads **sensors** through its input pins and drives **actuators** through its output pins. A digital pin is either `HIGH` (near the supply voltage) or `LOW` (near 0 V). An analog input measures a voltage and turns it into a number. Your sketch runs `setup()` once and then `loop()` again and again, reading inputs and updating outputs each time.

Check your board's logic voltage before you wire anything. Most AVR boards use 5 V. ESP32, RP2040, STM32 and most XIAO boards use 3.3 V, and 5 V on one of their pins can damage them.

## Ohm's law and LED resistors

Voltage, current and resistance are linked: **V = I × R**. An LED needs a series resistor so the current stays in its safe range.

```text
R = (Vsupply − Vled) / Iled
  = (5 V − 2.0 V) / 0.010 A = 300 Ω  → use 330 Ω
  = (3.3 V − 2.0 V) / 0.005 A = 260 Ω → use 270 Ω or 330 Ω
```

Red LEDs drop about 2 V, blue and white about 3 V. Keep each pin well under its maximum current: about 20 mA on an Uno and much less on 3.3 V boards.

## Pull-up and pull-down resistors

An input pin that is connected to nothing "floats" and reads random values. A pull-up resistor holds it `HIGH` until a button connects it to ground. Most boards have one built in.

```cpp
pinMode(2, INPUT_PULLUP);   // button between pin 2 and GND
bool pressed = digitalRead(2) == LOW;   // LOW means pressed
```

With a pull-down resistor (often 10 kΩ to GND), the button connects the pin to the supply and pressed reads `HIGH`.

## PWM: analog from digital

A digital pin can only be fully on or off. Switching it quickly and changing the fraction of time it stays on (the **duty cycle**) makes an LED look dimmer or a motor run slower. `analogWrite(pin, 0…255)` sets that fraction on PWM-capable pins.

## Debug with Serial and the Braille Plotter

Print what your sketch sees. Text goes to **3: Serial**. Numbers separated by commas or spaces are drawn as live traces in **4: Plotter**, so you can watch a sensor change while you test.

```cpp
Serial.begin(115200);
Serial.print(raw); Serial.print(','); Serial.println(filtered);
```

## How libraries work

A library is reusable code with a header you `#include`. Open **5: Libs & Pkgs**, type a name such as `servo`, and lowlvl-cli searches the whole Arduino Library Registry. Nothing downloads until you confirm with [[Y]]. Press [[A]] to insert the matching `#include` line into the open sketch.

## Tutorial 1: Blink an LED

Wire an LED and a 330 Ω resistor in series from pin 13 to GND (the long LED leg goes to the pin). Or use the board's built-in LED.

```cpp
void setup() { pinMode(LED_BUILTIN, OUTPUT); }
void loop() {
  digitalWrite(LED_BUILTIN, HIGH); delay(500);
  digitalWrite(LED_BUILTIN, LOW);  delay(500);
}
```

## Tutorial 2: Pushbutton with debounce

A button's contacts bounce for a few milliseconds, so one press can look like several. Accept a change only when it has been stable for a short time.

```cpp
const int BUTTON = 2;
int stable = HIGH, last = HIGH;
unsigned long changed = 0;
void setup() { pinMode(BUTTON, INPUT_PULLUP); pinMode(LED_BUILTIN, OUTPUT); }
void loop() {
  int now = digitalRead(BUTTON);
  if (now != last) { changed = millis(); last = now; }
  if (millis() - changed > 30 && now != stable) {
    stable = now;
    if (stable == LOW) digitalWrite(LED_BUILTIN, !digitalRead(LED_BUILTIN));
  }
}
```

## Tutorial 3: Potentiometer voltage reader

Connect the outer legs of a 10 kΩ potentiometer to the supply and GND and the middle leg to `A0`. Open the Plotter to watch the voltage as you turn it.

```cpp
const float VREF = 5.0;   // 3.3 on 3.3 V boards
void setup() { Serial.begin(115200); }
void loop() {
  int raw = analogRead(A0);              // 0..1023 on AVR, 0..4095 on many 32-bit boards
  Serial.println(raw * VREF / 1023.0, 3);
  delay(20);
}
```

## Tutorial 4: Servo control with PWM

Servos need their own supply: power them from a separate 5 V source and connect its ground to the board's GND. Install **Servo** (or **ESP32Servo** on ESP32) from the Library & Package Manager.

```cpp
#include <Servo.h>
Servo arm;
void setup() { arm.attach(9); }
void loop() {
  int angle = map(analogRead(A0), 0, 1023, 0, 180);
  arm.write(angle);
  delay(15);
}
```

## Tutorial 5: I2C sensor scanner

I2C devices share two wires, SDA and SCL, and each has an address. This scanner lists every address that answers, which is the first thing to check when a sensor library says "not found".

```cpp
#include <Wire.h>
void setup() {
  Serial.begin(115200);
  Wire.begin();
  for (byte address = 1; address < 127; address++) {
    Wire.beginTransmission(address);
    if (Wire.endTransmission() == 0) {
      Serial.print("Found 0x");
      Serial.println(address, HEX);
    }
  }
}
void loop() {}
```

## Next steps

- [Board & hardware essentials](wiki:guides/board-hardware-essentials) for wiring and power safety.
- [Arduino & embedded C/C++ language reference](wiki:reference/language-reference) for every function used here.
- [STM32 & ARM Cortex-M programming](wiki:guides/stm32-arm-programming) when you move to 32-bit boards.
