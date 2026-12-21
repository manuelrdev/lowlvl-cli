---
title: Braille Plotter step by step
nav: Braille Plotter lab
description: Send clean samples to the terminal, inspect channels and measure timing, dips and noise.
---
## First trace without wiring

Open Examples with [[Opt+E]] on macOS or [[Alt+E]] on Windows and Linux. Search for `SineAndCosinePlot`, press Enter and save a copy with [[Ctrl+S]]. Choose the board and port, upload with [[Ctrl+U]] and open [[Ctrl+4]]. A sine wave should reach a peak as the cosine trace crosses zero. If the graph is empty, look at the raw lines in [[Ctrl+3]] first.

![Advanced plotter with two traces](screenshots/plotter.png)

Each Unicode Braille cell (U+2800 through U+28FF) holds two columns and four rows of dots. An 80 by 20 cell drawing area gives 160 by 80 possible dot positions. A fixed history keeps memory bounded. A terminal with a suitable font can display the same text over SSH. More dots improve drawing resolution without increasing the sample rate.

Open **Preferences → Braille Plotter** or press [[P]] on the graph. Choose **Minimal** for live trends and **Advanced** for axes, a graticule and cursors. Choose channel units and scales that match the values you send.

## What baud rate means

Baud rate is how many signal changes per second the board and the computer agree to use on the serial line. At 115200 baud, one character takes about 87 microseconds. Both sides must use the same number. If they do not, the bytes are cut in the wrong places and the monitor shows `�` replacement characters instead of text.

With **Preferences → Braille Plotter → Baud rate match** set to **Auto**, lowlvl-cli reads the `Serial.begin(...)` call in your sketch and opens the port at that rate, so the two always match. Choose **Manual** to use **Plotter baud rate** instead, for example when the sketch is not open. When garbled data arrives, a warning banner suggests the likely rate; press [[F3]] to pick another rate.

## Mouse and keyboard controls

| Action | Mouse | Key |
|---|---|---|
| Zoom time around the pointer | Wheel | [[+]] / [[-]] |
| Change vertical gain | [[Shift]] + wheel | [[↑]] / [[↓]] |
| Pause or resume | Middle click | [[Space]] |
| Move cursor A or B | Drag its colored handle | [[A]] or [[B]], then [[←]] / [[→]] |
| Pan through history | Drag the canvas | [[X]], then [[←]] / [[→]] |
| Trigger: Auto (free-run), Rising, Falling, Single-shot | | [[T]], level with `[` / `]` |
| Lock the Y scale | | [[Y]] |
| FFT strip | | [[F]] |
| Export the visible samples as CSV | | [[E]] |
| Reset the view | | [[R]] |

The cyan A and amber B cursors carry small handles in the same color. Crosses mark where each cursor meets a trace, the axis shows Y ticks, and the shaded span between them reports Δt, 1/Δt and ΔY. Auto-Y follows the data with damping so the scale does not jump; [[Y]] freezes it.

In Code Studio, [[Opt+P]] or [[Alt+P]] offers **1** to split the plot next to your code, or **2** to open a connected **companion plotter** in a second terminal that you can move to another monitor. The IDE keeps the port and streams samples to the companion, so uploads do not break it.

## 1. Start the serial connection

Call `Serial.begin(115200);` once in `setup()`. With **Baud rate match** on **Auto**, the monitor and plotter read that rate from the sketch. Close other programs using that port. Open the plotter after upload and check that the board resumed sending data.

## 2. Send a complete sample on every line

Use one of these patterns inside `loop()`. Keep the number, order and spelling of channels stable. Finish each record with a newline. For a standalone Arduino C++ source file, include `<Arduino.h>`.

```cpp title="Single channel"
int val = analogRead(A0);
Serial.println(val);
```

```cpp title="Named channels from measured values"
float voltage = analogRead(A0) * 3.3f / 1023;
float current_ma = analogRead(A1) * 3300.0f / 1023;
Serial.print("V_bus:"); Serial.print(voltage, 2);
Serial.print(" I_load:"); Serial.println(current_ma, 1);
```

```cpp title="CSV on boards with Serial.printf"
float v = 3.28f, i = 42.0f;
int pwm = 128;
Serial.printf("%.2f,%.1f,%d\n", v, i, pwm);
```

On cores without `printf`, use `Serial.print(v, 2); Serial.print(','); Serial.print(i, 1); Serial.print(','); Serial.println(pwm);`. Unnamed values are assigned by position. Keep debug messages off this stream, especially messages containing numbers.

## 3. Set a sample budget

At 115200 baud with 8N1 framing, ten bits carry one byte. Budget about 11,520 bytes per second before overhead. A 32-byte line at 100 Hz needs 3,200 bytes per second. At 500 Hz it needs 16,000 and output may block. Shorten records or reduce the rate. Measure actual intervals on the board when precision matters.

```cpp title="A 10 ms scheduler that tolerates counter wrap"
static unsigned long last;
unsigned long now = micros();
if (now - last >= 10000UL) {
  last = now;
  Serial.println(analogRead(A0));
}
// Service other tasks here on every pass.
```

## 4. Try three complete experiments

These examples assume 10-bit counts from 0 to 1023 and a calibrated 3.3 V full scale. For a 12-bit ADC use 4095. Check whether your core supports `analogReadResolution(10)`. A real ESP32 conversion can require calibration and attenuation settings. Use the pin map for the exact variant.

### Potentiometer voltage and angle

Connect the ends to the board's analog reference supply and ground and the wiper to A0. Check the midpoint for approximately 1.65 V and 150 degrees on a linear 300-degree pot. Swap the outside leads if rotation is reversed.

```cpp title="PotentiometerLiveGraph.ino"
void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  float v = analogRead(A0) * 3.3f / 1023;
  Serial.print("V:"); Serial.print(v,3);
  Serial.print(" deg:"); Serial.println(v*300/3.3);
}
```

### Voltage and current

Feed A0 a scaled voltage signal. A1 expects a current sensor output of 1 V per ampere with zero offset. Adjust the gain and subtract the measured zero offset for your sensor. For example, 0.25 V above zero corresponds to 250 mA at this gain. Never connect a load current directly to an ADC pin.

```cpp title="VoltageAndCurrentTelemetry.ino"
void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  float v = analogRead(A0) * 3.3f / 1023;
  float ma=analogRead(A1)*3300.0/1023;
  Serial.print("V_bus:"); Serial.print(v,2);
  Serial.print(" I_load:"); Serial.println(ma,1);
}
```

### PWM and noisy ADC

Choose a PWM-capable output in place of pin 5. Observe a compatible filtered PWM signal on A0. The smoothed trace should lag steps and suppress short spikes. The first channel is the duty command. Use a timer capture or oscilloscope to inspect individual switching edges.

```cpp title="PWMAndGlitchCapture.ino"
void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  int pwm=(millis()/25)%256; analogWrite(5,pwm);
  float raw=analogRead(A0)*255.0/1023; static float avg;
  avg+=(raw-avg)*0.15;
  Serial.print(pwm); Serial.print(',');
  Serial.print(raw); Serial.print(','); Serial.println(avg);
}
```

## 5. Measure what changed

1. Press Space to pause. Toggle individual traces with the number keys. Confirm the sample interval and units.
2. Read the **1 Square** legend. At 20 ms per division a feature spanning three divisions lasts 60 ms. At 0.2 V per division a two-square dip is 0.4 V. Use the configured current scale for mA.
3. Aim the mouse at the feature and turn the wheel to keep that sample under the pointer, or use [[+]] and [[-]]. Drag the background to pan. Use [[X]] and the horizontal arrows for keyboard panning. Reset with [[R]].
4. Select [[A]] or [[B]] and move with the arrows, or drag the cursor. Put A on a rising edge and B on the next rising edge. If Δt is 20 ms, the frequency is 1 / 0.020 = 50 Hz. Move B to the falling edge for pulse width. A 5 ms pulse within 20 ms gives 25% duty.
5. Compare the readings before and during a load event. A change from 3.30 to 3.05 V gives ΔV = −0.25 V. From 20 to 170 mA gives ΔI = +150 mA. Repeat before attributing the sag to the load.

At 100 Hz, samples are 10 ms apart. A microsecond glitch can fall entirely between samples. Zoom cannot recover it. Capture timestamps, min/max values or pulse widths on the MCU and stream summaries. Check for aliasing by changing the sample rate.

Drag cyan A and amber B to measure the shaded interval. Right-click or Shift-click to snap. The crosses show interpolated values. The scale ticks follow the first visible channel. Timing uses sample arrivals and can include USB delays.

T cycles Rising, Falling, Single and Free-Run. Single pauses on the next rising edge. Middle-click pauses or resumes. Shift+wheel scales Y and Y locks it. F shows the FFT estimate, M holds peaks and E saves CSV in the exports folder.

Choose Detach for a second monitor. The IDE keeps the port and sends samples over a local connection. Close the companion with Esc.

## Diagnose a trace

| Observation | Next check |
|---|---|
| Flat zero or full scale | Check the selected pin, ground, ADC range, saturation and resolution. A disconnected input can also wander. |
| 50/60 Hz ripple or fuzz | Test a known stable input. Check grounding, lead length and local decoupling. |
| Dips during radio or motor activity | Compare against current demand and reset messages. Check the supply and return path. |
| Steps or a changing apparent frequency | Reduce record length, increase sampling within budget and compare with an independent timebase. |
| Several edges on one button press | Measure the bounce window, then try the Debounce example. |
| Busy port or garbage text | Close other readers and reconnect. For garbage, press [[Alt+B]] to switch to the suggested rate. |
| No trace or extra channels | Check pause and hidden traces. Replace the final print with println. Reject NaN, infinity and unrelated text before printing. |

Read [Serial Monitor and Plotter](wiki:using/serial) for logging and [the language reference](wiki:reference/arduino-language) for timing functions.
