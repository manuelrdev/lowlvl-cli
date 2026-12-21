---
title: Serial Monitor & Braille Plotter
nav: Serial Monitor & Plotter
description: Talk to your board, log what it says, decode ESP32 crashes, and plot live values with the Braille plotter.
---
![Filter serial messages in the monitor or plot named values as separate Braille traces.](screenshots/plotter.png)

The monitor and plotter share one serial reader. For local C/C++ programs, flush stdout after each sample. Try temp:23 or rpm=900. Ctrl+4 or Cmd+4 opens the graph. Keys 1–3 toggle traces, Space pauses and Esc returns without stopping the program.

## Serial Monitor

Open it with [[Ctrl+Shift+M]] or [[Alt+M]]. It connects to the port chosen for the current sketch (*Select Board & Port*, [[Alt+P]]) at the sketch's speed.

```output title="Serial Monitor"
╭─ 3: Serial Monitor · /dev/cu.usbmodem1101 · 115200 ──────────────────╮
│[    0.512] XIAO ESP32S3 temperature logger                           │
│[    0.633] temp:23.81,raw:23.90,limit:30.0                           │
│[    0.754] temp:23.84,raw:23.99,limit:30.0                           │
│> led on█                                              NL · 115200     │
╰──────────────────────────────────────────────────────────────────────╯
```

- Type at the bottom and press [[Enter]] to send. [[↑]] / [[↓]] bring back earlier lines.
- [[F3]] changes the **baud rate**; [[F4]] the **line ending** added to what you send (none, NL, CR, CR+NL).
- [[Ctrl+L]] clears, [[Ctrl+K]] disconnects and reconnects.
- [[PgUp]] / [[PgDn]] scroll back. The newest 2,000 lines are kept. Lines without an end break after 512 bytes.

### Baud rate: Auto or Manual

With **Baud rate match** set to **Auto** (the default), the Monitor and Plotter read `Serial.begin(…)` from your sketch and use the same speed. Commented-out calls are ignored. Without one, they use `monitor_baud` from `lowlvl.toml`, then the default in Preferences. After each upload the rate is checked again, so an ESP32 at 921600 does not stay at 921600 when you flash an UNO R4 at 115200.

If you pick another rate ([[F3]], [[Alt+B]] or **Plotter baud rate** in Preferences), **Baud rate match** switches to **Manual** and keeps that rate. Set it back to **Auto** to follow the sketch again. Each change closes the port, opens it again at the new rate and drops half-received bytes.

```toml title="config.toml"
[plotter]
baud_match = "auto"   # or "manual"
baud_rate = 115200    # used when manual
```

> [!TIP] Garbage characters?
> When more than a third of the recent data is unreadable, the Monitor and Plotter show a warning with a suggested rate. Press [[Alt+B]] (Option+B on macOS) to switch to it.

### Uploading while the monitor is open

You don't have to close anything. When you upload, lowlvl-cli releases the port, flashes the board, waits for it to come back (up to 12 seconds, even if it reappears under a new name, as native-USB boards like the ESP32-S3 and RP2040 do) and reconnects. You see the first lines your sketch prints after the reset.

### Views and logging

| Key | Toggle |
|---|---|
| [[Ctrl+E]] | **timestamps**: seconds since connecting, in front of each line |
| [[Ctrl+X]] | **hex view**: raw bytes, 16 per row, with a text column. For binary protocols |
| [[Ctrl+D]] | **log to file**: saves everything received to `.lowlvl/logs/` in the project |

Lines that look like errors or warnings (ESP-IDF's `E (…)`, `[E]`, words like `error` and `panic`) are colored. Control codes a board sends to move the cursor or change the window title are removed, so a misbehaving board can't mess up your terminal.

These are also available as `monitor_filters` in `lowlvl.toml`: `time`, `hexlify`, `colorize`, `nocontrol`, `log2file` and `esp_exception_decoder`.

## ESP32 crash backtraces

When an ESP32 crashes, it prints a "Guru Meditation Error" and a list of addresses. lowlvl-cli decodes them for you:

```output title="Serial Monitor, after a crash"
Guru Meditation Error: Core  1 panic'ed (LoadProhibited). Exception was unhandled.
…
Backtrace: 0x400d1a2c:0x3ffb1f70 0x400d1b05:0x3ffb1f90 0x400e3a1d:0x3ffb1fb0
decoding crash backtrace…
decoded backtrace:
  0x400d1a2c: readSensor() at xiao_esp32s3_temp.ino:18
  0x400d1b05: loop() at xiao_esp32s3_temp.ino:27
  0x400e3a1d: loopTask(void*) at cores/esp32/main.cpp:74
```

The top line is where it crashed: here, line 18 of the sketch, inside `readSensor()`.

- It's on automatically for ESP32 and ESP8266 boards, both the Xtensa and the RISC-V (C3, C6) chips.
- It needs the firmware from your **latest build** of the same sketch. If you changed the code since uploading, Verify and upload again, then reproduce the crash.
- You can see a demo in the [browser studio](site:#playground): open the Serial Monitor tab and press **Decode ESP32 panic**.

## Serial Plotter

Open it with [[Ctrl+Shift+L]] or [[Alt+L]]. It draws numbers your board prints as live lines, using Braille dots for a resolution of 2×4 dots per character.

```output title="Serial Plotter"
 ● temp 24.31   ● raw 24.92   ● limit 30
 31.1┤                              ⢀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀
     ┤
 23.4┤⣀⡠⠤⠒⠊⠉⠉⠑⠒⠤⢄⣀⣀⡠⠤⠒⠊⠉⠉⠑⠒⠤⢄⣀⣀⡠⠤⠒⠊⠉⠉⠑⠒⠤⢄⣀⣀⡠⠤⠒⠊⠉⠉⠑⠒⠤⢄⣀⣀⡠⠤⠒⠊⠉⠉⠑⠒
     └──────────────────────────────────────────────────────────────────
```

### What to print

One line per sample. Separate values with spaces, tabs or commas. Give each a label with `label:value` to name the lines in the legend:

```cpp title="Plot two values"
void loop() {
  Serial.print("temp:");
  Serial.print(readTemp(), 2);
  Serial.print(",humidity:");
  Serial.println(readHumidity(), 1);
  delay(100);
}
```

This is the same format as the Arduino IDE's plotter, so existing sketches work unchanged: `sin:0.48 cos:0.87`, `temp:21.5,hum:40.2`, `V_bus=3.28 I_load=142`, `0.48, 0.87`, `1 2 3` or a single number. The labels name the traces. Values without labels are matched by position. Lines without any number (start-up messages) are ignored.

The header shows the port, the baud rate and whether it is **Auto** or **Manual**. Click **Baud** or **Mode** there, or use the keys below.

| Key | Does |
|---|---|
| [[Space]] | pause / resume |
| [[+]] / [[-]] | show a shorter / longer stretch of time |
| [[F3]] | baud rate |
| [[Alt+B]] | cursor B in Advanced mode, baud rate in Minimal mode |
| [[Alt+M]] | Minimal / Advanced mode |
| [[Ctrl+L]] | clear |

The scale adjusts itself to the values on screen. Line colors come from the theme.

> [!NOTE]
> The Monitor and Plotter can be open for the same port at the same time: one connection feeds both.

> [!WARNING] Braille shows as boxes or question marks
> Your terminal font has no Braille characters. Use a font that does, such as Cascadia Mono, JetBrains Mono, Iosevka, DejaVu Sans Mono or any Nerd Font. The Linux text console (without a desktop) can't show them at all.

## When nothing shows up

- **No port in the list:** try another USB cable (many only charge) and a port without a hub. See [Supported Boards & USB Drivers](wiki:hardware/boards-drivers).
- **"Permission denied" on Linux:** you're not in the serial-port group yet. Log out and back in after installing.
- **"Port is busy":** another program (Arduino IDE, a 3D-printer slicer, another terminal) has it open. Close it.
- **"N bytes dropped" in the header:** the board sends faster than the terminal can draw. Print less often or lower the baud rate.

## Oscilloscope controls

![Minimal plotter](screenshots/minimal.png)

Place cyan A and amber B on matching edges. The shaded span shows one period. Timing uses sample arrival times, which can include USB delays.

```text
p → Braille Plotter → Advanced
Space → pause   + / - / wheel → zoom   X → ←/→ pan   R → reset
A / B → ←/→     Δt, 1/Δt, ΔY
Y → lock Y   F → FFT   M → peak hold   E → export CSV
G → grid   D → logic   T → Auto / Rising / Falling / Single   [ ] → level
1..4 → traces   CH1 → V   CH2 → mA
```

![Advanced plotter with two traces](screenshots/plotter.png)

## Multi-Monitor & Split Braille Plotter

In Code Studio, press Opt+P or Alt+P. Choose 1 for a live plot on the right. Press Opt+S or Alt+S to close it.

![Code Studio with live plotter](screenshots/split-plotter.png)

Choose 2 to open a connected plotter on another display. The IDE manages the serial port during uploads. Choose 1 over SSH.

```sh
lowlvl-cli --companion-plotter "$LOWLVL_HOME/cache/companion-session.json"

# Independent reader for a free serial port
lowlvl-cli --standalone-plotter --port /dev/ttyACM0 --baud 115200
```
