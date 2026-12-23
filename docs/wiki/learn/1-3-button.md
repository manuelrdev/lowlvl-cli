---
id: "1-3-button"
title: "Lesson 1.3: Inputs, INPUT_PULLUP & Debouncing"
track: "guided-learning"
module: 1
module_title: "First Signals (Digital I/O)"
step: 3
duration_min: 9
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["1-1-blink"]
playground_example: "button"
sim_project: "1-3-button.lsim"
verify: "compile"
objectives:
  - "Read a button with the built-in pull-up resistor"
  - "Explain why a pressed button reads LOW"
  - "Count one press as one press"
---
A button connects a pin to GND while you hold it. When you let go, the pin is connected to nothing. It **floats** and reads random values.

`INPUT_PULLUP` switches on a resistor inside the chip that pulls the pin to 5 V. Now the open button reads `HIGH`, and the pressed button reads `LOW`.

## Predict

:::predict
A sketch toggles an LED each time the pin changes from `HIGH` to `LOW`. You press the button once. How often does the LED toggle?
---
Often more than once. The metal contacts **bounce**: they open and close several times within a few milliseconds. The sketch sees each bounce as a new press.
:::

## Run

:::lab
Run the sketch, then use the button on pin 2 to switch the LED on and off again.
:::

:::mode playground
Press **pin 2** next to the virtual board and hold it for a moment.
:::
:::mode sim
Copy the sketch below, press [[Ctrl+U]] in `lowlvl-cli`, then click the button in the simulator.
:::
:::mode hardware
Connect a button between pin 2 and GND. It needs no resistor. Copy the sketch below and press [[Ctrl+U]].
:::

```cpp title="Button.ino"
const int BUTTON = 2;
const int LED = 13;
bool ledOn = false;
int lastReading = HIGH;
int stableState = HIGH;
unsigned long lastChange = 0;

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  pinMode(LED, OUTPUT);
}

void loop() {
  int reading = digitalRead(BUTTON);
  if (reading != lastReading) {
    lastChange = millis();
  }
  if (millis() - lastChange > 30 && reading != stableState) {
    stableState = reading;
    if (stableState == LOW) {
      ledOn = !ledOn;
      digitalWrite(LED, ledOn);
    }
  }
  lastReading = reading;
}
```

## Investigate

`millis()` returns the time since the start. Each change stores a new `lastChange`. Only a reading that has not changed for 30 ms counts.

:::check What does digitalRead(2) return while you hold the button?
( ) HIGH :: That is the open button. The pull-up holds the pin at 5 V.
(x) LOW :: The button connects the pin to GND, which is stronger than the pull-up.
( ) A random value :: Only a floating pin does that. The pull-up prevents it.
:::

## Modify

Make the LED light up only **while** you hold the button.

:::hint 1
You no longer need `ledOn`. The state of the button says it all.
:::
:::hint 2
Pressed is `LOW`, but the LED needs `HIGH`. Use `!`.
:::
:::hint 3
```cpp
if (millis() - lastChange > 30 && reading != stableState) {
  stableState = reading;
  digitalWrite(LED, !stableState);
}
```
:::

## Make

In the simulator, change `INPUT_PULLUP` to `INPUT` and flash again. Read the banner: it names the floating pin and the fix. Then change it back.

:::check
- [ ] One press toggles the LED exactly once
- [ ] The LED follows the button in your changed version
- [ ] You can explain why pressed means `LOW`
:::

:::deep-dive
[Hardware Essentials](wiki:guides/board-hardware-essentials) explains pins and voltages. Exercise `l5-debounce` in [Level 5](wiki:roadmap/level-5) checks your own debounce code.
:::
