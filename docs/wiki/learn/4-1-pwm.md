---
id: "4-1-pwm"
title: "Lesson 4.1: PWM & Duty Cycle"
track: "guided-learning"
module: 4
module_title: "Signals, Memory & Hardware Design"
step: 1
duration_min: 9
difficulty: "intermediate"
modes: ["playground", "sim"]
prereqs: ["1-2-ohms-law", "2-1-potentiometer"]
playground_example: "fade"
sim_project: "4-1-pwm.lsim"
verify: "compile"
objectives:
  - "Set a duty cycle with analogWrite()"
  - "Measure frequency and pulse width in the Logic Analyzer"
---
`analogWrite()` does not make an analog voltage. It switches the pin on and off quickly. This is **PWM**, pulse-width modulation. The share of the time that the pin is on is the **duty cycle**. 0 is always off, 255 is always on.

On an UNO, PWM works on pins 3, 5, 6, 9, 10 and 11. Pin 9 switches at 490 Hz.

## Predict

:::predict
Pin 9 switches at 490 Hz. How long is one pulse with `analogWrite(9, 64)`?
---
About 0.5 ms. One period lasts 1 / 490 s = 2.04 ms. The pin is on for 64 of 255 parts of it, about 25 %: 2.04 ms × 0.25 = 0.51 ms.
:::

## Run

:::lab
Set pin 9 to a constant duty cycle of 25 %. Call `analogWrite()` inside `loop()`.
:::

:::mode playground
The starter sketch fades the LED on pin 9 up and down. Run it, then change it. The playground shows the brightness, but not the single pulses.
:::
:::mode sim
1. Write your sketch in `lowlvl-cli` and press [[Ctrl+U]].
2. Press `5` in the simulator for the Logic Analyzer.
3. Set the time per division to 1 ms.

The readout of `CH1` shows the frequency and the width of a pulse, for example `D9 PWM (490.2 Hz, 512 µs)`.
:::

## Investigate

The LED does switch off 490 times per second. Your eyes only see the average, so it looks dim. A motor behaves in the same way: it feels the average voltage.

:::check Which value gives a duty cycle of 75 %?
( ) 75 :: The scale ends at 255, not at 100. This is about 29 %.
(x) 191 :: 191 / 255 = 75 %.
( ) 750 :: The highest value is 255.
:::

## Modify

Replace the fade with a constant 25 %.

:::hint 1
You no longer need the variables `brightness` and `step`.
:::
:::hint 2
25 % of 255 is about 64.
:::
:::hint 3
```cpp title="Solution"
void setup() {
  pinMode(9, OUTPUT);
}

void loop() {
  analogWrite(9, 64);
  delay(100);
}
```
:::

## Make

Step through 0, 25, 50, 75 and 100 %, one second each. Does 50 % look half as bright as 100 %?

:::check
- [ ] The duty cycle stays at 25 %
- [ ] You measured about 490 Hz and about 0.5 ms, if you use the simulator
- [ ] You compared five steps of brightness
:::

:::deep-dive
[Level 5](wiki:roadmap/level-5) uses PWM for a fan. [Level 6](wiki:roadmap/level-6) sets the timer yourself.
:::
