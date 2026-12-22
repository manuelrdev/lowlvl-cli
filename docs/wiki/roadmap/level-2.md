---
title: "Level 2: Oscilloscopes, Schematics & Datasheets"
description: "Read a waveform, a schematic and a datasheet, and check that they agree."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 1](wiki:roadmap/level-1).

## Core Concept

An oscilloscope draws voltage over time. Amplitude, period, duty cycle and rise time are all read from that one picture. A schematic shows what is connected, not where it sits on the board. A datasheet gives the limits that a part survives and the conditions under which it works as promised.

## Worked Example

A pulse is high for 1.5 ms and repeats every 20 ms. Its frequency is `1 / 0.02 = 50 Hz` and its duty cycle is `1.5 / 20 = 7.5 %`.

## Common Pitfalls & Safety Notes

- The ground clip of a mains-powered oscilloscope is connected to earth. Clip it only to circuit ground.
- Absolute maximum ratings are damage limits, not operating conditions.
- Two lines that cross on a schematic are connected only where there is a dot.

## Hands-On Exercises

No exercises have been published for this level yet.

```sh
lowlvl roadmap
```

## Book References

- *Practical Electronics for Inventors*, 4th ed.: Chapter 7, oscilloscopes, pp. 575-577 and 598-610
- *Introductory Circuit Analysis*, 14th ed. (Boylestad, Olivari): Chapter 13 (p. 525), Chapter 25 (p. 1035)
- *Beginner's Guide to Reading Schematics*, 4th ed. (Gibilisco): Chapters 2 to 6
