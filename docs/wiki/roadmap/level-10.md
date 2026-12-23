---
title: "Level 10: Custom Firmware Capstone"
description: "One complete firmware from an empty file: startup, drivers, scheduling, protocol and tests."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 9](wiki:roadmap/level-9).

You need the C compiler from Level 3 and `avr-gcc` from Level 5.

## Core Concept

### The product

You build a thermostat. It measures the temperature, switches a heater, takes commands over the serial port, remembers its setting without power, and comes back by itself after a crash. Small as it is, it has every part of a real product.

### Layers

```text
main.c        order of start, main loop, commands
control.c     decides: heater on or off, fault or not
protocol.c    lines with checksum
settings.c    two slots in the EEPROM
bme280.c      sensor and I2C
```

The upper three modules under `main.c` know nothing about the chip. They compile on your computer, and you test them there in milliseconds, including cases that hardly ever happen on the desk. Only `bme280.c` and `main.c` touch registers.

`settings.c` needs the EEPROM all the same. It calls `storage_read()` and `storage_write()`, and the program supplies them: an array in the test, the real EEPROM in the firmware. This is the most useful trick for testable firmware.

### Decide what happens when it goes wrong

Write this table before the code. Each line becomes a test:

| Event | Reaction |
|---|---|
| Sensor does not answer once | Go on with the last value |
| Sensor does not answer three times in a row | Heater off, report a fault |
| Sensor is back | Set it up again, clear the fault |
| Line with a wrong checksum | No answer, the sender repeats it |
| Command with a wrong value | Answer ERR, change nothing |
| Power cut while saving | The old setting is still valid |
| Program hangs | Watchdog reset, report the cause |

A **fail-safe** state is the state a device takes when it no longer knows what is right. For a heater it is off. For the fan of a power amplifier it is on.

### Order of the start

1. Read and clear the cause of the reset, switch the watchdog off.
2. Bring the outputs into the safe state.
3. Set up timer and serial port.
4. Load the settings and check them, use defaults if they are not valid.
5. Allow interrupts, switch the watchdog on.
6. Report the start.

### The main loop

The loop never waits. It asks: Is there a character? Is it time to measure? Interrupts only put things aside: a character in the ring buffer, a tick in the counter. If each pass is short, the program needs no RTOS.

### Testing from the outside

The checker runs your compiled program on a simulated ATmega328P. It sees only pins and the serial port, as a customer would. It changes the temperature, takes the sensor away, sends damaged lines and lets the program hang. On a real board you do the same with a warm finger, a loose wire and a terminal.

### Hardware and firmware decide together

Fill the gaps that software cannot fill with hardware. A pull-down resistor keeps the heater off while the chip starts, a thermal fuse works even if the program does not, and a capacitor of a few hundred microfarads gives the EEPROM time to finish its write. The page [How an Engineer Thinks](wiki:roadmap/engineering-playbook) has the whole order, from requirements to bring-up. Use it as your checklist here.

> [!TIP] Principal Engineer's Notebook
> A project is finished when I can answer three questions without looking: what happens if the power fails at the worst moment, what happens if the sensor cable breaks, and how will I find out what went wrong in a device that is 500 km away? Until then it is a demonstration.

## Worked Example

**The main loop sends an answer of 24 characters and waits until all are out. Can it lose commands that arrive in the meantime?**

1. **Time to send.** 24 x 10 bits / 115200 baud = 2.1 ms.
2. **Bytes that arrive.** At most the same number, 24.
3. **Without an interrupt.** The receiver of the ATmega328P holds two bytes. The third is in the shift register, and when a fourth arrives, one is lost. Most of the command is gone.
4. **With an interrupt.** Each byte goes to the ring buffer at once. The buffer needs room for 24 bytes, and with a size of 32 it holds 31.
5. **The measurement.** Reading the sensor takes about 0.6 ms, plus the calculation in float. If both happen in one pass, about 3 ms or 35 bytes come together, so 32 is too small.
6. **Decision.** 64 bytes, about 3 % of the RAM.

Do this calculation for every buffer. A buffer that is only just large enough fails at the customer's, not on your desk.

## Common Pitfalls & Safety Notes

> [!CAUTION] Do not control a real heater on mains voltage with this program
> It is a learning project. A real heater needs a certified power stage, a thermal fuse that works without software, and insulation from the mains. For your own experiments use an LED, or a small load at 5 V or 12 V.

- Add one module at a time and keep a version that works. `git commit` after each step.
- If nothing appears at the serial port, first send a single character right after the start.
- Look at `avr-size` after each step. Data and bss together should leave a few hundred bytes for the stack.
- `printf` and `float` are large. One `sprintf` adds about 1.5 KB of flash.
- An error that is ignored comes back somewhere else. Use the return value of every driver function.
- Test the watchdog on purpose. A watchdog that has never triggered may never have been switched on.

## Hands-On Exercises

Do them in this order. All seven together are the end of the roadmap. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

- `l10-plan`: Plan the budget (blank desk)
- `l10-blank-desk`: Blank desk: design the whole product (blank desk)
- `l10-protocol`: Receive commands safely
- `l10-settings`: Save settings that survive a power cut
- `l10-control`: Control a heater safely (thought to code)
- `l10-field-report`: Read the reports from the field (fault finding)
- `l10-capstone`: Build the thermostat (mini-capstone)

```sh
lowlvl start l10-plan
lowlvl check l10-plan
```

The first four exercises are the modules of the last one. In `l10-capstone` you copy them and add the sensor and the main program.

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §9.3 embedded I/O systems, from p. 542.e3 (online chapter); §3.4 finite state machines, pp. 121-137
- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §13.2 microcontrollers, pp. 844-850; §13.5.3 thermostat with hysteresis, p. 879; §13.5.5 serial interfaces, pp. 884-892
- Microchip ATmega328P and Bosch BME280 datasheets

The books do not cover saving settings safely or testing firmware on a computer. Those parts were written for this roadmap.
