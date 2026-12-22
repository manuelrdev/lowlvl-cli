---
title: "Level 8: Processor Internals & RISC-V Assembly"
description: "What a CPU does with each instruction, and how C becomes RV32I assembly."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 7](wiki:roadmap/level-7).

## Core Concept

A RISC-V core has 32 registers and a program counter. RV32I computes only between registers, and only `lw` and `sw` (with their byte and half-word versions) touch memory. The calling convention says which registers a function may overwrite. `objdump`, `nm` and `size` show what the compiler made of your code.

## Worked Example

`x = a[i]` with the address of `a` in `a0` and `i` in `a1` becomes `slli t0, a1, 2`, `add t0, a0, t0`, `lw a0, 0(t0)`. The shift multiplies by 4, the size of an `int`.

## Common Pitfalls & Safety Notes

- A function may overwrite `t0`-`t6` and `a0`-`a7`, but has to restore `s0`-`s11`.
- A function that calls another one must save `ra` first.
- `sp` stays a multiple of 16.

## Hands-On Exercises

- `l8-sum-array`: Sum an array in RISC-V assembly

```sh
lowlvl start l8-sum-array
lowlvl check l8-sum-array
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): Chapter 6, arrays and functions pp. 316-330, compiling and linking pp. 350-354
