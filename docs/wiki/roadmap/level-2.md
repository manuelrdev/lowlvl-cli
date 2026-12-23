---
title: "Level 2: Oscilloscopes, Schematics & Datasheets"
description: "Read a waveform, a schematic and a datasheet, and check that they agree."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 1](wiki:roadmap/level-1). You should be able to use Ohm's law and a voltage divider without looking them up.

## Core Concept

These three belong together. The schematic says what should be connected, the datasheet says what each part promises, and the oscilloscope shows what really happens.

### What an oscilloscope shows

A multimeter gives one number. An oscilloscope draws voltage over time, so it shows edges, pulses and noise. The screen is a grid. **Volts per division** sets the vertical scale and **time per division** the horizontal one. Count divisions, then multiply.

| Quantity | How to read it |
|---|---|
| Peak-to-peak voltage | Lowest to highest level, in divisions × volts/div |
| Period `T` | One rising edge to the next, in divisions × time/div |
| Frequency | `f = 1 / T` |
| Duty cycle | Time high / period, in percent |
| Rise time | From 10 % to 90 % of the step |
| Average | For a pulse that starts at 0 V: height × duty cycle |

The **trigger** decides when the drawing starts. Set it to a rising edge at about half the signal's height, and each sweep starts at the same place, so the picture stands still. If the picture runs across the screen, the trigger level lies outside the signal.

### The front panel, knob by knob

Every oscilloscope has the same four groups of controls. Learn what each one does to the picture, and you can use any of them.

**Vertical: how high**

| Control | What it does | How to set it |
|---|---|---|
| Volts per division | The height of one box | The signal should fill 4 to 6 of the 8 boxes. 5 V fits well at 1 V/div |
| Position | Moves the trace up and down | A marker at the left edge shows where 0 V is. Put it on a line of the grid, then count |
| `CH1`, `CH2` | Switch the channels on and off | Input on one, output on the other: now you see what the circuit does |
| Coupling DC | Shows everything | The normal setting |
| Coupling AC | Blocks the constant part | For 20 mV of ripple on a 5 V rail. It distorts slow signals |
| Coupling GND | Shows 0 V, whatever the probe touches | To find the zero line. Newer scopes show a marker instead |
| Probe 1x / 10x | Tells the channel what the probe divides by | It has to match the switch on the probe |

**Horizontal: how long**

| Control | What it does | How to set it |
|---|---|---|
| Time per division | The width of one box | Two or three periods on the screen. Three periods of 1 kHz take 3 ms, so 500 µs/div shows them in 6 boxes |
| Position | Moves the trigger point left and right | In the middle, you see what happened before and after |

**Trigger: when the picture starts**

| Control | What it does | Use |
|---|---|---|
| Source | The channel that is watched | The slowest or the cleanest one |
| Level | The voltage that has to be crossed | About half the height of the signal |
| Slope | Rising or falling edge | A button with a pull-up: falling |
| Auto | Draws even without a trigger | To find out if anything is there |
| Normal | Draws only when the trigger fires | Rare events. The screen keeps the last one |
| Single | Waits for one trigger, draws once, stops | One-time events: power-on, a button bouncing, the first byte |

**Run and measure**

| Control | What it does |
|---|---|
| Run/Stop | Freezes the picture, so that you can move and measure it |
| Auto-set | Guesses all the settings. Good as a start, useless for single events, and not a substitute for knowing the knobs |
| Measure | Calculates frequency, Vpp, duty cycle or rise time from the picture. It is wrong if the picture is: too few points per edge, or a signal cut off at the top |
| Cursors | Two lines that you place yourself. They show the difference in time and voltage. Use them when noise confuses *Measure* |

> [!TIP] The order that always works
> Ground clip first. Then coupling DC and probe factor. Then volts per division until you see the full height. Then time per division until you see two periods. Then the trigger level into the middle. If you turn knobs at random, you lose the picture.

**One circuit, two measurements in lowlvl-sim**

The scope in lowlvl-sim has fewer controls, because some problems do not exist there: no ground clip, no probe factor, no coupling. It sets the height by itself. These are the ones that remain:

| On a real scope | In lowlvl-sim |
|---|---|
| Connect probe and ground clip | Press `P` and click a pin or wire. Up to four channels |
| Time per division | The first list, from `100 µs/div` to `500 ms/div`, or *Auto-fit the signal*. The mouse wheel does the same |
| Trigger source, slope, level | The list `Trig: CH1 ↗`: channel, rising or falling, 50 %, 0.8 V, 1.65 V or 2.5 V |
| Auto, Normal, Single | *Auto*, *Free-Run* (no trigger) and *Single-Shot*, or the button **Single** |
| Stop | **Hold** |
| Measure | The line above the picture shows frequency and pulse length. The **Logic Analyzer** (key `5`) adds Vmin, Vmax and Vavg |
| Volts per division | Automatic. The scale stands at the left edge of the Logic Analyzer |

**Period, frequency, voltage and duty cycle**

1. Choose **Examples → Blink**, press **Run** (`F5`) and then `5`.
2. CH1 is pin D9, a PWM signal. Choose `500 µs/div`.
3. Count from one rising edge to the next: about 4 boxes. `4.1 × 500 µs = 2.04 ms`, so `f = 1 / T = 490 Hz`.
4. The high part takes about 2 boxes, 1.02 ms. The duty cycle is `1.02 / 2.04 = 50 %`.
5. The top line lies at 5 V, the bottom at 0 V: `Vpp = 5 V`. The average is `5 V × 50 % = 2.5 V`.
6. Compare with the line above the picture: `490.2 Hz, 1024 µs`, and with Vmin, Vmax and Vavg.

**Rise time and time constant**

![The charging curve of 2.2 kΩ and 10 µF on the scope of lowlvl-sim](sim/time-constant.png)

1. Build a supply, a resistor and a capacitor in series, as in `l2-time-constant-lab`. Put the probe on the point between resistor and capacitor.
2. Choose `10 ms/div` and press **Single**.
3. Press **Reset**, then **Run**. The capacitor charges, and the scope keeps this one curve.
4. Find 63.2 % of the final voltage: `0.632 × 5 V = 3.16 V`.
5. The time from the start to this height is `τ`. With 2.2 kΩ and 10 µF it is 2.2 boxes, 22 ms.
6. Turn it round: `C = τ / R = 22 ms / 2.2 kΩ = 10 µF`. You have measured a capacitor without a capacitance meter.

On a real scope it is the same: *Single*, rising edge, level at about 1 V, then switch the supply on. Discharge the capacitor before each new try.

> [!TIP] Principal Engineer's Notebook
> When a digital circuit fails now and then, I look at the supply pin of the chip before I look at the data. DC coupling first: is it really 3.3 V? Then AC coupling, 50 mV/div, with the short ground spring: how deep does it dip when the radio sends? Half of all "software bugs" on a new board are found there.

### Edges and the RC time constant

No real edge is vertical. Any resistance and capacitance along the way form a low-pass filter. The voltage on the capacitor follows

```text
v(t) = V x (1 - e^(-t / RC))
```

After one time constant `RC` it has reached 63 %, after five it is within 1 % of the final value. The 10 % to 90 % rise time is about `2.2 × RC`. One picture on the screen therefore tells you the capacitance on a line if you know the resistance.

### The probe is part of the circuit

| Probe | Load on the circuit (typical) | Use |
|---|---|---|
| 1x | 1 MΩ and about 100 pF | Small, slow signals |
| 10x | 10 MΩ and about 12 pF | Everything else |

A 10x probe divides the signal by ten, and the channel has to be set to 10x to multiply it back. Compensate the probe first: connect it to the test output of the oscilloscope and turn its trimmer until the square wave has flat tops.

Bandwidth limits what you can see: the fastest rise time is about `0.35 / bandwidth`.

### Reading a schematic

A schematic shows connections, not positions. A few conventions carry most of the meaning:

- Lines join where there is a **dot**. Lines that only cross are not connected.
- A **net label** such as `SENSE` connects every place with the same name, even on another page.
- Supply symbols point up, ground symbols point down. All grounds with the same symbol are one node.
- `R1`, `C3`, `U2` and `D1` are designators for resistor, capacitor, chip and diode. The parts list uses the same names.
- A bar over a name, a `#` or an `n` in front (`RESET#`, `nCS`) means active low: the signal does its job at 0 V.
- A small capacitor next to every chip, often 100 nF, is for **decoupling**. It delivers the short current pulses that the long supply line cannot, so it belongs right at the supply pins.

To understand an unknown schematic, find the supplies first, then the connectors, then follow one signal at a time.

### Reading a datasheet

You rarely read all of it. Go to these places, in this order:

1. **First page:** what it is, and whether it fits at all.
2. **Pin description:** which pins must be connected, and to what.
3. **Absolute maximum ratings:** beyond these it breaks. They are not a place to work.
4. **Recommended operating conditions:** inside these, everything else in the document is true.
5. **DC characteristics:** currents and logic levels.
6. **Timing:** diagrams and a table with min and max.
7. **Typical application:** a circuit that the manufacturer has tested.

Use the **min** and **max** columns for a design. **Typ** describes an average part at room temperature and promises nothing.

Two chips understand each other when the sender's worst output is better than the receiver's worst input:

- high level: `VOH(min) ≥ VIH(min)`
- low level: `VOL(max) ≤ VIL(max)`

What is left over is the **noise margin**.

Timing works the same way. A receiver needs its data stable for the **setup time** before the clock edge and for the **hold time** after it. Check setup with the slowest path (all maximum delays) and hold with the fastest path (all minimum delays).

## Worked Example

**A button line needs a clean edge. The schematic shows a 10 kΩ pull-up to 5 V and 47 nF to ground. The logic input behind it has `VIH = 0.7 × VCC`. How long after the button is released does the input read high?**

1. **Schematic.** The capacitor charges from 5 V through 10 kΩ. `RC = 10 kΩ × 47 nF = 470 µs`.
2. **Datasheet.** At `VCC = 5 V`, a high level is guaranteed from `0.7 × 5 = 3.5 V`.
3. **Calculate.** `3.5 = 5 × (1 - e^(-t/RC))` gives `t = -RC × ln(0.3) = 1.2 × RC = 566 µs`.
4. **Predict the picture.** The rise time is `2.2 × 470 µs ≈ 1 ms`. At 1 V/div and 500 µs/div, the edge is 5 divisions high and climbs from 10 % to 90 % in about 2 divisions. Trigger on the rising edge at 2.5 V.
5. **Compare.** If the measured edge is twice as slow, some other part adds capacitance or the resistor is not what the schematic says.

You can try this in lowlvl-sim: build the circuit, choose **Probe** (`P`), click the node and press **Run**.

## Common Pitfalls & Safety Notes

> [!CAUTION] The ground clip is earth
> On most mains-powered oscilloscopes, the ground clip is connected to the protective earth of the wall socket. Clip it only to the ground of a circuit that is isolated from mains. On any other point it makes a short circuit through the oscilloscope.

- **Probe set to 10x, channel to 1x.** Every voltage reads ten times too small.
- **Long ground lead.** It is an inductor and adds ringing that is not in your circuit. Use the short spring for fast edges.
- **Time per division too slow.** A fast signal can then look like a slow one (aliasing). Start fast and slow down.
- **Designing with typical values.** The circuit works on your desk and fails in the cold.
- **Designing at the absolute maximum.** The document promises survival there at best, not operation.
- **5 V into a 3.3 V part.** Check the input's maximum rating, often `VCC + 0.3 V` or `VCC + 0.5 V`, before you connect it.
- **Trusting a crossing.** No dot means no connection. When in doubt, check with the continuity test, with the power off.

## Hands-On Exercises

Do them in this order. Level 3 opens when all twelve are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

- `l2-read-the-scope`: Read a waveform (bench lab)
- `l2-scope-controls`: Choose the right scope setting (bench lab)
- `l2-pwm-scope-lab`: Measure two signals in the simulator (bench lab)
- `l2-rc-rise-time`: Shape an edge with an RC filter
- `l2-time-constant-lab`: Read a time constant from the screen (bench lab)
- `l2-schematic-to-netlist`: Turn a schematic into a netlist
- `l2-datasheet-limits`: Find the limits in a datasheet
- `l2-timing-budget`: Work out a timing budget
- `l2-probe-loading`: Choose the right probe (bench lab)
- `l2-blank-desk`: Blank desk: sensor, button, fan and display (blank desk)
- `l2-why-did-it-smoke`: Why did it fail? (fault finding)
- `l2-sensor-input`: Design a protected sensor input (mini-capstone)

```sh
lowlvl start l2-read-the-scope
lowlvl check l2-read-the-scope
lowlvl hint l2-read-the-scope
```

## Book References

- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §2.23.8 RC Time Constant, pp. 105-107. §7.2.1 Drawing a Circuit Schematic, pp. 556-558. §7.4 Oscilloscopes, pp. 575-592, with §7.4.6 Measuring Things with Scopes, pp. 586-590. §7.5.6 Oscilloscope Probes, pp. 600-607
- *Introductory Circuit Analysis*, 14th ed. (Boylestad, Olivari): §10.5 The Charging Phase, pp. 414-421. §25.2 to §25.4 Pulse Waveforms, pp. 1035-1043. §25.7 Attenuator and Compensating Probe, pp. 1053-1055
- *Beginner's Guide to Reading Schematics*, 4th ed. (Gibilisco): Chapter 3, PDF pp. 42-82
- *Electronic Devices*, Conventional Current Version (Floyd): §2-9 The Diode Datasheet, pp. 67-70
- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §1.6 logic levels and noise margins, pp. 21-24. §3.5 Timing of Sequential Logic, pp. 140-146
