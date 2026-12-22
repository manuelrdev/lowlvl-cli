---
title: "Level 10: Custom Firmware Capstone"
description: "One complete firmware from an empty file: startup, drivers, scheduling, protocol and tests."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 9](wiki:roadmap/level-9).

## Core Concept

The capstone joins the other nine levels: a register-level driver, an interrupt-driven UART, a command protocol with a checksum, a scheduler and a watchdog. It is checked the way firmware is tested in practice, from the outside, on its pins and serial port.

## Worked Example

Plan the interfaces first. For a frame of `length, command, data, checksum`, write down what happens on a wrong length, a wrong checksum and a frame that stops halfway. Each case becomes a test.

## Common Pitfalls & Safety Notes

- Add one module at a time, and keep a version that works.
- Check the size of the program and the free RAM after every step.
- An error that is ignored will come back somewhere else.

## Hands-On Exercises

No exercises have been published for this level yet.

```sh
lowlvl roadmap
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): Chapter 9, embedded I/O systems, from p. 542.e1 (online chapter)
