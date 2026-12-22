---
title: "Level 9: Startup Code, Linker Scripts & Concurrency"
description: "What runs before main(), where the linker puts it, and how several tasks share one CPU."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 8](wiki:roadmap/level-8).

## Core Concept

After a reset, startup code sets the stack pointer, copies `.data` from flash to RAM, clears `.bss` and then calls `main()`. The linker script decides every address. An RTOS switches between tasks by saving and restoring registers. A watchdog resets a system that has stopped making progress.

## Worked Example

A task runs every 10 ms and needs 2 ms. Another runs every 50 ms and needs 15 ms. Together they use `2/10 + 15/50 = 50 %` of the CPU.

## Common Pitfalls & Safety Notes

- Two tasks that take two locks in different orders can wait for each other forever.
- Never feed the watchdog from a timer interrupt: it keeps running when the main program hangs.
- A stack that is too small overwrites other data without a message.

## Hands-On Exercises

No exercises have been published for this level yet.

```sh
lowlvl roadmap
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): Chapter 6, memory map and linking pp. 350-354, exceptions pp. 356-359
