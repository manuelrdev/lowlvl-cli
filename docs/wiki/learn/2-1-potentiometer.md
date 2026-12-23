---
id: "2-1-potentiometer"
title: "Lesson 2.1: Analog Signals & the ADC"
track: "guided-learning"
module: 2
module_title: "Sensing & Live Telemetry"
step: 1
duration_min: 8
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["1-1-blink"]
playground_example: "potentiometer"
sim_project: "2-1-potentiometer.lsim"
verify: "compile"
objectives:
  - "Read a voltage with analogRead()"
  - "Convert a reading of 0 to 1023 into volts"
---
A digital pin knows two values. An analog pin measures the values between them. The **ADC** (analog-to-digital converter) compares the voltage on the pin with 5 V and returns a number from 0 to 1023.

A **potentiometer** is a resistor with a sliding contact, the wiper. With its ends at 5 V and GND, the wiper gives any voltage in between.

## Predict

:::predict
The knob is in the middle. What does `analogRead(A0)` return, about?
---
About 512. The wiper gives half of 5 V, and half of 1023 is about 512. One step is 5 V / 1024, about 4.9 mV.
:::

## Run

:::lab
Run the sketch and turn the A0 knob from one end to the other.
:::

:::mode playground
Open the Serial window (`3`) and move the **A0** slider next to the virtual board.
:::
:::mode sim
Copy the sketch below and press [[Ctrl+U]] in `lowlvl-cli`. Then drag the knob in the simulator. `CH1` shows the voltage on the wiper.
:::
:::mode hardware
Connect the outer legs of a 10 kΩ potentiometer to 5 V and GND, and the middle leg to A0. Use 3.3 V instead of 5 V on boards that run at 3.3 V.
:::

```cpp title="Knob.ino"
const int SENSOR = A0;
float smooth = 0;

void setup() {
  Serial.begin(115200);
}

void loop() {
  int raw = analogRead(SENSOR);
  smooth = smooth * 0.9 + raw * 0.1;
  Serial.print("raw:");
  Serial.print(raw);
  Serial.print(" avg:");
  Serial.println(smooth);
  delay(50);
}
```

## Investigate

Leave the knob alone and watch `raw`. It still changes by a few steps. That is **noise**. The line with `smooth` keeps 90 % of the old value and adds 10 % of the new one, so `avg` is calmer but follows more slowly.

:::check analogRead(A0) returns 256 on an UNO. What is the voltage?
( ) 2.56 V :: The reading is a count, not hundredths of a volt.
(x) About 1.25 V :: 256 / 1023 × 5 V = 1.25 V, a quarter of the range.
( ) 0.256 V :: Multiply the share of the full range by 5 V.
:::

## Modify

Print the voltage as well, as a third value called `volts`.

:::hint 1
Divide the reading by its highest value, then multiply by the supply voltage.
:::
:::hint 2
Use `1023.0`, not `1023`. With two whole numbers, C drops the fraction.
:::
:::hint 3
```cpp
  Serial.print(" avg:");
  Serial.print(smooth);
  Serial.print(" volts:");
  Serial.println(raw / 1023.0 * 5.0);
```
:::

## Make

Turn on the LED on pin 13 while the voltage is above 3 V.

:::check
- [ ] The reading goes from about 0 to about 1023
- [ ] `volts` shows about 2.5 with the knob in the middle
- [ ] The LED switches near 3 V
:::

:::deep-dive
Other boards have other ranges and pins. See [Hardware Essentials](wiki:guides/board-hardware-essentials).
:::
