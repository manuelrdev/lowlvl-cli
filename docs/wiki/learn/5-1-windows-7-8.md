---
id: "5-1-windows-7-8"
title: "Lesson 5.1: Unlock Windows 7 & 8"
track: "guided-learning"
module: 5
module_title: "Advanced Systems"
step: 1
duration_min: 6
difficulty: "advanced"
modes: ["cli"]
prereqs: ["0-3-navigation", "4-2-memory"]
objectives:
  - "Install the two optional windows"
  - "Change single bits of a register on paper and with the tool"
---
Two windows of lowlvl-cli are optional: **7** RTOS/GDB looks into running firmware, and **8** Hex/Mem/SVD works with memory and registers. They are small Python programs. They need no memory until you use them.

## Predict

:::predict
A register holds `0x10`. You flip bit 3. What is the new value?
---
`0x18`. Bit 3 is worth 8, and `0x10` is 16. Bit 3 was 0, so it becomes 1: 16 + 8 = 24 = `0x18`.
:::

## Run

:::lab
Press `5` for Libs & Pkgs, then `2` for Packages. Choose **Hex/Mem/SVD** and press [[Enter]]. Read what the dialog says, then confirm with [[Y]].
:::

Do the same for **RTOS/GDB** if you want it. Then open window 8 with [[Alt+H]] and run:

```text
flip 0x10 3
word 0xAA
```

## Investigate

`word` shows a number in decimal, binary and hexadecimal. One hexadecimal digit is exactly four bits, so `0xAA` is `1010 1010`.

A register is a number whose bits are switches of the hardware. An **SVD** file is the maker's list of all registers and the names of their bits.

:::check You want to know if bit 5 of a value is set. Which operation helps?
( ) value + 32 :: This changes the value and does not tell you what it was.
(x) value & 0x20 :: Only bit 5 is left. The result is not zero if the bit is set.
( ) value | 0x20 :: This sets the bit, so you no longer know what it was.
:::

## Modify

Use the calculator to keep only the lower four bits of `0xAB`.

:::hint 1
You need a mask that has ones only in the bits you keep.
:::
:::hint 2
Four ones are `0x0F`. The operation is `and`.
:::
:::hint 3
```text
calc 0xAB and 0x0F
```

The result is 11, which is `0xB`.
:::

## Make

Compile a sketch, export it with [[Ctrl+Alt+S]] and look at its first 64 bytes, for example with `dump firmware.bin 0x40`.

:::check
- [ ] Window 8 opens
- [ ] `flip 0x10 3` gives the value you predicted
- [ ] You looked into a file with `dump`
:::

:::deep-dive
The commands of both windows are in [Library & Package Manager](wiki:packages/modules). [Level 6](wiki:roadmap/level-6) programs registers directly.
:::
