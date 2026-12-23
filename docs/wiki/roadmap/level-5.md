---
title: "Level 5: Arduino & Rapid Prototyping"
description: "Digital and analog pins, PWM, timing without blocking, and serial output with the Arduino core."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 4](wiki:roadmap/level-4).

The checker compiles your sketch for an Arduino UNO and runs it in the simulator. For that it needs the package "Arduino AVR Boards" from the Boards Manager of `lowlvl-cli`. You need no real board. If you have one, the same sketches run on it.

## Core Concept

### setup and loop

`setup()` runs once after a reset. `loop()` then runs again and again. Behind the scenes the Arduino core provides `main()`, sets up a timer for `millis()` and calls your two functions.

The faster `loop()` returns, the faster your sketch reacts. That is the most important idea of this level.

### Digital pins

| Mode | Use | Reads or gives |
|---|---|---|
| `OUTPUT` | LEDs, control signals | HIGH is 5 V, LOW is 0 V |
| `INPUT` | A signal that is always driven | The level outside |
| `INPUT_PULLUP` | Buttons and switches to GND | HIGH when open, LOW when closed |

An input that is connected to nothing **floats** and reads anything. The pull-up, 20 kΩ to 50 kΩ inside the chip, holds it HIGH. A button to GND then reads LOW when pressed, which feels upside down at first.

### Analog input and PWM

`analogRead()` compares the voltage on A0 to A5 with the supply and returns 0 to 1023. At 5 V, one step is about 4.9 mV. A reading takes about 0.1 ms.

`analogWrite()` makes no analog voltage. It switches the pin on and off quickly. The share of the time that it is on is the **duty cycle**: 128 of 255 is about 50 %. An LED looks half as bright, and a motor gets half the voltage on average. On an UNO this works on pins 3, 5, 6, 9, 10 and 11, at 490 Hz or 980 Hz.

### Timing without waiting

`delay(500)` stops everything: no button is read and no byte is answered. Compare times instead:

```cpp
if (millis() - last >= 500) {
  last += 500;
  // act
}
```

`millis()` starts again at 0 after 49.7 days. The subtraction still gives the right result, because unsigned arithmetic wraps around in the same way. `millis() >= last + 500` does not.

With this pattern several things can run at different speeds. Add a state variable, and you have the state machine from Level 3.

### Buttons bounce

A contact closes and opens several times within a few milliseconds before it rests. To count each press once, accept a new state only when it has not changed for about 20 ms.

### The serial port

`Serial.begin(9600)` sets the speed. At 9600 baud a byte takes about 1 ms, so `Serial.available()` is usually 0 or 1 when `loop()` is fast. Collect the bytes in a buffer until the newline arrives, and check the length before you store.

### Memory

| Memory | Size on an ATmega328P | Contents |
|---|---|---|
| Flash | 32 KB | Program, `PROGMEM` tables |
| RAM | 2 KB | Variables, stack, and every text without `F()` |
| EEPROM | 1 KB | Settings that survive a power cut |

Text in quotes takes RAM too. `Serial.println(F("Ready"))` leaves it in flash. For tables, use `PROGMEM` and `pgm_read_byte()`. The EEPROM survives about 100,000 writes per cell, so never write to it in every pass of `loop()`.

### Think before you wire

An example sketch tells you which pin somebody else used. For your own device, fill in a pin table first: signal, direction, voltage, special function, level at reset. Then ask for each output whether the pin can drive the load at all. A pin drives an LED through a resistor. A relay, a motor or a strip needs a transistor, and a coil also needs a diode.

> [!TIP] Principal Engineer's Notebook
> "It works on the UNO" says little about another board. On an ESP32-S3 I check four things before the first wire: 3.3 V only, no strapping pin for a button, no pin that the flash uses, and the ADC on a pin that works together with Wi-Fi. The table in [How an Engineer Thinks](wiki:roadmap/engineering-playbook) has them for five chip families.

## Worked Example

**A fan has to run at a speed set by a knob, and a status LED has to blink once per second. How do both fit into one loop?**

1. **Pins.** Knob on A0, transistor for the fan on pin 9 (it supports PWM), LED on pin 13.
2. **Two jobs, two speeds.** Reading the knob every 50 ms is enough. The LED changes every 500 ms.
3. **One variable for each job:**

```cpp
unsigned long lastKnob = 0, lastBlink = 0;

void setup() {
  pinMode(9, OUTPUT);
  pinMode(13, OUTPUT);
}

void loop() {
  unsigned long now = millis();
  if (now - lastKnob >= 50) {
    lastKnob += 50;
    analogWrite(9, analogRead(A0) / 4);
  }
  if (now - lastBlink >= 500) {
    lastBlink += 500;
    digitalWrite(13, !digitalRead(13));
  }
}
```

4. **Check it.** A pass takes about 0.1 ms when it reads the knob and far less otherwise. Neither job disturbs the other.

## Common Pitfalls & Safety Notes

> [!CAUTION] A pin is not a power supply
> An ATmega328P pin should carry at most 20 mA, and 40 mA can destroy it. Drive motors, relays and LED strips through a transistor, and put a diode across anything with a coil.

- Never connect more than 5 V to a pin of an UNO. Many newer boards accept only 3.3 V.
- Use `unsigned long` for times. An `int` overflows after 32.8 seconds.
- `analogWrite(9, 256)` does not mean "a bit more than full". Limit the value to 255.
- `Serial.read()` returns -1 when nothing has arrived. Ask `available()` first.
- Pins 0 and 1 belong to the serial port. Leave them free.
- The `String` class takes blocks from a very small heap. Prefer a `char` array of fixed size.

## Hands-On Exercises

Do them in this order. Level 6 opens when all nine are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

### Warm up in the browser

These three labs run in the website's playground. You need no board and no installation. The page tells you when it has seen the result.

| Lab | Task |
|---|---|
| [Blink](site:?example=blink&lesson=5-blink&return=wiki/roadmap/level-5/#playground) | Make the LED blink faster |
| [Button](site:?example=button&lesson=5-button&return=wiki/roadmap/level-5/#playground) | Switch the LED with a button |
| [Analog input](site:?example=potentiometer&lesson=5-knob&return=wiki/roadmap/level-5/#playground) | Watch a knob in the Serial Plotter |

### Exercises

- `l5-button-led`: Read a button
- `l5-blink-millis`: Blink without delay()
- `l5-analog-pwm`: Dim an LED with a knob
- `l5-debounce`: Count button presses
- `l5-serial-commands`: Obey commands from the serial port (thought to code)
- `l5-flash-table`: Keep a table in flash
- `l5-blank-desk`: Blank desk: a plant monitor with an ESP32-S3 (blank desk)
- `l5-why-does-it-freeze`: Repair a sketch that freezes (fault finding)
- `l5-crossing`: Build a pedestrian crossing (mini-capstone)

```sh
lowlvl start l5-button-led
lowlvl check l5-button-led
```

## Book References

- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §13.4 Arduino, pp. 864-873; §13.5.1 Switches and debouncing, pp. 874-878; §13.5.2 Analog Inputs, pp. 878-879; §13.5.3 High-Power Digital Outputs, pp. 879-883; §13.5.5 Serial Interfaces, pp. 884-892
- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §3.4 state machines, pp. 121-137
