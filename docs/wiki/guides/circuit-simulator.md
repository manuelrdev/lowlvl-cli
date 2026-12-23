---
title: Circuit Simulator
description: lowlvl-sim, the companion circuit and microcontroller simulator: breadboard, schematic, PCB and oscilloscope views, the ATmega328P core, Fritzing part import and the link to lowlvl-cli.
---
**lowlvl-sim** is a separate desktop program that ships next to lowlvl-cli. You build a circuit on a breadboard, flash it from lowlvl-cli with `Ctrl+U`, and watch LEDs, motors, displays and an oscilloscope react. Its output reaches the Serial Monitor and Plotter in lowlvl-cli as if it came from a real board. Everything runs on your computer, without a GPU or internet connection.

![lowlvl-sim running the Blink example on a breadboard](sim/breadboard.png)

## Start it

- In lowlvl-cli: Home → Tools → **Circuit Simulator**, the `[Sim]` button in the Code Studio toolbar, or the *Circuit Simulator (lowlvl-sim)* command in the `F1` palette.
- Or run `lowlvl-sim` on its own. `lowlvl-sim circuit.lsim` opens a saved circuit. Passing a `.fzpz` or `.lowlvl-part.json` file imports it as a part.

It starts with an empty, paused circuit. A card in the middle offers a blank canvas, an example or a saved circuit, and goes away when you place the first part. **File → Open Last Circuit** brings back what you worked on before.

The **Examples** menu and button list ready-made circuits. An example opens paused: press **Run** (`F5`). The first six bring their own firmware; the others are wiring only, for your own sketch.

| Example | What it shows |
|---|---|
| Blink: UNO R3, LED, 220 Ω and two scope probes | GPIO, a current-limiting resistor, PWM on D9 in the scope |
| Servo Sweep + Potentiometer: XIAO ESP32-C6 | The knob sets the speed of the sweep |
| Pushbutton Pull-Up LED Toggle: UNO R3 | Inputs with pull-ups, debouncing |
| DC Motor + L298N H-Bridge: UNO R3 | Direction and PWM speed through a driver |
| Voltage Divider + Dual-Channel Scope: UNO R4 WiFi | A square wave and half of it, on CH1 and CH2 |
| I2C OLED 128×64: XIAO ESP32-S3 | An SSD1306 display on the virtual bus |

## The window

The menus are **File, Edit, Part, View, Simulation, Examples, Tools, Window** and **Help**. Below the tabs, a control bar holds **Run**, **Pause** and **Reset**, the **Zoom** and **Grid** (0.1", 0.05" or free) lists, the **Probe** tool and the link to lowlvl-cli. There are five tabs, which keys `1` to `5` also select:

1. **Breadboard**: drag parts from the palette, click a pin to start a wire and click another pin to finish it. Wires route themselves at right angles; click empty space while wiring to add a corner, or click a selected wire to add a bend and drag it. Pointing at a wire highlights its whole net with its voltage and current. Moving a breadboard takes its parts, probes and wires along; hold `Shift` to move the board alone.
2. **Schematic**: the same circuit with standard symbols, supply and ground flags, and right-angled wires labeled with their net and voltage. Drag a symbol and its wires follow; **Auto-Layout Schematic** arranges everything again.
3. **PCB Layout**: a two-layer board with through-hole footprints and copper traces routed for you. Drag footprints, turn them with `R`, and switch the ratsnest, the traces and each layer on or off. It is a preview: there is no Gerber export.
4. **Code / lowlvl-cli Bridge**: link status, the board's serial console, and the firmware last flashed.
5. **Logic Analyzer**: up to four probe channels with readouts of frequency, duty cycle, Vmin, Vmax and Vavg.

![The DC Motor example as a schematic](sim/schematic.png)

![The DC Motor example as a routed two-layer board](sim/pcb.png)

On the Breadboard, a small oscilloscope sits in the bottom-right corner of the canvas. Drag it by its title, resize it from its corner or fold it away. Turn on **Probe** (`P`) and click a pin or wire to attach the next free channel. Notes are yellow; double-click one to edit it.

Pointing at a wire in the schematic shows its net, `HIGH` or `LOW`, and the voltage. In the oscilloscope and the Logic Analyzer, each trace has its channel number (`CH1` to `CH4`) at its left edge, so you never have to tell signals apart by color alone.

For more room, hide the right dock with `Ctrl+B` or the arrow on its edge. **View → Focus Canvas** leaves only the canvas and the control bar; `Esc` brings the rest back.

The oscilloscope and the Logic Analyzer share their controls: time per division (or auto-fit), trigger, **Single**, **Hold**, **Clear** and simulation speed from 0.05× to 1×. The trigger starts on the rising edge of CH1 at half the signal's height, so a PWM signal stands still. Its list has the other channels, the falling edge, single-shot, free-run and fixed levels.

## Measure in the simulator

The simulator has no multimeter part. These steps give you the same results. [Level 1](wiki:roadmap/level-1) and [Level 2](wiki:roadmap/level-2) of the Learning Roadmap show the same measurements on a real board, side by side.

| You want | Do this |
|---|---|
| Voltage | Press **Run** and point at a wire. The value is measured against ground |
| Current, quick look | Point at a wire and read the value in mA |
| Current, as on a real board | Break the branch and put a 1 Ω resistor in series, as described below |
| Resistance | Connect the part alone to 5 V, read its current in the inspector and calculate `R = V / I` |
| Frequency and duty cycle | Attach a probe (`P`), then press `5` for the Logic Analyzer |
| Capacitance | Measure the time constant on the oscilloscope and calculate `C = τ / R` |

### Measure a branch current

1. Press **Pause**. On a real board you would switch the power off here.
2. Click a wire of the branch and press `Del`. The branch is open now.
3. Drag a resistor into the gap and set it to 1 Ω in the inspector. It is your ammeter.
4. Connect it to both loose ends, so that the whole current flows through it.
5. Press **Run**, click the 1 Ω resistor and read **Current** in the inspector.
6. Press **Pause**, delete the resistor and put the wire back.

![Two ammeters in lowlvl-sim: a 1 Ω resistor in the main line and one in the branch of R2](sim/ammeter.png)

### Measure a time constant

1. Put a probe on the point between the resistor and the capacitor.
2. Choose a time per division close to `R × C`, then press **Single**.
3. Press **Reset**, then **Run**. The oscilloscope keeps the one charging curve.
4. Find 63.2 % of the final voltage. The time from the start to this point is `τ = R × C`.

![The charging curve of 2.2 kΩ and 10 µF on the scope of lowlvl-sim](sim/time-constant.png)

## Size and look of the parts

To resize a part, select it and drag a corner, press `+` or `-`, or type a **Size %** in the inspector. A part plugged into a breadboard keeps its leads in their holes, so the circuit stays the same. Breadboards cannot be resized.

The parts are drawn from detailed SVG artwork. The palette on the right has a search field (`/`), brand filters (Arduino, Seeed Studio, Adafruit, SparkFun, Generic, Imported) and 33 built-in parts. Select a part to edit its properties in the **inspector**: resistance with its IEC 60062 color bands, LED color, button state, potentiometer position and more.

An LED's forward voltage follows its color until you set one. Servos turn over 544–2400 µs pulses, as in the Arduino Servo library. Closing the window or opening another circuit with unsaved changes asks whether to save them first.

| Action | Keys |
|---|---|
| Run / pause · single step | `F5` or `Ctrl+R` · `F6` |
| Rotate / flip the selection | `R` / `F` |
| Larger / smaller part · examples | `+` / `-` · `E` |
| Duplicate · delete | `Ctrl+D` · `Del` or `Backspace` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Shift+Z` |
| Pan · zoom · zoom to fit | middle-drag or `Space`+drag · wheel or pinch · `Ctrl+0` |
| Probe tool · note · grid | `P` · `N` · `G` |
| Right dock · Focus Canvas | `Ctrl+B` · `F11` or `Ctrl+Shift+B` |
| Themes · legacy mode · shortcuts | `T` · `L` · `F1` |

On macOS the shortcuts use `Cmd` in place of `Ctrl`, and the menus and the Help screen show them that way.

## How it simulates

- **Circuit solver**: Modified Nodal Analysis with resistors, sources, piecewise-linear diodes and LEDs, and capacitors, re-solved whenever a pin changes. A banner names each fault and how to fix it:
  - short circuits;
  - a pin carrying more than 40 mA;
  - a resistor dissipating more than its rated power;
  - an LED burned out by too much current, which stays dark until you press Reset;
  - a button on an input that nothing pulls high or low, so it reads noise.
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
- The link button at the right of the control bar says **Link IDE**, **Waiting for IDE…**, **Linked** with the chip's name, or **Flashing…**. Click it to open the Bridge tab.
- Themes stay in step (**Tools → Sync theme with lowlvl-cli**): picking a theme in either program applies it to the other, including themes downloaded in lowlvl-cli. Fritzing Classic Light exists only in lowlvl-sim. The theme list (`T`) marks community themes you have not downloaded yet as *not installed*.
- Close the simulator, or choose **Tools → Disconnect lowlvl-cli**, and lowlvl-cli returns to your USB boards. **Tools → Load Firmware** also takes a `.hex`, `.elf` or sketch folder directly.

The link never leaves your computer: it listens on loopback only, rejects any client without the token, and lowlvl-sim sends no telemetry.

## Importing parts

**Part → Import Part** (or `Ctrl+I`, the **+ Import** button, or dropping a file on the window) accepts:

- **Fritzing `.fzpz`** packages: the breadboard SVG, the connector positions and the title are read from the `.fzp`. The import ignores scripts and external links in the SVG and does not read other files.
- **`.lowlvl-part.json`**: lowlvl-sim's own format, which **Part → Export Selected Part** writes.

Imported parts are listed under *Imported* and saved in `sim-parts` in your lowlvl-cli config folder. A circuit file (`.lsim`) embeds the parts it uses, so it opens on another computer too.

## Performance

lowlvl-sim draws everything on the CPU, with no GPU API. The workbench is drawn once into a cached layer, and each frame only adds wires, LEDs and probes on top of it.

- **High quality**: full Retina/HiDPI resolution, antialiasing and glow, up to 30 FPS.
- **Legacy** (`L` or `--legacy`, for older or low-power machines): draws at 1× and scales up, without shadows, at up to 30 FPS.

It draws only when something on screen changes, and voltages and traces are refreshed 18 times a second. Paused, it draws nothing and uses no CPU.

Measured on an Apple Silicon Mac with a 1360×827 window on a Retina display (2720×1654 pixels):

| Mode | CPU paused | CPU running Blink | Memory (footprint) |
|---|---|---|---|
| High quality | 0% | 63% of one core | 72 MB |
| Legacy | 0% | 54% of one core | 64 MB |

Running, much of the CPU time goes into emulating the UNO's processor at its real 16 MHz. The window itself takes 35 MB at this size, in either mode.

`lowlvl-sim --stats` prints the frame rate on your own machine. The status bar shows it too, or *Paused (0% sim CPU)*.
