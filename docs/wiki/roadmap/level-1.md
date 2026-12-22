---
title: "Level 1: Electricity, Components & Multimeter"
description: "Voltage, current, resistance and power, the first components, and safe measurements with a multimeter."
translate: no
---
> [!NOTE] Outline
> This page is a summary. The full lesson and more exercises are being written.

## Prerequisites & Unlock Requirement

None. This level is open from the start.

## Core Concept

Voltage pushes, resistance limits, and current is the result: `I = V / R`. Parts in series share one current and divide the voltage. Parts in parallel share one voltage and divide the current. Every part turns `P = V × I` into heat, so its power rating matters as much as its value.

## Worked Example

A 9 V battery drives a 1.5 kΩ resistor. `I = 9 / 1500 = 6 mA` and `P = 9 × 0.006 = 54 mW`. A 1/4 W resistor stays cool.

## Common Pitfalls & Safety Notes

- Measuring current puts the meter in series. Across a battery, an ammeter is a short circuit.
- Measure resistance only with the power off and capacitors discharged.
- An LED without a series resistor draws as much current as the supply can give.

## Hands-On Exercises

- `l1-led-resistor`: Choose an LED resistor
- `l1-voltage-divider`: Divide 5 V down to 3.3 V

```sh
lowlvl start l1-led-resistor
lowlvl check l1-led-resistor
```

## Book References

- *Introductory Circuit Analysis*, 14th ed. (Boylestad, Olivari): Chapter 2 (p. 35), Chapter 4 (p. 107), Chapter 5 (p. 133), Chapter 6 (p. 187)
- *Practical Electronics for Inventors*, 4th ed.: Chapter 7, multimeters, pp. 571-574
