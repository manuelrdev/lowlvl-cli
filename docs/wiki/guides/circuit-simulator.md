---
title: Circuit Simulator (lowlvl-sim)
nav: Circuit Simulator
description: lowlvl-sim, the companion circuit and microcontroller simulator: breadboard, schematic, PCB and oscilloscope views, the ATmega328P core, Fritzing part import and the link to lowlvl-cli.
---
**lowlvl-sim** is a separate desktop program that ships next to lowlvl-cli. You build a circuit on a breadboard, flash it from lowlvl-cli with `Ctrl+U`, and watch LEDs, motors, displays and an oscilloscope react. Its output reaches the Serial Monitor and Plotter in lowlvl-cli as if it came from a real board. Everything runs on your computer, without a GPU or internet connection.

![lowlvl-sim running the Blink template on a breadboard](sim/breadboard.png)

## Start it

- In lowlvl-cli: Home → Tools → **Circuit Simulator**, the `[Sim]` button in the Code Studio toolbar, or the *Circuit Simulator (lowlvl-sim)* command in the `F1` palette.
- Or run `lowlvl-sim` on its own. `lowlvl-sim circuit.lsim` opens a saved circuit. Passing a `.fzpz` or `.lowlvl-part.json` file imports it as a part.

On its first start it opens the **Blink** template with demo firmware running. The **File** menu's *Template:* entries offer eight starting points:

| Template | What it shows |
|---|---|
| Blink: UNO R3, LED, 220 Ω and two scope probes | GPIO, a current-limiting resistor, PWM on D9 in the scope |
| Servo Sweep: UNO R3 and an SG90 on D9 | Servo pulses from the Servo library |
| Button Toggle: Arduino Nano, button and LED | Inputs with pull-ups, debouncing |
| Divider Probe: 9 V supply, 10k / 4.7k and CH1 | DC solving; probe CH1 reads 2.88 V |
| Motor H-Bridge: UNO R3, L298N and a DC motor | Direction and PWM speed through a driver |
| I2C OLED + BME280: UNO R4 WiFi | I2C devices on the virtual bus |
| Stepper + ULN2003: UNO R3 | Stepper sequencing through a driver |
| Potentiometer → Servo: Seeed XIAO ESP32-C6 | ADC readings driving a servo (virtual HAL) |

## The window

The menus are **File, Edit, Part, View, Simulation, Tools, Window** and **Help**. Below the tabs, a control bar holds **Run**, **Pause** and **Reset**, the **Zoom** and **Grid** (0.1", 0.05" or free) lists, the **Probe** tool and the link to lowlvl-cli. There are five tabs, which keys `1` to `5` also select:

1. **Breadboard**: drag parts from the palette, click a pin to start a wire and click another pin to finish it. Wires route themselves at right angles; click empty space while wiring to add a corner, or click a selected wire to add a bend and drag it. Pointing at a wire highlights its whole net with its voltage and current.
2. **Schematic**: the same circuit drawn as symbols, with named nets.
3. **PCB Layout**: footprints and a ratsnest (minimum spanning tree) of unrouted connections.
4. **Code / lowlvl-cli Bridge**: link status, the board's serial console, and the firmware last flashed.
5. **Logic Analyzer**: up to four probe channels with a rising-edge trigger and readouts of frequency, duty cycle, Vmin, Vmax and Vavg.

On the Breadboard, a small oscilloscope sits in the bottom-right corner of the canvas. Drag it by its title, resize it from its corner or fold it away. Turn on **Probe** (`P`) and click a pin or wire to attach the next free channel. Notes are yellow; double-click one to edit it.

The parts are drawn from detailed SVG artwork. The palette on the right has a search field (`/`), brand filters (Arduino, Seeed Studio, Adafruit, SparkFun, Generic, Imported) and 33 built-in parts. Select a part to edit its properties in the **inspector**: resistance with its IEC 60062 color bands, LED color, button state, potentiometer position and more.

An LED's forward voltage follows its color until you set one. Servos turn over 544–2400 µs pulses, as in the Arduino Servo library. Closing the window or opening another circuit with unsaved changes asks whether to save them first.

| Action | Keys |
|---|---|
| Run / pause · single step | `F5` or `Ctrl+R` · `F6` |
| Rotate / flip the selection | `R` / `F` |
| Duplicate · delete | `Ctrl+D` · `Del` or `Backspace` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Shift+Z` |
| Pan · zoom · zoom to fit | middle-drag or `Space`+drag · wheel or pinch · `Ctrl+0` |
| Probe tool · note · grid | `P` · `N` · `G` |
| Themes · legacy mode · shortcuts | `T` · `L` · `F1` |

On macOS the shortcuts use `Cmd` in place of `Ctrl`, and the menus and the Help screen show them that way.

## How it simulates

- **Circuit solver**: Modified Nodal Analysis with resistors, sources, piecewise-linear diodes and LEDs, and capacitors, re-solved whenever a pin changes. It flags faults in red:
  - short circuits;
  - a pin carrying more than 40 mA;
  - a resistor dissipating more than its rated power;
  - an LED burned out by too much current, which stays dark until you press Reset.
- **ATmega328P core** (UNO R3, Nano, RedBoard): a pure-Rust 16 MHz AVR that runs the real compiled firmware. It has GPIO, Timers 0/1/2 with PWM, USART, the 10-bit ADC (fed by the circuit's voltages), external and pin-change interrupts, I2C, SPI and EEPROM.
- **Virtual HAL** (ESP32-C6/S3, RP2040, nRF52840, UNO R4, Mega): there is no instruction-level core for these boards. The sketch is instead compiled with your computer's C++ compiler against a small Arduino-compatible HAL, and runs as a child process. It needs `clang++` or `g++`, which `lowlvl-cli setup-cpp` installs. Timing is approximate.
- If Espressif's QEMU (`qemu-system-xtensa`, `qemu-system-riscv32`) is installed, the Code / lowlvl-cli Bridge tab reports it.

![Logic Analyzer tab showing the PWM on D9 and the LED pin D13](sim/scope.png)

## Linking with lowlvl-cli

While both programs run, lowlvl-sim publishes a session file in lowlvl-cli's cache folder, `sim-session.json`, readable only by your user. It holds a random token and a loopback port on `127.0.0.1`. lowlvl-cli connects within a second or two and **ENVIRONMENT STATUS** on Home shows:

```text
Board  : [SIM] Arduino UNO R3
Port   : sim://127.0.0.1:54138 (Virtual USB)
Status : ● Connected to lowlvl-sim
Update : simulated board (virtual)
```

- The status bar shows `[SIM]`, and the simulated board is listed first in the port picker.
- **Ctrl+U** (Upload) compiles the sketch as usual and flashes the `.hex` into the simulator instead of a USB board. For HAL boards it sends the sketch folder, and the simulator compiles it.
- The board's serial output appears in the **Serial Monitor**, and what you type is sent back to it. Oscilloscope probe readings stream into the **Braille Plotter** as `CH1:2.880` lines.
- Themes stay in step (**Tools → Sync theme with lowlvl-cli**): picking a theme in either program applies it to the other, including themes downloaded in lowlvl-cli. Fritzing Classic Light exists only in lowlvl-sim.
- Close the simulator, or choose **Tools → Disconnect lowlvl-cli**, and lowlvl-cli returns to your USB boards. **Tools → Load Firmware** also takes a `.hex`, `.elf` or sketch folder directly.

The link never leaves your computer: it listens on loopback only, rejects any client without the token, and lowlvl-sim sends no telemetry.

## Importing parts

**Part → Import Part** (or `Ctrl+I`, the **+ Import** button, or dropping a file on the window) accepts:

- **Fritzing `.fzpz`** packages: the breadboard SVG, the connector positions and the title are read from the `.fzp`. The import ignores scripts and external links in the SVG and does not read other files.
- **`.lowlvl-part.json`**: lowlvl-sim's own format, which **Part → Export Selected Part** writes.

Imported parts are listed under *Imported* and saved in `sim-parts` in your lowlvl-cli config folder. A circuit file (`.lsim`) embeds the parts it uses, so it opens on another computer too.

## Performance

lowlvl-sim draws everything on the CPU, with no GPU API. The workbench is drawn once into a cached layer, and each frame only adds wires, LEDs and probes on top of it.

- **High quality**: full Retina/HiDPI resolution, antialiasing and glow, up to 60 FPS.
- **Legacy** (`L` or `--legacy`, for older or low-power machines): draws at 1× and scales up, without shadows, at up to 30 FPS.

When nothing is running, it draws only when something changes.

Measured on an Apple Silicon Mac with a 1360×827 window on a Retina display (2720×1654 pixels), running Blink:

| Mode | Frame rate | Memory (footprint) |
|---|---|---|
| High quality | about 52 FPS | 145 MB |
| Legacy | about 29 FPS | 116 MB |

`lowlvl-sim --stats` prints the frame rate on your own machine. The status bar shows it too, or *Idle (0% CPU)* when nothing is moving.
