---
title: "Level 1: Electricity, Components & Multimeter"
description: "Voltage, current, resistance and power, the first components, and safe measurements with a multimeter."
translate: no
---
## Prerequisites & Unlock Requirement

None. This level is open from the start. You need basic arithmetic, `lowlvl`, and **lowlvl-sim** for the first exercise.

### Where to start

If you have never built a circuit, build your first one in the simulator. Nothing can break there, and it shows you every voltage and current.

1. Create the exercise and open its circuit:

```sh
lowlvl start l1-first-circuit
cd workspace/l1-first-circuit
lowlvl open l1-first-circuit
```

2. Click a pin to start a wire and a second pin to end it. Three wires close the loop: supply `+` to the resistor, resistor to the LED's **anode**, LED's **cathode** to supply `-`. In the drawing, the anode is the lead on the right.
3. Press **Run** (`F5`). Point at a wire to see its voltage and current.
4. Select the resistor and change its value in the inspector. Watch the LED.
5. Save with `Ctrl+S` (`Cmd+S` on macOS), then check your work:

```sh
lowlvl check l1-first-circuit
```

![The finished circuit in lowlvl-sim: supply, resistor and a lit LED](sim/first-circuit.png)

The simulator marks short circuits, overloaded resistors and burned LEDs in red. The [Circuit Simulator guide](wiki:guides/circuit-simulator) explains every tool and key.

## Core Concept

### Voltage, current and resistance

| Quantity | Symbol | Unit | What it tells you |
|---|---|---|---|
| Voltage | `V` | volt (V) | How hard charge is pushed between **two points** |
| Current | `I` | ampere (A) | How much charge flows **through** a part per second |
| Resistance | `R` | ohm (Ω) | How strongly a part limits the current |
| Power | `P` | watt (W) | How much energy a part converts per second |

A voltage always lies between two points. When someone says "this pin is at 5 V", the second point is the circuit's **ground**, the point everyone has agreed to call 0 V.

Current flows only in a closed loop. We draw it from `+` to `-`. The electrons move the other way, but every formula and symbol uses the `+` to `-` direction.

### Ohm's law and power

`V = I × R` connects the first three. If you know two of them, you know the third. For power, `P = V × I`, or `P = V² / R` when you do not know the current.

Values in electronics span many powers of ten, so they carry a prefix:

| Prefix | Factor | Example |
|---|---|---|
| `M` mega | 1,000,000 | 1 MΩ |
| `k` kilo | 1,000 | 4.7 kΩ |
| `m` milli | 0.001 | 20 mA |
| `u` or µ micro | 0.000001 | 100 µA |

A handy shortcut: volts divided by kilohms gives milliamperes. `5 V / 1 kΩ = 5 mA`.

### Series and parallel

- **Series:** one path. All parts carry the same current, and the voltages add up to the supply. Resistances add: `R = R1 + R2`.
- **Parallel:** several paths between the same two points. All parts have the same voltage, and the currents add up. For two resistors, `R = (R1 × R2) / (R1 + R2)`, which is always less than the smaller one.

These are Kirchhoff's two laws in everyday form: around a loop, the voltages balance. At a junction, what flows in flows out.

Two resistors in series form a **voltage divider**, with the output taken across R2:

```text
Vin ---[ R1 ]---+--- Vout
                |
              [ R2 ]
                |
0 V ------------+

Vout = Vin x R2 / (R1 + R2)
```

A divider makes a reference or scales a signal down. It is not a power supply: anything you connect to the output is in parallel with R2 and pulls the voltage down.

### The first components

| Part | What it does | What to check |
|---|---|---|
| Resistor | Limits current, divides voltage | Value, tolerance, power rating |
| Capacitor | Stores charge, smooths a voltage | Value, voltage rating, polarity if electrolytic |
| Diode | Conducts in one direction, drops about 0.7 V | Direction, maximum current |
| LED | A diode that emits light, drops about 2 V (red) to 3 V (blue, white) | Direction, always with a series resistor |
| Switch | Opens or closes the loop | Which pins it connects |

Resistors show their value as color bands: two digits, the number of zeros, then the tolerance.

| Color | Digit | Color | Digit |
|---|---|---|---|
| Black | 0 | Green | 5 |
| Brown | 1 | Blue | 6 |
| Red | 2 | Violet | 7 |
| Orange | 3 | Gray | 8 |
| Yellow | 4 | White | 9 |

Gold as the last band means ±5 %. Brown, black, orange, gold is 1, 0 and three zeros: 10 kΩ ±5 %.

On a **breadboard**, the five holes of a short row are connected, and the gap in the middle separates the two halves. The long rails at the edges carry the supply and ground.

### Using a multimeter

| You want | Connect the meter | Circuit power | The meter acts like |
|---|---|---|---|
| Voltage | Across the part, in parallel | On | A very large resistor, often 10 MΩ |
| Current | Into the opened loop, in series | On | A piece of wire |
| Resistance | Across the part, one end disconnected | **Off** | A small test source |
| Continuity | Across the connection | **Off** | A test source that beeps |
| Capacitance | Across the capacitor, removed from the circuit | **Off** | A small source that charges it and times the rise |

> [!CAUTION] Before you measure a capacitor
> **Discharge it first**, through a resistor of about 1 kΩ, and check with the voltage range that it reads close to 0 V. A charged capacitor can damage the meter, and a large one can hurt you. **Take it out of the circuit**, or lift one lead, because the parts around it change the reading. **Watch the polarity** of an electrolytic: red probe on the positive lead, black probe on the side with the stripe. Not every multimeter has this range (`F` or a capacitor symbol).

Start with voltage. It needs no change to the circuit, and most faults can be found with it alone. To find a break, keep the black probe on ground and follow the supply voltage from part to part until it disappears.

## Worked Example

**A 5 V supply, a red LED and one resistor. The LED should carry 10 mA. Which resistor?**

1. **Split the voltage.** The LED drops about 2 V, so `5 - 2 = 3 V` is left for the resistor.
2. **Use the shared current.** The parts are in series, so the resistor also carries 10 mA.
3. **Apply Ohm's law to the resistor alone.** `R = 3 V / 0.010 A = 300 Ω`.
4. **Pick a real value.** The next standard value above is 330 Ω. The current becomes `3 / 330 = 9.1 mA`, which is close enough.
5. **Check the power.** `P = 3 V × 9.1 mA = 27 mW`. A 1/4 W resistor (250 mW) stays cool.
6. **Predict the measurements.** With the black probe on ground, you expect 5 V before the resistor and 2 V after it. If you read 5 V on both sides, no current flows, and the LED is open or the wrong way round.

Step 6 is the habit to keep: write down what the meter should show *before* you measure.

## Common Pitfalls & Safety Notes

> [!CAUTION] Mains power
> Never open or measure equipment that is connected to the wall socket. Mains voltage kills. Large capacitors in power supplies stay charged after the plug is pulled. This course uses batteries and supplies of 12 V or less.

- **Ammeter across a supply.** An ammeter is almost a short circuit. In parallel with a battery it blows its fuse, or worse. Move the red lead back to the voltage socket after every current measurement.
- **Measuring resistance with the power on.** The reading is wrong and the meter can be damaged. Parts in parallel also falsify it, so lift one end.
- **An LED without a resistor.** Above its forward voltage, an LED's current rises very steeply. The resistor is what sets it.
- **Using the supply voltage in Ohm's law.** Use the voltage across that one part.
- **Mixing prefixes.** `5 V / 220` is 0.0227 A, which is 22.7 mA, not 22.7 A.
- **Reversed electrolytic capacitors.** They can burst. The stripe marks the negative lead.
- **Batteries.** A shorted lithium cell can catch fire. Never let the leads touch.

## Hands-On Exercises

Do them in this order. Level 2 opens when all seven are passed.

- `l1-first-circuit`: Light your first LED
- `l1-ohms-law`: Ohm's law and power
- `l1-series-parallel`: Series and parallel resistors
- `l1-led-resistor`: Choose an LED resistor
- `l1-voltage-divider`: Divide 5 V down to 3.3 V
- `l1-multimeter`: Use a multimeter correctly
- `l1-find-the-fault`: Find the broken part

```sh
lowlvl start l1-first-circuit
lowlvl check l1-first-circuit
lowlvl hint l1-first-circuit
```

## Book References

- *Introductory Circuit Analysis*, 14th ed. (Boylestad, Olivari): §2.10 Ammeters and Voltmeters, pp. 58-60. §3.9 Color Coding, pp. 84-88. §4.2 and §4.4 Ohm's Law and Power, pp. 107-115. Chapter 5 Series Circuits, pp. 133-159. Chapter 6 Parallel Circuits, pp. 187-223. Chapter 10 Capacitors, measuring capacitance, p. 413
- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §2.12 Ohm's Law and Resistors, pp. 50-61. §2.17 Kirchhoff's Laws, p. 69. §7.1 Safety, pp. 551-555. §7.3 Multimeters, pp. 571-575
- *Encyclopedia of Electronic Components*, Volume 1 (Platt): Chapter 10 resistor, p. 75. Chapter 12 capacitor, p. 97, measuring its value, p. 105. Chapter 26 diode, p. 221
- *Make: Electronics* (Platt): Experiment 4, varying the voltage, p. 20
