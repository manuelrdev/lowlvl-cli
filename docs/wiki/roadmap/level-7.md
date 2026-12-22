---
title: "Level 7: Serial Buses & Sensor Drivers"
description: "UART, SPI and I2C at the signal level, and a sensor driver written from its datasheet."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 6](wiki:roadmap/level-6).

## Core Concept

UART has no clock wire, so both sides agree on a speed. SPI has a clock and one select wire per chip. I2C has two wires for all chips and an address for each. A driver turns the register map of a datasheet into functions, and checks every answer before using it.

## Worked Example

At 115200 baud, a byte takes 10 bits with start and stop: 86.8 µs. Reading 8 sensor bytes over I2C at 100 kHz costs 9 clocks per byte plus 3 address and register bytes: about 1 ms.

## Common Pitfalls & Safety Notes

- I2C needs pull-up resistors. Without them the bus stays low.
- A 5 V output can destroy a 3.3 V sensor.
- SPI has four modes. The wrong one gives values shifted by one bit.

## Hands-On Exercises

- `l7-bme280-id`: Read a chip ID over SPI and I2C

```sh
lowlvl start l7-bme280-id
lowlvl check l7-bme280-id
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §9.3, SPI, pp. 542.e15-542.e22 (online chapter)
- *Practical Electronics for Inventors*, 4th ed.: §13.5, pp. 888-892
