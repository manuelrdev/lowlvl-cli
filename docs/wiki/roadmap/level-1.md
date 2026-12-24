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

### Get to know your multimeter

A multimeter is three instruments behind one dial. Most mistakes happen before the probes touch anything: wrong dial position or wrong socket. Set both, say aloud what you expect to read, and only then measure.

**The dial**

| Symbol | Measures | How to connect | Circuit power |
|---|---|---|---|
| `V⎓` | DC voltage: batteries, USB, logic pins | Across two points | On |
| `V~` | AC voltage: a transformer's output. Not the wall socket in this course | Across two points | On |
| `Ω` | Resistance | Across the part, one leg free | **Off** |
| `•)))` or 🔊 | Continuity: beeps below about 30 Ω to 50 Ω | Across a wire, track or switch | **Off** |
| `▶│` | Forward voltage of a diode or LED | Red on the anode | **Off** |
| `┤├` or `F` | Capacitance | Across a discharged capacitor, out of the circuit | **Off** |
| `µA`, `mA`, `A` | Current, with `⎓` or `~` | **In series**, into the opened circuit | On |
| `Hz %` | Frequency and duty cycle of a regular signal | Across two points | On |

On `V~`, a cheap meter is only right for a sine wave of 50 Hz to 60 Hz. For PWM use an oscilloscope. In the diode mode, a good silicon diode shows about 0.5 V to 0.7 V one way and `OL` the other way. A red LED shows about 1.8 V and glows weakly. Many meters cannot light a blue one.

`OL` or `1` at the left edge means *over the limit*: the value is larger than the range, or the circuit is open. It is a result, not a fault of the meter.

**The buttons**

| Button | What it does | Watch out for |
|---|---|---|
| `HOLD` | Freezes the display, so that you can look away from the probes | The voltage can change while the number does not. Switch it off before you decide that something is dead |
| `RANGE` | Leaves auto-range and steps through the ranges. Hold it to go back | A fixed range answers faster and does not jump. The smallest range that fits shows the most digits |
| `REL` or `Δ` | Takes the present reading as zero and shows the difference | Short the probes, press `REL`, and the resistance of the leads is gone. Press again to leave the mode |
| `MIN/MAX` | Remembers the lowest and highest value | It misses pulses that are shorter than one measurement, often 0.3 s |
| `SELECT` or `FUNC` | Switches between the symbols that share a dial position, such as `Ω`, `•)))`, `▶│` and `F` | Look at the display: it shows the active one |
| `Hz %` | Switches from voltage to frequency and duty cycle | Needs a signal that crosses the trigger level of the meter |
| Lamp | Lights the display | It drains the battery. A low battery gives wrong readings |

A meter without auto-range has several positions, such as `2 V`, `20 V` and `200 V`. Each number is the largest value of the range. Start above what you expect and turn down.

**The sockets**

| Socket | Lead | Use |
|---|---|---|
| `COM` | Black, always | The reference for every measurement |
| `VΩ` (on some meters `VΩmA`) | Red | Voltage, resistance, continuity, diodes, capacitance, frequency |
| `mA` or `µA mA` | Red | Small currents. Fused, often at 200 mA to 500 mA |
| `10A` | Red | Large currents, usually for a few seconds only. Has its own fuse, or none at all: read what is printed beside it |

> [!CAUTION] Red lead in a current socket, probes on a voltage
> The current sockets are connected to `COM` through a resistor of a few ohms, or 0.01 Ω at `10A`. With the red lead there, the meter is a **piece of wire**, whatever the dial says. (With a shared `VΩmA` socket, a dial left on `mA` does the same.) Touch a 5 V supply with it, and you have made a short circuit. If you are lucky, the fuse blows. If the socket has no fuse, the leads, the board or the battery take the damage. So **move the red lead back to `VΩ` as soon as a current measurement is over**, before you put the meter down.

Replace a blown fuse only with the same type: same current, same voltage, same speed. To test it, set the meter to `Ω` with the red lead in `VΩ` and touch the inside of the `mA` socket with the red probe. A few ohms: the fuse is good. `OL`: it is blown.

### Measure a voltage

1. Black lead in `COM`, red lead in `VΩ`, dial on `V⎓`.
2. Clip the black probe to ground. Now you need only one hand near the circuit.
3. Touch the point with the red probe. A minus sign means that the probes are the wrong way round. That is harmless.

Start with voltage. It needs no change to the circuit, and most faults can be found with it alone. To find a break, keep the black probe on ground and follow the supply voltage from part to part until it disappears.

### Measure a resistance

| On a real board | In lowlvl-sim |
|---|---|
| 1. Switch the power **off** and discharge the capacitors | 1. The simulator has no ohmmeter, so use Ohm's law. Put the part alone across a 5 V supply |
| 2. Lift **one leg** of the resistor, or pull it out of the breadboard. Otherwise you measure everything that is in parallel with it, and your fingers too | 2. Remove other paths: click a wire and press `Del` |
| 3. Red lead in `VΩ`, dial on `Ω` | 3. Press **Run** (`F5`) and click the resistor |
| 4. Below 10 Ω, hold the probes together and press `REL` first | 4. Read **Current** in the inspector |
| 5. Hold one probe at each leg and wait until the number rests | 5. `R = V / I`: 5 V and 5.00 mA are 1 kΩ |
| 6. Compare with the color bands: is it inside the tolerance? | 6. Compare with the value in the inspector |

A reading that is **too low** nearly always means a second path. One that is **too high** means a bad contact or a damaged part. Resistors that were overheated usually read too high.

The exercise `l1-resistance-lab` has five circuits for this: a single part, series, parallel, an open one and one with a short.

### Measure a current

Voltage is measured *across*, current is measured *through*. The circuit has to be opened, and the meter closes the gap.

| Step | On a real breadboard | In lowlvl-sim |
|---|---|---|
| 1 | Estimate the current with Ohm's law. Choose `mA` if it is below the fuse's value, else `10A` | Estimate it in the same way |
| 2 | Power **off** | Press **Pause** |
| 3 | Break the branch: move one leg of the part to an **empty row** | Click the wire of the branch and press `Del` |
| 4 | Black lead in `COM`, red lead in `mA` or `10A`. Dial on `mA⎓` or `A⎓` | Drag a resistor into the gap and set it to `1` Ω. It is your ammeter |
| 5 | Put the red probe on the side towards `+` and the black probe on the other side. The meter is now **in series** | Wire it between the two loose ends |
| 6 | Power **on**. Read the value. If the display shows `0.00`, the fuse may be blown | Press **Run**, click the 1 Ω resistor and read **Current** in the inspector |
| 7 | Power **off** | Press **Pause** |
| 8 | Put the leg back. Move the red lead to `VΩ` | Delete the 1 Ω resistor and put the wire back |

![Two ammeters in lowlvl-sim: a 1 Ω resistor in the main line and one in the branch of R2](sim/ammeter.png)

This is the solution of `l1-break-the-branch`. The left 1 Ω resistor carries the total current, the lower one only the branch of R2.

For a quick look in the simulator you do not have to open anything: point at a wire, and its net appears with voltage and current. Learn the long way all the same. It is the only one on a real board.

A real ammeter adds a small resistance too, the **burden**. A `mA` range of 2 Ω in a 5 V circuit with 1 kΩ changes the current by 0.2 %. In a 1.2 V line that carries 200 mA, it takes 0.4 V and the chip restarts.

> [!TIP] Without opening the circuit
> Is there already a resistor in the branch? Measure the voltage across it and divide by its value. 0.33 V across 330 Ω is 1 mA. Engineers do this far more often than they use the `mA` socket.

### Measure a capacitance

1. Power **off**. **Discharge the capacitor** through a resistor of about 1 kΩ, and check with `V⎓` that it reads close to 0 V. A charged capacitor can damage the meter, and a large one can hurt you.
2. **Take it out of the circuit**, or lift one lead. The parts around it change the reading.
3. Red lead in `VΩ` (some meters have two slots of their own), dial on `F`, then `SELECT` if the position is shared.
4. **Watch the polarity** of an electrolytic: red probe on the positive lead, black probe on the side with the stripe.
5. Wait. The meter charges it with a known current and times the rise. 1000 µF can take several seconds.
6. Compare with the tolerance. Electrolytics are often sold with ±20 %, so 82 µF on a 100 µF part is fine and 40 µF is not.

The simulator has no such range. There you measure the time constant with the oscilloscope and calculate `C = τ / R`. [Level 2](wiki:roadmap/level-2) shows how.

> [!TIP] Principal Engineer's Notebook
> I write the expected value on paper before I touch the circuit. If the meter then shows something else, I have learned something: about the circuit, about the meter's setting, or about my own understanding. A reading without a prediction teaches nothing.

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

- **Ammeter across a supply.** An ammeter is almost a short circuit. In parallel with a battery it blows its fuse, or worse.
- **Measuring resistance with the power on.** The reading is wrong and the meter can be damaged. Parts in parallel also falsify it, so lift one end.
- **An LED without a resistor.** Above its forward voltage, an LED's current rises very steeply. The resistor is what sets it.
- **Using the supply voltage in Ohm's law.** Use the voltage across that one part.
- **Mixing prefixes.** `5 V / 220` is 0.0227 A, which is 22.7 mA, not 22.7 A.
- **Reversed electrolytic capacitors.** They can burst. The stripe marks the negative lead.
- **Batteries.** A shorted lithium cell can catch fire. Never let the leads touch.

## Hands-On Exercises

Do them in this order. Level 2 opens when all fifteen are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#six-kinds-of-exercises).

- `l1-first-circuit`: Light your first LED
- `l1-ohms-law`: Ohm's law and power
- `l1-series-parallel`: Series and parallel resistors
- `l1-resistance-lab`: Measure resistance five times (bench lab)
- `l1-led-resistor`: Choose an LED resistor
- `l1-build-led`: Build it: an LED and its resistor (breadboard build)
- `l1-voltage-divider`: Divide 5 V down to 3.3 V
- `l1-build-divider`: Build it: a voltage divider (breadboard build)
- `l1-meter-setup`: Set up a multimeter (bench lab)
- `l1-multimeter`: Use a multimeter correctly (bench lab)
- `l1-break-the-branch`: Break the circuit to measure current (bench lab)
- `l1-build-parallel-kcl`: Build it: two branches and one current law (breadboard build)
- `l1-blown-fuse`: Why did the meter die? (fault finding)
- `l1-find-the-fault`: Find the broken part (fault finding)
- `l1-status-panel`: Design a battery status panel (mini-capstone)

```sh
lowlvl start l1-first-circuit
lowlvl check l1-first-circuit
lowlvl hint l1-first-circuit
```

### Breadboard builds

You get a schematic, a kit and an empty breadboard. Every layout that is electrically right passes: the checker reads nets, voltages and currents, never the holes. These rules hold for every build:

- A **dot** joins lines. Lines that cross without a dot are not connected.
- The drawing shows what is joined, not where it sits. Decide yourself which row becomes which net.
- The **Schematic** tab of lowlvl-sim draws what you have really wired. Compare it with the drawing here.

#### Build: one LED, one resistor

The smallest complete circuit: a source, a load and something that limits the current.

![l1-build-led: +5V, R1, TP1, D1, GND](schematics/l1-build-led.svg)

**Parts kit and orientation**

| Part | Value | Orientation |
|---|---|---|
| +5V, GND | DC supply, 5.0 V | `+` feeds the + rail, `-` feeds the − rail |
| R1 | 220 Ω (red, red, brown) | None: it works both ways |
| D1 | Red LED, about 1.8 V | Anode `A`: long lead, towards +. Cathode `K`: short lead, flat edge, towards GND |

**Your task**

Wire it in lowlvl-sim, save with `Ctrl+S`, then check it.

```sh
lowlvl start l1-build-led
lowlvl open l1-build-led
lowlvl check l1-build-led
```

**Before you power on**

- The supply shows 5.0 V, and you have not pressed **Run** yet.
- No wire leads from + to − without a part in between.
- The arrow of D1 points from + to GND.
- Both rails that you use have a wire of their own to the supply. The rails at the top and at the bottom are **not** joined inside the board.
- You have written down the current that you expect.

**Expected behavior**

- D1 is lit.
- TP1 is at about 1.9 V, and R1 has about 3.1 V across it.
- About 14 mA flow, the same in every part of the loop.

**It doesn't do that? Quick bench triage**

- **D1 is dark, TP1 is close to 5 V:** no current flows. Is D1 turned round, or does its cathode never reach GND?
- **D1 is dark, TP1 is 0 V:** the 5 V never arrive. Is the + rail connected, and is R1 one row off?
- **Safety fault, burned LED:** nothing limits the current. Do both leads of R1 sit in the same row?

#### Build: a voltage divider

Two resistors share one current, so they share the voltage in proportion to their resistance.

![l1-build-divider: R1 and R2 between +5V and GND, V_OUT in the middle](schematics/l1-build-divider.svg)

**Parts kit and orientation**

| Part | Value | Orientation |
|---|---|---|
| +5V, GND | DC supply, 5.0 V | `+` feeds the + rail, `-` feeds the − rail |
| R1, R2 | 10 kΩ each (brown, black, orange) | None: they work both ways |

**Your task**

Wire it in lowlvl-sim, save with `Ctrl+S`, then check it.

```sh
lowlvl start l1-build-divider
lowlvl open l1-build-divider
lowlvl check l1-build-divider
```

**Before you power on**

- No wire leads from + to − without a part in between.
- R1 and R2 share exactly one row. That row is V_OUT.
- Both rails that you use have a wire of their own to the supply. The rails at the top and at the bottom are **not** joined inside the board.

**Expected behavior**

- V_OUT is at 2.50 V, within 5 %.
- The supply delivers 0.25 mA.

**It doesn't do that? Quick bench triage**

- **V_OUT is 5 V:** the lower resistor carries no current. Does it reach GND?
- **V_OUT is 0 V:** the upper resistor does not reach +5V.
- **The supply delivers four times the current:** both resistors lie side by side between the rails. They are in parallel, not in series.

#### Build: two branches

The current splits at one point and joins again at another. Kirchhoff says that nothing gets lost on the way.

![l1-build-parallel-kcl: two resistor and LED branches between the same two rails](schematics/l1-build-parallel-kcl.svg)

**Parts kit and orientation**

| Part | Value | Orientation |
|---|---|---|
| +5V, GND | DC supply, 5.0 V | `+` feeds the + rail, `-` feeds the − rail |
| R1 | 330 Ω (orange, orange, brown) | None |
| R2 | 680 Ω (blue, gray, brown) | None |
| D1, D2 | Red LEDs | Each anode towards its resistor, each cathode towards GND |

**Your task**

Wire both branches. Measure I1 and I2, add them, and only then look at the current of the supply. Wire it in lowlvl-sim, save with `Ctrl+S`, then check it.

```sh
lowlvl start l1-build-parallel-kcl
lowlvl open l1-build-parallel-kcl
lowlvl check l1-build-parallel-kcl
```

**Before you power on**

- No wire leads from + to − without a part in between.
- TP1 and TP2 are two different rows.
- Every LED has its own resistor.
- Both rails that you use have a wire of their own to the supply. The rails at the top and at the bottom are **not** joined inside the board.

**Expected behavior**

- I1 is about 9.4 mA and I2 about 4.6 mA. D1 is the brighter one.
- The supply delivers about 14.1 mA, which is I1 + I2.
- Without one branch, the other one does not change.

**It doesn't do that? Quick bench triage**

- **Only one LED is lit:** follow the dark branch alone, from + to GND.
- **Both have the same brightness:** compare the color bands. Is it really 330 Ω in one branch and 680 Ω in the other?
- **The sum does not fit:** is there a third path between the rails?

## Book References

- *Introductory Circuit Analysis*, 14th ed. (Boylestad, Olivari): §2.10 Ammeters and Voltmeters, pp. 58-60. §3.9 Color Coding, pp. 84-88. §3.12 Ohmmeters, p. 90. §4.7 Fuses, from p. 122. §4.2 and §4.4 Ohm's Law and Power, pp. 107-115. Chapter 5 Series Circuits, pp. 133-159. §5.13 Protoboards, from p. 168. Chapter 6 Parallel Circuits, pp. 187-223, with §6.5 Kirchhoff's Current Law, from p. 205, §6.11 Troubleshooting, pp. 222-223, and §6.12 Protoboards, from p. 223. Chapter 10 Capacitors, measuring capacitance, p. 413
- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §2.12 Ohm's Law and Resistors, pp. 50-61. §2.17 Kirchhoff's Laws, p. 69. §5.3.3 More on LEDs, from p. 502. §7.1 Safety, pp. 551-555. §7.3 Multimeters, pp. 571-575
- *Encyclopedia of Electronic Components*, Volume 1 (Platt): Chapter 4 fuse, p. 21. Chapter 10 resistor, p. 75, voltage divider, p. 86. Chapter 12 capacitor, p. 97, measuring its value, p. 105. Chapter 26 diode, p. 221
- *Make: Electronics* (Platt): Experiment 4, varying the voltage, p. 20

The books do not explain every button of a modern meter, nor measurements in lowlvl-sim. Those parts were written for this roadmap. Your meter's manual has the last word on its sockets and fuses.
