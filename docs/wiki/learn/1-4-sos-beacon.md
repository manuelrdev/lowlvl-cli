---
id: "1-4-sos-beacon"
title: "Lesson 1.4: Mini-Project: SOS Beacon"
track: "guided-learning"
module: 1
module_title: "First Signals (Digital I/O)"
step: 4
duration_min: 10
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["1-2-ohms-law", "1-3-button"]
playground_example: "sos"
sim_project: "1-4-sos-beacon.lsim"
verify: "compile"
objectives:
  - "Combine a button and an LED in one sketch"
  - "Use a function and an array to avoid repeated code"
---
SOS in Morse code is three short, three long and three short flashes. A long flash lasts three times as long as a short one.

## Predict

:::predict
The function `pulse(1)` makes a short flash and `pulse(3)` a long one. How many calls does one SOS need?
---
Nine: three short, three long, three short. A loop over the text `"..."` or `"---"` makes the calls for you.
:::

## Run

:::lab
The starter sketch sends SOS all the time. Change it so that it waits for a press on pin 2.
:::

:::mode playground
Run the starter sketch first. Then change `setup()` and `loop()` and run it again. Hold **pin 2** for a moment to send the signal.
:::
:::mode sim
The circuit has a button on D2, an LED on D13 and a scope probe on `CH1`. After a press, the Logic Analyzer (`5`) shows the nine pulses. Set the time per division to 500 ms.
:::
:::mode hardware
Connect a button between pin 2 and GND. The built-in LED on pin 13 is your beacon.
:::

## Investigate

This is the part that makes the signal:

```cpp
void letter(const char* code) {
  for (int i = 0; code[i] != 0; i++) {
    pulse(code[i] == '-' ? 3 : 1);
  }
  delay(2 * UNIT);
}
```

:::check When does the for loop stop?
( ) After three turns :: It would also work for a letter with one or five signs.
(x) At the 0 at the end of the text :: C ends every text with a zero byte, and `code[i] != 0` finds it.
( ) When you release the button :: This function knows nothing about the button.
:::

## Modify

Send SOS only after a press.

:::hint 1
Two things are missing: a pin mode for the button, and a condition around the signal.
:::
:::hint 2
Use `pinMode(2, INPUT_PULLUP)` in `setup()`. In `loop()`, test `digitalRead(2) == LOW`.
:::
:::hint 3
```cpp title="Solution"
const int BUTTON = 2;
const int LED = 13;
const int UNIT = 200;

void pulse(int units) {
  digitalWrite(LED, HIGH);
  delay(units * UNIT);
  digitalWrite(LED, LOW);
  delay(UNIT);
}

void letter(const char* code) {
  for (int i = 0; code[i] != 0; i++) {
    pulse(code[i] == '-' ? 3 : 1);
  }
  delay(2 * UNIT);
}

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  pinMode(LED, OUTPUT);
}

void loop() {
  if (digitalRead(BUTTON) == LOW) {
    letter("...");
    letter("---");
    letter("...");
  }
}
```
:::

## Make

Send your initials instead. Look up their Morse code and call `letter()` for each one.

:::check
- [ ] The LED stays dark until you press the button
- [ ] One press sends three short, three long and three short flashes
- [ ] The simulator shows no fault banner, if you use it
:::

:::deep-dive
Text and arrays in C are the subject of [Level 4 of the Learning Roadmap](wiki:roadmap/level-4).
:::
