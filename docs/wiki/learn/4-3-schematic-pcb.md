---
id: "4-3-schematic-pcb"
title: "Lesson 4.3: From Breadboard to Schematic & PCB"
track: "guided-learning"
module: 4
module_title: "Signals, Memory & Hardware Design"
step: 3
duration_min: 8
difficulty: "intermediate"
modes: ["sim"]
prereqs: ["4-1-pwm"]
sim_project: "4-1-pwm.lsim"
objectives:
  - "Find the same connection in three views"
  - "Arrange a small circuit board"
---
The simulator shows one circuit in three views. The **breadboard** shows where the parts are. The **schematic** shows how they are connected. The **PCB** shows the copper of a real board.

A **net** is everything that is connected by wire. It has one voltage and is the same in every view.

## Predict

:::predict
You move the resistor to other holes on the breadboard and connect it in the same way. What changes in the schematic?
---
Nothing. The schematic knows only nets, and the nets are the same.
:::

## Run

:::lab
Open the circuit and look at it with the keys `1`, `2` and `3`.
:::

1. In the breadboard (`1`), point at the yellow wire. The whole net lights up, with its voltage.
2. In the schematic (`2`), find the same net: `NET_D9`.
3. On the PCB (`3`), find the copper trace between pin D9 and the LED.

## Investigate

The thin straight lines on the PCB are the **ratsnest**. Each one is a connection that must become a trace. Boards have two copper layers, so that traces can cross. A **via** is a hole with copper that connects both layers.

The breadboard and the scope probe are missing on the PCB. They are tools, not parts of the product.

:::check Two traces on the same layer cross. What does that mean?
(x) A short circuit :: Copper touches copper. One of them must change to the other layer.
( ) Nothing, traces are insulated :: Only traces on different layers are insulated from each other.
( ) A faster signal :: It connects two nets that should be separate.
:::

## Modify

Make the board tidy: short traces and no needless vias.

:::hint 1
Put parts that belong together close to each other.
:::
:::hint 2
Drag a footprint to move it and press `R` to turn it. The traces follow.
:::
:::hint 3
Put the LED and R1 next to pin D9 of the UNO. Turn R1 until its pad for the LED faces the LED. Switch the ratsnest on to see which pads belong together.
:::

## Make

Add a second LED with its own 220 Ω resistor on pin 10 in the breadboard view. Then follow it through the schematic to the PCB.

:::check
- [ ] You found `NET_D9` in the breadboard and in the schematic
- [ ] You moved a footprint and its traces followed
- [ ] The second LED appears in all three views
:::

:::deep-dive
The PCB tab is a preview and cannot export files for a manufacturer. See the [Circuit Simulator](wiki:guides/circuit-simulator) guide.
:::
