---
id: "1-2-ohms-law"
title: "Lesson 1.2: Voltage, Current & Ohm's Law"
track: "guided-learning"
module: 1
module_title: "First Signals (Digital I/O)"
step: 2
duration_min: 9
difficulty: "beginner"
modes: ["sim", "hardware"]
prereqs: ["1-1-blink"]
sim_project: "1-2-ohms-law.lsim"
objectives:
  - "Burn a virtual LED and explain why it happened"
  - "Calculate the resistor that protects an LED"
---
**Voltage** pushes, **current** flows, **resistance** limits the flow. Ohm's law connects them: `I = V / R`. With volts and ohms you get amperes. 1 A is 1000 mA.

An LED does not follow this law. It holds an almost fixed voltage, about 1.8 V for a red one, and lets any current pass. Something else must limit the current.

## Predict

:::predict
A red LED is connected straight to a 5 V supply. What happens?
---
It burns out. The LED keeps about 1.8 V, and the other 3.2 V have almost no resistance to limit the current. The simulator calculates 320 mA. Its LEDs burn above 30 mA.
:::

## Run

:::lab
Open the circuit, press **Run** and read the red banner.
:::

:::mode playground
The browser playground does not calculate current. Read along: the numbers below are the ones that the simulator shows.
:::
:::mode sim
The banner says `Burnt LED (320 mA > 30 mA max)` and what to do about it. The LED stays dark until you repair the circuit and press **Reset**.

You do not need a sketch. This circuit has only a supply, an LED and a resistor that is not connected yet.
:::
:::mode hardware
> [!CAUTION] Do not try this with a real LED
> It gets hot, can crack, and can damage the pin that drives it. Burn the one in the simulator. Build only the repaired circuit.

For the repaired circuit, connect 5 V → LED (long leg) → 220 Ω → GND.
:::

## Investigate

With a 220 Ω resistor in the path, the resistor takes the rest of the voltage:

```text
Voltage across the resistor   5 V - 1.8 V   = 3.2 V
Total resistance              220 Ω + 10 Ω  = 230 Ω   (10 Ω inside the LED)
Current                       3.2 V / 230 Ω = 14 mA
```

:::check You replace 220 Ω with 1000 Ω. What happens to the LED?
( ) It burns faster :: More resistance means less current, so it is safer.
(x) It gets darker :: Only about 3 mA flow: 3.2 V / 1010 Ω.
( ) Nothing changes :: The voltage of the LED hardly changes, but the current does, and so does the brightness.
:::

## Modify

Repair the circuit in the simulator, then press **Reset**.

:::hint 1
The current must pass through the LED **and** the resistor, one after the other.
:::
:::hint 2
The resistor R1 is in the columns 14 to 18. The black wire skips it.
:::
:::hint 3
1. Click the black wire and press [[Del]].
2. Click the `-` terminal of the supply, then hole `A18`.
3. Press **Reset**. The banner goes away and the LED lights up.
:::

## Make

Choose a resistor that gives about 9 mA. Select R1, type its value in the inspector and point at a wire to read the current.

:::check
- [ ] You saw the burnt LED banner
- [ ] The repaired circuit shows no banner
- [ ] Your own resistor gives about 9 mA
:::

:::deep-dive
[Level 1 of the Learning Roadmap](wiki:roadmap/level-1) covers series and parallel circuits, power and the multimeter.
:::
