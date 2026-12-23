---
id: "2-3-plotter"
title: "Lesson 2.3: Measure with the Braille Plotter"
track: "guided-learning"
module: 2
module_title: "Sensing & Live Telemetry"
step: 3
duration_min: 9
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["2-1-potentiometer", "2-2-serial"]
playground_example: "potentiometer"
sim_project: "2-1-potentiometer.lsim"
starter: "2-1-potentiometer"
verify: "compile"
objectives:
  - "Plot named values as live traces"
  - "Measure peak-to-peak, RMS and time between two points"
---
The Plotter draws the numbers that a sketch prints. It uses Braille characters, which hold 2 × 4 dots each, so it works in every modern terminal. Each printed line is one sample. Write `label:value` to name a trace:

```output title="Two traces"
raw:512 avg:498.20
raw:530 avg:501.38
```

## Predict

:::predict
You turn the knob quickly from one end to the other. Which trace arrives first, `raw` or `avg`?
---
`raw`. The average keeps 90 % of its old value in each step, so it needs about 20 samples to get close.
:::

## Run

:::lab
Run the sketch from lesson 2.1, open the Plotter and sweep the knob over its full range.
:::

:::mode playground
Press `4` for the Plotter while the sketch runs, then move the **A0** slider from one end to the other.
:::
:::mode sim
Flash the sketch from lesson 2.1, press [[Alt+L]] in `lowlvl-cli` and drag the knob in the simulator.
:::
:::mode hardware
Flash the sketch from lesson 2.1, press [[Alt+L]] and turn the knob.
:::

## Investigate

In `lowlvl-cli`, [[Alt+M]] switches to **Advanced**. Then:

1. [[Space]] pauses the picture.
2. [[A]] and [[B]] select a cursor. [[←]] and [[→]] move it.
3. The span between the cursors shows Δt, 1/Δt and ΔY.
4. The statistics line shows **Pk-Pk** and **RMS**.

**Peak-to-peak** is the highest value minus the lowest. **RMS** is a kind of average that tells how much power a signal carries. For a repeating signal, put A and B on two equal points: 1/Δt is then the frequency.

:::check Cursor A and cursor B mark two neighboring peaks. Δt is 20 ms. What is the frequency?
( ) 20 Hz :: 20 ms is the time for one turn, not the number of turns.
(x) 50 Hz :: 1 / 0.020 s = 50 turns per second.
( ) 500 Hz :: Check the units: 20 ms is 0.020 s, not 0.002 s.
:::

## Modify

Make `avg` calmer. It should need about twice as long to follow a jump.

:::hint 1
The two factors decide how much of the old value stays.
:::
:::hint 2
They must add up to 1. Keep more of the old value than 0.9.
:::
:::hint 3
```cpp
smooth = smooth * 0.95 + raw * 0.05;
```
:::

## Make

Sweep the knob over its full range, pause, and write down the peak-to-peak value of `raw`.

:::check
- [ ] Two named traces move when you turn the knob
- [ ] You measured a peak-to-peak value near 1023
- [ ] Your calmer `avg` lags behind more than before
:::

:::deep-dive
Triggers, FFT and CSV export are in the [Braille Plotter Lab](wiki:guides/braille-plotter).
:::
