---
id: "1-1-blink"
title: "Lesson 1.1: Blink & Digital Output"
track: "guided-learning"
module: 1
module_title: "First Signals (Digital I/O)"
step: 1
duration_min: 7
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["0-3-navigation"]
playground_example: "blink"
sim_project: "1-1-blink.lsim"
verify: "compile"
objectives:
  - "Explain the difference between setup() and loop()"
  - "Set a digital pin as an OUTPUT and switch it HIGH and LOW"
  - "Change the timing and build without errors"
---
Every sketch has two functions. `setup()` runs once after a reset. `loop()` runs after it, again and again, until the power goes off.

```cpp title="Blink.ino"
const int LED = LED_BUILTIN;
int state = LOW;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  state = !state;
  digitalWrite(LED, state);
  Serial.print("led:");
  Serial.println(state);
  delay(500);
}
```

## Predict

:::predict
You delete the line `delay(500);` and run the sketch. What do your eyes see?
---
An LED that seems to be always on, but a little dimmer. It still switches, thousands of times per second. That is too fast for your eyes.
:::

## Run

:::lab
Run Blink. Then make it blink at least twice as fast.
:::

:::mode playground
Press **Upload / Run** and watch the LED on pin 13.
:::
:::mode sim
1. Download the circuit and open it in the simulator with **File → Open**.
2. In `lowlvl-cli`, press [[Alt+P]] and choose the board marked `[SIM]`.
3. Open a new sketch with [[Ctrl+N]], paste the code and press [[Ctrl+U]].

The circuit has an LED on pin 13 and a 220 Ω resistor.
:::
:::mode hardware
1. Connect the board, press [[Alt+P]] and choose it.
2. Open a new sketch with [[Ctrl+N]], paste the code and press [[Ctrl+U]].

`LED_BUILTIN` is a small LED on the board itself. You need no wires.
:::

## Investigate

- `pinMode(LED, OUTPUT)` lets the pin drive a voltage. Without it, the LED stays dark or glows weakly.
- `digitalWrite(LED, HIGH)` puts the pin at 5 V on an UNO. `LOW` puts it at 0 V.
- `state = !state` turns LOW into HIGH and HIGH into LOW.

:::check Why is pinMode() in setup() and not in loop()?
(x) Once is enough :: A pin keeps its mode until you change it or the board resets.
( ) loop() cannot call pinMode() :: It can. It would only repeat work that is already done.
( ) It must run after digitalWrite() :: It is the other way round: set the mode first.
:::

## Modify

Make the LED blink at least twice as fast.

:::hint 1
Which line decides how long the LED stays in one state?
:::
:::hint 2
Change the number in `delay(500)`. It is a time in milliseconds.
:::
:::hint 3
```cpp title="Solution"
const int LED = LED_BUILTIN;
int state = LOW;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  state = !state;
  digitalWrite(LED, state);
  Serial.print("led:");
  Serial.println(state);
  delay(250);
}
```
:::

## Make

Give the LED a heartbeat: two short flashes, then a longer pause.

:::check
- [ ] The LED blinks at least twice as fast
- [ ] The sketch builds with 0 errors
- [ ] Your heartbeat has two flashes and a pause
:::

:::deep-dive
See [Digital I/O in the language reference](wiki:reference/language-reference). For blinking without `delay()`, go on to [Level 5 of the Learning Roadmap](wiki:roadmap/level-5).
:::
