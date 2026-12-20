---
title: Where to Start — Embedded Programming with XIAO & Arduino
nav: Start programming
description: Six hands-on projects, from a blinking LED to live plotting and an I2C display.
---
## Choose a board and open a copy

Open **Boards Manager**. Installed platforms appear first. Press [[/]] and type `XIAO` to look for more. Arduino's standard index is built in. Portable setups register the stable Seeed (SAMD21 and nRF52840 including Sense), Philhower (RP2040) and Espressif (C3, S3 and C6) indexes. **Preferences → Embedded & Probes → Additional Boards Manager URLs** lets you toggle the ESP32 development feed or add a custom HTTPS JSON index. Keep stable enabled for routine work.

Install the matching platform, plug in the board with a data cable and check the USB port. Use [[P]] to cycle ports and [[S]] to select the board in an open project. See [board identification](wiki:hardware/boards-drivers) when two variants share a USB identifier.

![Examples and source preview](screenshots/examples.png)

Press [[Opt+E]] on macOS or [[Alt+E]] on Windows and Linux. You can also use **Open Example** in the command palette. Filter with [[/]], move with the arrows, preview with Page Up and Page Down, and press Enter. Each example opens a new editable buffer. Save with [[Ctrl+S]], verify with [[Ctrl+R]], upload with [[Ctrl+U]]. The built-ins work offline once the board tools are installed.

`setup()` runs once at boot or reset. Put pin modes, serial speed and bus initialization there. `loop()` repeats as long as the sketch runs. Make each pass short if you need responsive buttons or sampling. Check the exact board pin diagram. A XIAO header marked D1 can map to a different GPIO from numeric 1. Prefer `D1`, `A0` and `LED_BUILTIN` when the variant defines them. AVR examples often use numeric digital pins. Verify SAMD and RP2040 aliases too.

## 1. Blink, then keep the processor responsive

Open **Blink**. Watch for one cycle per second. Some LEDs are active-low, and some boards use an addressable LED requiring a library. Replace the LED constant if needed.

```cpp title="Blink.ino"
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(500);
  digitalWrite(LED_BUILTIN, LOW);
  delay(500);
}
```

Try **NonBlockingMillis** next. Compare how quickly the loop can respond to a button during each half second.

```cpp title="NonBlockingMillis.ino"
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 500) return;
  last=millis();
  static bool on; on=!on; digitalWrite(LED_BUILTIN,on);
}
```

## 2. Let a button control the LED

Choose an available input in place of pin 2. Wire a momentary button from that pin to ground. The pull-up makes released HIGH and pressed LOW.

```cpp
void setup() {
  pinMode(2, INPUT_PULLUP);
  pinMode(LED_BUILTIN, OUTPUT);
}
void loop() {
  if (digitalRead(2) == LOW) digitalWrite(LED_BUILTIN, HIGH);
  else digitalWrite(LED_BUILTIN, LOW);
}
```

Open **Debounce** and watch Serial at 115200. It reports a change only after the input holds steady for 25 ms. Try a shorter interval and count duplicate transitions.

## 3. Play SOS

Use a passive piezo suitable for the output. An active buzzer has its own oscillator and typically needs only on/off control through an appropriate driver. A dot lasts one unit and a dash lasts three.

```cpp title="MorseSOS.ino"
void setup() {

}

void loop() {
  for(int i=0;i<9;i++){
    int ms = (i>=3 && i<6)?300:100;
    tone(5,800); delay(ms); noTone(5);
    delay(i%3==2?300:100);
  }
  delay(400);
}
```

Try `tone(5, 800, 100);` for an automatically timed dot on cores that support tone. Listen for three short, three long and three short notes.

## 4. Turn a knob into a live graph

Open **PotentiometerLiveGraph**. Read the wiring and ADC assumptions in the [Braille Plotter lab](wiki:guides/braille-plotter). At 10 bits, divide the raw count by 1023. Multiply that fraction by the reference voltage for volts or 300 for degrees. Check the endpoints in Serial, then use Plotter to look for jitter.

## 5. Change brightness and position

Try **Fade** with an LED and series resistor on a PWM-capable pin. PWM changes the fraction of time the output is high. A servo expects timed pulses. On ESP32, install **ESP32Servo** in Library Manager. Use a suitable separate servo supply with common ground. Start with the horn unloaded.

```cpp
#include <ESP32Servo.h>
Servo arm;
void setup() {
  analogReadResolution(12);
  arm.attach(D5);
}
void loop() {
  int raw = analogRead(A0);
  int angle = map(raw, 0, 4095, 20, 160);
  arm.write(constrain(angle, 20, 160));
  delay(20);
}
```

For other platforms check the Servo library and pin assignments first. Narrow the angle range if the mechanism reaches its stops.

## 6. Show live data on an I2C OLED

Connect a compatible SSD1306 128×64 display to the board's SDA, SCL, supply and ground pins. Run **I2CScanner** and check the address. Install **U8g2** in Library Manager. This page-buffer example reduces SRAM use on small boards.

```cpp
#include <U8g2lib.h>
#include <Wire.h>
U8G2_SSD1306_128X64_NONAME_1_HW_I2C oled(U8G2_R0, U8X8_PIN_NONE);
void setup() { oled.begin(); }
void loop() {
  int value = analogRead(A0);
  oled.firstPage();
  do {
    oled.setFont(u8g2_font_6x10_tf);
    oled.drawStr(0, 14, "Hello World");
    oled.setCursor(0, 34);
    oled.print("A0 = "); oled.print(value);
  } while (oled.nextPage());
  delay(100);
}
```

If the scanner sees a device but the panel stays blank, check its controller and address. The constructor must match the hardware. Continue with the [Arduino and embedded C++ reference](wiki:reference/arduino-language).

## Further reading

[Arduino Programming](https://docs.arduino.cc/programming/) covers core APIs, libraries and examples. Marcelo Rovai’s [XIAO: Big Power, Small Board](https://mjrovai.github.io/XIAO_Big_Power_Small_Board-ebook/chapter_1-1.html) introduces the XIAO through hands-on experiments. The sketches here use lowlvl-cli’s local workflow.
