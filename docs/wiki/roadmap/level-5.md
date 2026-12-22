---
title: "Level 5: Arduino & Rapid Prototyping"
description: "Digital and analog pins, PWM, timing without blocking, and serial output with the Arduino core."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 4](wiki:roadmap/level-4).

## Core Concept

`setup()` runs once and `loop()` runs forever. A sketch stays responsive when `loop()` returns quickly: compare `millis()` with the time of the last action instead of waiting in `delay()`.

## Worked Example

`if (millis() - last >= 250) { last += 250; toggle(); }` runs four times per second and leaves the time in between free. The subtraction stays correct when `millis()` wraps around after 49.7 days.

## Common Pitfalls & Safety Notes

- An ATmega328P pin should carry at most 20 mA. Drive motors and relays through a transistor.
- A floating input reads random values. Use `INPUT_PULLUP` or a resistor.
- `analogWrite()` makes a square wave, not a steady voltage.

## Hands-On Exercises

- `l5-blink-millis`: Blink without delay()

```sh
lowlvl start l5-blink-millis
lowlvl check l5-blink-millis
```

## Book References

- *Practical Electronics for Inventors*, 4th ed.: §13.4, pp. 864-879
