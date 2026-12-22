---
title: "Level 6: Bare-Metal Microcontrollers"
description: "Registers, timers, interrupts and a ring buffer, without the Arduino core."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 5](wiki:roadmap/level-5).

## Core Concept

Everything a library does ends as a write to a register. A timer counts clock ticks in the background. An interrupt stops the main program, runs a short handler and returns. The two sides share data through `volatile` variables and buffers with one writer and one reader.

## Worked Example

With a 16 MHz clock and a prescaler of 64, a timer ticks every 4 µs. For an interrupt every 1 ms, it has to count 250 ticks, so the compare register is 249.

## Common Pitfalls & Safety Notes

- An 8-bit CPU reads a 16-bit variable in two steps. Block interrupts while copying one that a handler changes.
- Keep handlers short. Never wait inside one.
- Read the datasheet for how a flag is cleared: often by writing a 1.

## Hands-On Exercises

No exercises have been published for this level yet.

```sh
lowlvl roadmap
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §9.3, interrupts, pp. 542.e39-542.e43 (online chapter)
- *Practical Electronics for Inventors*, 4th ed.: Chapter 13
