---
title: "Level 4: Pointers, Memory & Bit Manipulation"
description: "Addresses and pointers, where variables live, bit masks, and the parts of C++ that cost nothing."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 3](wiki:roadmap/level-3).

## Core Concept

A pointer holds an address and knows the type found there. Microcontroller registers are addresses too, so a hardware driver is mostly pointer access and bit masks. `volatile` tells the compiler that a value can change on its own. Templates and `constexpr` move work from the chip to the compiler.

## Worked Example

To set bit 5 and clear bit 2 of a register: `reg = (reg | (1u << 5)) & ~(1u << 2)`. The other six bits keep their values.

## Common Pitfalls & Safety Notes

- Reading one element past the end of an array is undefined, even if it seems to work.
- Never return the address of a local variable.
- `reg = 1 << 5` clears the other seven bits. `reg |= 1 << 5` does not.

## Hands-On Exercises

- `l4-register-bits`: Set and clear register bits

```sh
lowlvl start l4-register-bits
lowlvl check l4-register-bits
```

## Book References

- *C: Como Programar*, 6th ed. (Deitel, Deitel): Chapter 7, pointers (PDF pp. 302-328), §10.9 (PDF pp. 477-486)
