---
id: "0-1-choose-your-lab"
title: "Lesson 0.1: Choose Your Lab"
track: "guided-learning"
module: 0
module_title: "Ready to Build"
step: 1
duration_min: 5
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: []
playground_example: "blink"
objectives:
  - "Choose where your sketches will run"
  - "Run a first sketch without installing anything"
---
A **sketch** is a small program for a microcontroller. In this course you write sketches and watch what they do. You can do that in three places, and you can change your mind in any lesson.

| Place | What you need | What it can show |
|---|---|---|
| Browser | Nothing | Pins, serial output and plots |
| Simulator | `lowlvl-sim`, a free program | Also voltage, current and burnt parts |
| Board | An Arduino UNO or similar, and a USB data cable | The real thing |

<!-- mode-picker -->

## Predict

:::predict
The sketch in the playground switches an LED, then waits 500 ms, again and again. How many times does the LED light up in 10 seconds?
---
About 10 times. The LED is on for 500 ms and off for 500 ms, so one full blink takes one second.
:::

## Run

:::lab
Open the playground and press **Upload / Run**. Confirm with Enter if it asks for a file.
:::

:::mode playground
The small board below the editor shows the LED on pin 13. The sketch runs in your browser. Nothing is sent to a server.
:::
:::mode sim
You will install the simulator in the next lesson. Until then, try the browser.
:::
:::mode hardware
You will install the tools in the next lesson. Until then, try the browser. Check that your USB cable carries data: many cheap cables only charge.
:::

## Investigate

:::check Which place can show you that an LED gets too much current?
( ) The browser playground :: It follows pins and text. It does not calculate current.
(x) The simulator :: It solves the circuit, so it knows every voltage and current.
( ) None of them :: The simulator can. A real LED would only show it by going dark for good.
:::

## Modify

In the editor, change `delay(500)` to `delay(1000)` and run again. The blinking slows down.

:::hint 1
The number in the parentheses is a time in milliseconds.
:::
:::hint 2
Look at the last line inside `loop()`.
:::
:::hint 3
```cpp
delay(1000);
```
:::

## Make

:::check
- [ ] The LED blinks in the playground
- [ ] It blinks slower after your change
- [ ] You chose how you want to work
:::

:::deep-dive
Compare the programs in [Editions](wiki:features/editions), or read what the [Circuit Simulator](wiki:guides/circuit-simulator) can do.
:::
