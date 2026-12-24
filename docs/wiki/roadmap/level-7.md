---
title: "Level 7: Serial Buses & Sensor Drivers"
description: "UART, SPI and I2C at the signal level, and a sensor driver written from its datasheet."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 6](wiki:roadmap/level-6).

You need `avr-gcc` from Level 5 and the C compiler from Level 3.

## Core Concept

### Three buses

| | UART | SPI | I2C |
|---|---|---|---|
| Wires | TX, RX | SCK, MOSI, MISO, one select per chip | SCL, SDA |
| Clock | None, both sides agree on a speed | From the master | From the master |
| Chips | 2 | Several | Up to about 100 |
| Typical speed | 9600 baud to 1 Mbaud | 1 MHz to 50 MHz | 100 kHz or 400 kHz |
| Bits per byte | 10 (8N1) | 8 | 9 |
| Bit order | Lowest first | Usually highest first | Highest first |
| Chip answers | No | No | Yes, with an acknowledge bit |

Every bus also needs a common ground. It is the most frequently forgotten wire.

### UART

The line rests at 1. A **start bit** 0 announces the byte, eight data bits follow, and a **stop bit** 1 ends it:

```text
idle  start  b0  b1  b2  b3  b4  b5  b6  b7  stop  idle
 1      0    1   0   0   0   0   0   1   0    1     1      'A' = 0x41
```

The receiver starts its own clock at the falling edge and looks at each bit in its middle. By the stop bit, both clocks may have drifted apart by less than half a bit. In practice, keep the difference below about 2 % on each side. If the stop bit is not 1, that is a **framing error**, and usually the speed is wrong.

### SPI

The master selects a chip by pulling its select line to 0 and then sends clock pulses. With each pulse one bit goes out on MOSI, and one comes in on MISO at the same time. To read, you send a byte that does not matter.

The **mode** says how clock and data belong together:

| Mode | Clock at rest | Data is read on |
|---|---|---|
| 0 | 0 | The rising edge |
| 1 | 0 | The falling edge |
| 2 | 1 | The falling edge |
| 3 | 1 | The rising edge |

Many sensors accept modes 0 and 3. The datasheet shows it as a timing diagram.

### I2C

All chips share two wires, and nobody ever drives them to 1. A chip can only pull a line to 0, and **pull-up resistors** (often 4.7 kΩ) bring it back to 1. This is how several chips can share a wire without a short circuit.

To read a register, the master sends:

```text
START  address+0  register  START  address+1  data ... data  STOP
```

The address has 7 bits. It is shifted left by one, and the lowest bit says read (1) or write (0). After each byte the receiver pulls SDA to 0: **ACK**. If nobody does, the line stays at 1: **NACK**. After the address byte that means there is no chip with this address, or it is busy. The master itself sends NACK after the last byte it wants to read.

### From the datasheet to a driver

1. **Address and bus mode.** Find them, and whether a pin changes the address.
2. **Identity.** Read a chip ID register first. If it is right, wiring, address and mode are right too.
3. **Set-up.** Which registers switch the measurement on, and how long does it take?
4. **Reading.** Read values that belong together in one transfer. Note the byte order.
5. **Checking.** Test every answer from the bus and the checksum, if there is one.
6. **Converting.** Use the formula from the datasheet. Watch the size of intermediate results.

A driver reports errors to its caller. It never returns old or damaged values as if they were good.

### Checksums

Long wires, motors and loose plugs change bits. A **parity bit** finds one wrong bit, but not two. A **CRC** treats the data as one long binary number, divides it by a fixed polynomial and sends the remainder. The division uses XOR instead of subtraction, so it needs only shifts. An 8-bit CRC lets through about one in 256 random errors, and with a suitable polynomial it finds every single wrong bit.

A CRC finds errors. It does not protect against intent, because anybody can calculate it.

### Find a bus fault layer by layer

Do not change the code first. Ask from the bottom to the top, and stop at the first "no":

| Question | Tool | If not |
|---|---|---|
| Is the supply right, and is ground common? | Multimeter | Wiring, regulator |
| Does the line rest at the right level? | Multimeter | Pull-ups missing, line held low |
| Are there edges, and are they steep enough? | Oscilloscope | Pin number, pull-ups too large |
| Is the timing right? | Logic analyzer | Baud rate, SPI mode |
| Does the chip answer? | Logic analyzer, I2C scan | Address, chip select, reset pin |
| Are the bytes right? | Print them in hexadecimal | Byte order, register number |
| Is the number right? | A known value | Formula, overflow |

> [!TIP] Principal Engineer's Notebook
> The first thing I read from any new sensor is its ID register. It never changes, the datasheet prints the value, and if it is right, seven things are right at once. I do not touch the measurement registers before that.

## Worked Example

**A weather sensor on I2C at 100 kHz delivers 8 bytes. The program reads it 10 times per second. How much time does the bus need, and is that a problem?**

1. **Bytes on the bus.** Address, register, address again, 8 data bytes: 11 bytes.
2. **Clocks.** 11 x 9 = 99, plus about 3 for the two STARTs and the STOP: 102.
3. **Time.** 102 / 100 kHz = 1.02 ms.
4. **Load.** 10 x 1.02 ms = 10.2 ms per second, about 1 %.
5. **In the program.** If the driver waits for each byte, `loop()` stands still for 1 ms, 10 times per second. A button or a blinking LED will not notice. A motor controller with a cycle of 0.5 ms would, and there an interrupt driver or SPI is the better choice.

At 400 kHz the same transfer takes 0.26 ms.

## Common Pitfalls & Safety Notes

> [!CAUTION] 5 V destroys 3.3 V parts
> Most modern sensors work with 3.3 V. A 5 V output on their pins can destroy them. Use a level shifter, or a breakout board that has one.

- On UART, connect TX to RX and RX to TX.
- Datasheets sometimes give the I2C address already shifted (0xEE instead of 0x77). If a chip does not answer, try half the number.
- No pull-up resistors, no I2C. With too many boards in parallel, all with their own resistors, the lines may no longer reach 0.
- A wrong SPI mode often gives values that are almost right, shifted by one bit.
- Do not wait forever for a flag. If a wire is loose, the program hangs. Count the passes and return an error.
- Calculate the CRC over exactly the bytes the datasheet names, in the order in which they arrive.

## Hands-On Exercises

Do them in this order. Level 8 opens when all eleven are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#six-kinds-of-exercises).

- `l7-bus-numbers`: Calculate bus timing
- `l7-uart-decode`: Decode a UART signal
- `l7-spi-bitbang`: Make SPI with four pins
- `l7-bme280-id`: Read a chip ID over SPI and I2C
- `l7-build-bus-sensor`: Build it: a sensor on a live I2C bus (breadboard build)
- `l7-crc8`: Protect data with a CRC
- `l7-sht31-driver`: Write a sensor driver from its datasheet (thought to code)
- `l7-blank-desk`: Blank desk: plan the buses (blank desk)
- `l7-why-is-it-silent`: Why does the chip not answer? (fault finding)
- `l7-bme280-temperature`: Read a calibrated temperature
- `l7-sensor-node`: Run two sensors from one C++ driver (mini-capstone)

```sh
lowlvl start l7-bus-numbers
lowlvl check l7-bus-numbers
```

### Breadboard build with firmware

You get a schematic, a kit and an empty breadboard, and you also write the firmware. Every layout that is electrically right passes: the checker reads nets, voltages and currents, never the holes. The checker measures the circuit first and then runs your program in **your** circuit. These rules hold for every build:

- A **dot** joins lines. Lines that cross without a dot are not connected.
- The drawing shows what is joined, not where it sits. Decide yourself which row becomes which net.
- The **Schematic** tab of lowlvl-sim draws what you have really wired. Compare it with the drawing here.

#### Build: a sensor on a live I2C bus

Two wires, two chips and two resistors that are easy to forget.

![l7-build-bus-sensor: U1 and U2 share SDA and SCL, each with a pull-up of 4.7 kΩ](schematics/l7-build-bus-sensor.svg)

**Parts kit and orientation**

| Part | Value | Orientation |
|---|---|---|
| U1 | ATmega328P on an Arduino UNO | The dot marks pin 1 of the chip. The board labels its pins: `5V`, `GND` |
| U2 | BME280 breakout board, address `0x77` | `VIN` to +5V, `GND` to GND, `SDI` is SDA, `SCK` is SCL |
| R1, R2 | 4.7 kΩ each (yellow, violet, red) | None. One from SDA to +5V, one from SCL to +5V |

**Your task**

Wire the bus, then write the driver: check the chip ID, wake the sensor, read its raw temperature, and report a missing chip. To watch your sketch run, open the exercise folder in `lowlvl-cli` and flash the simulator with `Ctrl+U`. The [Circuit Simulator guide](wiki:guides/circuit-simulator) shows how to link the two. `lowlvl check` compiles the sketch itself.

```sh
lowlvl start l7-build-bus-sensor
lowlvl open l7-build-bus-sensor
lowlvl check l7-build-bus-sensor
```

**Before you power on**

- The − rail is joined to the `GND` pin of the board. A common ground is what makes 5 V mean the same on both sides. That includes the `GND` of U2.
- U2 is a **breakout board** with its own regulator. A bare BME280 allows 3.6 V at most.
- SDA and SCL are two different rows, and each has its own resistor.
- SDA and SCL are not swapped.

**Expected behavior**

- Without a program, SDA and SCL rest at 5 V.
- The serial monitor shows `id 0x60`, then a line such as `raw 516424` four times a second.
- Raise the temperature in the inspector of U2, and the number grows.

**It doesn't do that? Quick bench triage**

- **Always `sensor missing`:** SDA and SCL are swapped, or the address is not 0x77.
- **The bus works in the simulator, but the check complains about SDA or SCL:** a pull-up is missing. The weak ones inside the chip hide that on a short bus, until the cable gets longer.
- **`raw 524288` on a real sensor:** it still sleeps. That is the value before the first conversion.

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris), online chapter: §9.3.5 serial I/O, SPI pp. 542.e14-542.e22, UART pp. 542.e23-542.e29
- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §13.5.5 Serial Interfaces, pp. 884-892; §13.5.6 Level Conversion, p. 892; §12.6.9 Pullup and Pulldown Resistors, p. 779
- *Digital Design*, 6th ed. (Mano, Ciletti): §3.8 parity, PDF pp. 224-233
- Bosch BME280 and Sensirion SHT3x-DIS datasheets

The books do not explain CRCs. That part was written for this roadmap.
