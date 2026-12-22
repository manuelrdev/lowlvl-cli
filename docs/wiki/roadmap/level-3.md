---
title: "Level 3: Binary, Logic Gates & C Basics"
description: "Binary and hexadecimal numbers, logic gates, and the structure of a C program."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 2](wiki:roadmap/level-2).

## Core Concept

A group of `n` bits has `2ⁿ` patterns. What they mean is a convention: the same eight bits are 255 as an unsigned number and -1 in two's complement. Gates combine bits, and the C operators `&`, `|`, `^` and `~` do the same on every bit of an integer at once.

## Worked Example

`0x5A` is `0101 1010`, or 90. Inverting it and adding 1 gives `1010 0110`: `0xA6`, which is -90 as an `int8_t`.

## Common Pitfalls & Safety Notes

- `&` works on bits, `&&` on whole values. `6 & 1` is 0, but `6 && 1` is 1.
- The size of `int` depends on the machine. Use `uint8_t` or `int32_t` when it matters.
- Unsigned arithmetic wraps around. Signed overflow in C is undefined.

## Hands-On Exercises

- `l3-parity`: Compute a parity bit

```sh
lowlvl start l3-parity
lowlvl check l3-parity
```

## Book References

- *Digital Design*, 6th ed. (Mano, Ciletti): Chapter 1, complements (PDF p. 112), §3.8 Exclusive-OR Function (PDF p. 229)
- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §1.4 and §1.5, pp. 7-20
- *C: Como Programar*, 6th ed. (Deitel, Deitel): Chapter 2 (PDF pp. 37-57)
