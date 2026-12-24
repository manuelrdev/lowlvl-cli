---
title: "How an Engineer Thinks: Blank Desk to Working Hardware"
description: "The steps from a sentence on paper to a working device: requirements, pins, protection, circuit board, bring-up and firmware."
translate: no
---
Copying a wiring diagram is easy, and it teaches you little. This page is about the other situation: the desk is empty, somebody has said what the device should do, and nobody has drawn anything yet.

Experienced engineers do not guess better than you. They ask the same questions in the same order each time, and they write the answers down. Keep this page open while you do the **Blank desk** exercises of Levels 2 to 10.

| Step | Question | Result on paper |
|---|---|---|
| 1 | What must it do, and what may it cost in energy? | Requirements, power budget |
| 2 | Which pin does what? | Pin table |
| 3 | What stands between the pin and the world? | Schematic |
| 4 | Will it still work on a circuit board? | Layout notes |
| 5 | How do inputs and outputs behave in time? | List of tasks with periods |
| 6 | In which order do I switch it on? | Bring-up list |
| 7 | How is the firmware divided? | Modules and their interfaces |

The example on this page is a small ventilation control: *"It measures temperature and humidity, runs a 12 V fan when the air is damp, shows the values, has one button, and reports over Wi-Fi."*

## Step 1: requirements and power budget

Turn each sentence into something you can check. "Runs a fan when the air is damp" is not a requirement. "Fan on above 65 %, off below 60 %, checked every 2 seconds" is one. If nobody can tell you the number, write down your own and mark it as an assumption.

Then ask what must **never** happen, and what the device does when a part fails. A fan that runs too long is annoying. A heater that runs too long burns the house down.

The **power budget** is a table with a line for every part. Use the peak from the datasheet, not the average:

| Part | Voltage | Average | Peak |
|---|---|---|---|
| ESP32-C6 with Wi-Fi | 3.3 V | 80 mA | 350 mA |
| Display (OLED) | 3.3 V | 12 mA | 20 mA |
| Sensor | 3.3 V | 0.5 mA | 1.5 mA |
| LED | 3.3 V | 5 mA | 5 mA |
| **3.3 V rail** | | **98 mA** | **377 mA** |
| Fan | 12 V | 250 mA | 400 mA |

- Add **30 % to 50 %** to the peak and choose the regulator for that: 377 mA × 1.5 is 565 mA, so take one for 600 mA or more.
- **Linear or switching?** A linear regulator from 12 V turns `(12 - 3.3) × 0.377 = 3.3 W` into heat. It would burn your finger. Use a switching converter. From 5 V it would be 0.64 W, which a part with a copper area can handle.
- **A motor needs more at the start**, often 3 to 8 times the running current.
- **On a battery**, the average counts: 2000 mAh / 98 mA is 20 hours. For a year you have to sleep nearly all the time.

The current of a rail can never be larger than what its source delivers. A USB 2.0 port gives 100 mA, and 500 mA after the device has asked for it.

## Step 2: pins and datasheets before wires

Fill in this table **before** the first wire. Moving a wire later takes a minute, moving a track on a finished board takes two weeks.

| Signal | Direction | Voltage | Needs | Pin | Level at reset |
|---|---|---|---|---|---|
| SDA, SCL | Both | 3.3 V | I2C, pull-ups | GPIO6, GPIO7 | High through the pull-ups |
| Fan | Output | 3.3 V to a gate | PWM | GPIO10 | **Must be low** |
| Button | Input | 3.3 V | Pull-up, interrupt | GPIO11 | High |
| Supply monitor | Input | 0 V to 3 V | ADC | GPIO2 | Any |

Five questions for each pin:

1. **Which voltage?** 5 V on a 3.3 V pin destroys it. *5 V tolerant* has to be written in the datasheet, for this very pin.
2. **Is it free when the chip starts?** Strapping pins are read at reset and decide how the chip boots. A button or a sensor that pulls such a pin the wrong way keeps the board from starting.
3. **Can it do the job?** Not every pin has ADC, PWM or an interrupt. Some are inputs only.
4. **What does it do before your code runs?** Most pins float. A gate that must be off needs a resistor to ground.
5. **How much current?** There is a limit per pin **and** a smaller one for all pins together.

### What to look for in five chip families

| | ATmega328P (UNO) | ESP32 | ESP32-S3 | ESP32-C6 (RISC-V) | STM32F411 |
|---|---|---|---|---|---|
| Logic | 5 V | 3.3 V, **not** 5 V tolerant | 3.3 V, **not** 5 V tolerant | 3.3 V, **not** 5 V tolerant | 3.3 V; pins marked *FT* accept 5 V as inputs |
| Pins that decide the start | `RESET` | GPIO0, 2, 5, 12, 15 | GPIO0, 3, 45, 46 | GPIO4, 5, 8, 9, 15 | `BOOT0`, `PB2` (BOOT1) |
| Taken already | D0 and D1 (serial), D13 (LED) | GPIO6 to 11 (flash), 16 and 17 with PSRAM | GPIO26 to 32 (flash), 33 to 37 with octal memory, 19 and 20 (USB) | GPIO24 to 30 (flash), 12 and 13 (USB), 16 and 17 (UART0) | PA13 and PA14 (debugger), PA11 and PA12 (USB) |
| Input only | A6, A7 (Nano): analog only | GPIO34 to 39, without pull-ups | None | None | None |
| ADC | A0 to A5, 10 bits | ADC2 does not work together with Wi-Fi | ADC1 on GPIO1 to 10 | GPIO0 to 6 | 12 bits, not 5 V tolerant in analog mode |
| PWM | D3, 5, 6, 9, 10, 11 | Almost any output pin | Almost any pin | Almost any pin | Only the pins of a timer channel |
| I2C, SPI | Fixed: A4, A5 and D10 to D13 | Almost any pin | Almost any pin | Almost any pin | A choice of a few pins for each bus |
| Current per pin | 20 mA for a safe design, 40 mA is the absolute limit | See *drive strength* in the datasheet | See the datasheet | See the datasheet | 25 mA absolute limit, PC13 to PC15 only 3 mA |
| All pins together | 200 mA absolute limit | See the limits for each supply pin | See the datasheet | See the datasheet | 120 mA absolute limit |

Modules differ from chips. A development board may use a "free" pin for its own LED or a battery divider. So read three documents: the datasheet of the chip, that of the module and the schematic of the board.

> [!TIP] Principal Engineer's Notebook
> I choose the pins with the fewest abilities first. Whatever needs the ADC gets an ADC pin, what must stay low at reset gets a pin without a boot function, and the button takes what is left. The other way round, the last signal always needs the one pin that is gone.

## Step 3: interface and protection

A pin is a signal, not a supply. For each load, ask in this order:

| Load | Connection | Why |
|---|---|---|
| LED up to about 10 mA | Pin, resistor, LED | The pin can deliver it. The resistor sets the current |
| LED strip, buzzer, small motor, relay coil | N-channel MOSFET or NPN transistor to ground | More current than a pin has, or another voltage |
| Motor in two directions | H-bridge driver | Four switches with a lock against short circuits |
| Fan or motor at 12 V | **Logic-level** MOSFET, diode, own supply path | The pin only charges the gate |
| 5 V sensor to a 3.3 V input | Divider (slow signals) or level shifter | The input must never see 5 V |
| I2C between 3.3 V and 5 V | Bidirectional level shifter | Both sides pull the same wire low |
| Mains voltage | A certified module with isolation. Not in this course | It kills |

The standard low-side switch, worth knowing by heart:

```text
12 V ----------+-------+
               |       |
             [Fan]   [Diode]   cathode to 12 V
               |       |
               +-------+
               |
             drain
GPIO --[100R]-- gate   N-channel MOSFET
          |
        [10k]  source
          |      |
GND ------+------+------------ also the ground of the 12 V supply
```

- **100 Ω at the gate** limits the short current that charges it.
- **10 kΩ to ground** keeps the fan off while the chip starts and its pins float.
- **The diode** takes over the current when the MOSFET switches off. Without it, the coil makes a voltage spike that destroys the transistor. Any coil needs one: relay, motor, solenoid.
- **Logic level** means that the datasheet promises a low `RDS(on)` at 3.3 V or 2.5 V. `VGS(th)` is only where it *begins* to conduct.
- **Heat** is `P = I² × RDS(on)`. 0.4 A through 50 mΩ makes 8 mW, so no heat sink is needed.

**MOSFET or bipolar transistor?** A MOSFET needs no current in the steady state and gets less hot at large currents. An NPN transistor is cheap and good up to about 100 mA to 200 mA, but it needs a base current of about a tenth of the load when you use it as a switch.

> [!CAUTION] The four most expensive mistakes
> A coil without a diode. 5 V on a 3.3 V pin. Two supplies without a common ground. An LED or a motor straight on a pin "just for a test".

## Step 4: from breadboard to circuit board

A breadboard forgives a lot at low speed and small currents. A circuit board does not forgive, but it is better in every way if you follow these habits:

- **One common ground.** Each voltage is measured against it. If sensor and chip have different grounds, no signal means anything.
- **100 nF at every supply pin**, as close as possible, on the breadboard too. A chip draws its current in short pulses, and a wire of 10 cm is too slow for them. Add 10 µF for the board and more for a radio.
- **Pull-ups and pull-downs** for each line that nobody drives at some moment: I2C (2.2 kΩ to 10 kΩ), buttons, reset, chip select, gates.
- **Track width follows current.** For 35 µm copper on an outer layer, 0.25 mm is common for signals. 1 A needs about 0.3 mm in theory if it may get 10 °C warmer, so take 0.5 mm to 1 mm. Use a calculator for IPC-2221 or IPC-2152 when it matters.
- **Think of the way back.** Current flows in a loop. The return of the motor must not run through the ground of the sensor, or the sensor measures the motor.
- **A ground plane** on one layer gives every signal a short way back. Do not cut it with a long track.
- **Keep apart** what is noisy (converter, motor, antenna) from what is sensitive (ADC, crystal).
- **Test points** for each supply, ground, the serial port and the bus. You will need them in step 6.

The **PCB Layout** tab of [lowlvl-sim](wiki:guides/circuit-simulator) shows your circuit as a two-layer board. It is a preview, but it already shows which connections cross.

## Step 5: talk to the inputs and outputs

**Inputs**

- **Which level means "pressed"?** With a pull-up, pressed is 0: *active low*. Translate it in one place, `bool pressed = !gpio_read(BUTTON);`, and never think about it again.
- **Contacts bounce** for a few milliseconds. Accept a change only when it has lasted for about 20 ms.
- **Analog values are noisy.** Take 8 or 16 samples and average them, or filter with `y += (x - y) / 8`. Averaging removes noise, not a wrong reference voltage.
- **Every sensor can fail.** Decide what an impossible value and a missing answer mean, before you write the driver.

**Outputs**

- **PWM frequency:** 25 kHz for a fan, so that nobody hears it. About 50 Hz for a hobby servo. 1 kHz or more for an LED, so that it does not flicker.
- **Set the level before the direction:** first the value 0, then *output*. The pin never shows a wrong pulse.

**Polling, interrupt or timer?**

| Method | Good for | Not for |
|---|---|---|
| Polling in the main loop | Buttons, slow sensors, anything that can wait 10 ms | Pulses shorter than one pass |
| Interrupt | Received bytes, encoder pulses, waking up | Calculations, waiting, printing |
| Timer hardware | PWM, exact periods, measuring pulse lengths | Decisions |
| DMA | Large blocks: display, audio | Single bytes |

**Never wait.** `delay(500)` makes the device deaf for half a second. Write a state machine instead: a state, the time when it began, and a question in each pass: has something happened that leads to the next state?

## Step 6: bring-up, one thing at a time

A new circuit is never switched on completely. This order finds each fault while there is only one place where it can be:

1. **Look.** Polarity, pin 1, solder bridges, wires in the wrong row.
2. **Power off:** measure the resistance between supply and ground. Close to 0 Ω means a short circuit. Do not go on.
3. **Power only**, without the chip or the loads if you can, and with a **current limit** of about 50 mA to 100 mA. Is each rail right? 3.3 V means 3.2 V to 3.4 V.
4. **Touch or measure the temperature.** Nothing should get warm.
5. **Blink.** This one LED proves supply, clock, programming tool, compiler and pin number.
6. **Serial port.** Print a text and the cause of the last reset. From now on the board can talk.
7. **One part at a time.** I2C scan, then the ID of the sensor, then its values. Only then the display.
8. **Loads last.** Motor with a current limit, first at 10 % duty cycle.
9. **Everything together**, and look at the 3.3 V rail with the oscilloscope while the fan starts and the radio sends.

If something fails, go **back to the last step that worked** and change one thing. Two changes at once tell you nothing.

> [!TIP] Principal Engineer's Notebook
> My bring-up notes have three columns: *expected*, *measured*, *what I conclude*. After a long evening they are worth more than my memory, and on the second board they save the whole evening.

## Step 7: divide the firmware

Draw a line between **what the device decides** and **how the chip does it**:

```text
application    fan on above 65 %, off below 60 %        no register, runs on your computer
driver         read an SHT31, check its CRC             knows the sensor, not the chip
HAL            i2c_write(), gpio_write(), millis()      knows the chip, decides nothing
```

The upper layer is tested on your computer in milliseconds. If you change the chip, only the lowest layer changes. The exercise `l4-portable-driver` builds exactly this.

### C or C++?

Both compile to the same instructions and reach the same registers. The question is what the compiler should check for you.

**C is the language of the hardware.** Learn it first:

- types with a known size: `uint8_t`, `int32_t`
- pointers, and structures that describe a block of memory
- masks and shifts for registers, `volatile` for everything that hardware changes
- startup code, interrupt handlers and drivers that anybody can use from any language

**Modern C++ adds checks that cost nothing at run time:**

- `constexpr` calculates tables and register values when compiling, and `static_assert` stops the build if they are wrong
- `enum class` does not let you mix a pin mode with an error code
- namespaces keep `init()` of the display apart from `init()` of the sensor
- RAII: a lock or a chip select is released on every way out of a function
- templates: one ring buffer for any type and size, without `void *`
- a class carries its own data, so two sensors need no copied code

**What embedded C++ leaves out.** `-fno-exceptions -fno-rtti` removes two features that need flash and unpredictable time. No `new` and no `std::string` in a loop: the heap breaks into small pieces until a request fails, perhaps after three weeks.

| Take C when | Take C++ when |
|---|---|
| The code is a driver that others will use | There are several of the same thing: sensors, motors, channels |
| The chip has only a C compiler, or a rule such as MISRA C applies | Configuration can be checked while compiling |
| It is startup code or a very small program | Something must be released on every path |
| The team or the existing code is C | The team knows which features it does without |

Often the answer is both: a small layer in C at the bottom, the application in C++ above it. `l4-c-and-cpp-driver` lets you write the same driver in both and compare.

## Six kinds of exercises

The levels of the roadmap train this way of working in six ways. The list in each level names the kind:

| Kind | What you do | Levels |
|---|---|---|
| Bench lab | Set up the instrument, measure in lowlvl-sim, explain the number | 1, 2 |
| Breadboard build | Read a schematic, wire it in any layout, and in Levels 5 to 7 write the firmware for it | 1, 2, 5, 6, 7 |
| Blank desk | Only the requirements are given. You choose parts, pins and values | 2 to 10 |
| Fault finding | Something failed or smoked. Find the cause from the measurements | 1 to 10 |
| Thought to code | Turn a requirement into tested C or C++ | 3 to 10 |
| Mini-capstone | The last exercise of a level uses everything in it | 1 to 10 |

Exercises without a kind practice a single idea.

## A page to copy

Before the first wire of your next project, answer these on one sheet:

1. What does it do, in numbers? What must never happen?
2. How much current does each rail need, at the peak, plus 50 %?
3. Which pin has which signal, and what does it do during reset?
4. What stands between each pin and its load?
5. What happens if a wire breaks, a sensor is silent or the power fails?
6. In which order do I switch it on, and what do I expect to measure each time?
7. Which part of the firmware can I test today, without hardware?

## Book References

- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §2.10 Grounds, from p. 40. §12.5.1 Power Supply Decoupling, from p. 756. §12.6.9 Pullup and Pulldown Resistors, from p. 779. §13.5.1 Switches and debouncing, pp. 874-878. §13.5.3 High-Power Digital Outputs, pp. 879-883. §13.5.5 Serial Interfaces, pp. 884-892
- *Electronic Devices*, Conventional Current Version (Floyd): §9-6 MOSFET Digital Switching, from p. 465
- *Encyclopedia of Electronic Components*, Volume 1 (Platt): Chapter 9 relay, p. 65. Chapter 12 bypass capacitor, p. 107. Chapter 22 DC motor, p. 179. MOSFETs, p. 256
- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §3.4 Finite State Machines, pp. 121-137. §9.3 Embedded I/O Systems, from p. 542.e3 (online chapter)
- *Como Programar em C* (Deitel, Deitel; Portuguese edition): §7.11 pointers to functions, PDF from p. 338
- Datasheets and hardware design guidelines: ATmega328P (Microchip), ESP32, ESP32-S3 and ESP32-C6 (Espressif), STM32F411 (STMicroelectronics)

The books do not cover strapping pins, bring-up lists or C++ without exceptions. Those parts were written for this roadmap.
