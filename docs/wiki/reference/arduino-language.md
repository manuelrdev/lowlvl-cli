---
title: Arduino & Embedded C/C++ Essential Functions Reference
description: Syntax, inputs, return values and practical examples for control flow, data, pins, timing, interrupts and buses.
---
> [!TIP] Looking for every function?
> The [Arduino & C/C++ Language Reference](wiki:reference/language-reference) is the complete list. This page stays as a short overview.

Start with [six projects](wiki:guides/programming-start). Try one expression at a time inside a copy of BareMinimum. Use [[Ctrl+R]] to compile before connecting hardware. Functions marked `void` have no return value. Declarations and control statements describe program structure.

## Structure

| Syntax | Inputs and behavior | Example |
|---|---|---|
| `void setup()` | No parameters. Runs once after reset. | `void setup(){ Serial.begin(115200); }` |
| `void loop()` | No parameters. Repeats after setup returns. | `void loop(){ pollButton(); }` |
| `if (test) … else …` | Boolean condition chooses one branch. | `if (v > 10) stop(); else run();` |
| `for (init; test; step)` | Initialize once, test before each pass and step afterward. | `for(int i=0;i<4;i++) Serial.println(i);` |
| `while (test)` | Repeats while true. Add a timeout for devices. | `while (Serial.available()) Serial.read();` |
| `switch (value)` | Integral selector. Break stops fall-through. | `switch(k){ case 1: start(); break; default: stop(); }` |
| `#include` | Header name, processed before compilation. | `#include <Wire.h>` |
| `#define` | Text substitution. Parenthesize expression macros. | `#define TRACE 1` |
| `const type name = value` | Typed read-only object. | `const int pin = LED_BUILTIN;` |

Comparisons `==`, `!=`, `<`, `<=`, `>` and `>=` return a Boolean. Assignment `=` changes the object. Logical operators combine conditions. `&&` and `||` skip evaluation of the right operand when the left already decides the result. `!` reverses truth.

```cpp
bool ready = enabled && !busy;
bool alarm = (temp > 80) || (volts < 3.0);
uint8_t flags = 0;
flags |= 1u << 2;          // set bit 2
bool set = (flags & 4u) != 0;
flags ^= 4u;               // toggle
flags &= ~4u;              // clear
uint8_t field = (flags >> 3) & 3u;
```

Bitwise AND, OR, XOR and complement return integer bit patterns. The shift count must be smaller than the promoted operand width. Prefer unsigned values for bit operations.

## Variables and constants

| Declaration or value | Meaning | Example |
|---|---|---|
| `bool` | true or false | `bool armed = false;` |
| `uint8_t` or `byte` | 0 to 255 | `byte duty = 127;` |
| `int` | Signed, usually 16 bits on AVR and 32 on ESP32 | `int raw = analogRead(A0);` |
| `uint16_t` | 0 to 65535 | `uint16_t adc = 4095;` |
| `uint32_t` | Exactly 32 unsigned bits | `uint32_t frames = 0;` |
| `unsigned long` | Type returned by millis on Arduino | `unsigned long last = millis();` |
| `float` | Approximate fractional value | `float v = raw * 3.3f / 1023;` |
| `type name[N]` | N contiguous elements, starting at index 0 | `int samples[4] = {}; samples[3] = raw;` |
| `struct` | Named fields with different types | `struct Sample { uint32_t ms; float v; };` |
| `HIGH` and `LOW` | Digital logic states | `digitalWrite(pin, LOW);` |
| `INPUT`, `INPUT_PULLUP`, `OUTPUT` | High impedance, internal pull-up or driven output | `pinMode(pin, INPUT_PULLUP);` |
| `LED_BUILTIN` | Variant-defined LED pin when available | `pinMode(LED_BUILTIN, OUTPUT);` |

On AVR, wrap a constant message with `Serial.println(F("ready"));` to save SRAM. Read flash tables with the matching accessor. On other architectures check the core's memory model.

```cpp
#include <avr/pgmspace.h>
const uint8_t lut[] PROGMEM = {0, 32, 128, 255};
uint8_t level = pgm_read_byte(&lut[2]);
```

## Functions

### Digital and analog I/O

| Syntax | Parameters and return | Example |
|---|---|---|
| `pinMode(pin, mode)` | Digital pin, direction or pull-up. void | `pinMode(2, INPUT_PULLUP);` |
| `digitalWrite(pin, state)` | Output pin and HIGH or LOW. void | `digitalWrite(5, HIGH);` |
| `digitalRead(pin)` | Input pin. Returns HIGH or LOW | `bool down = digitalRead(2)==LOW;` |
| `analogRead(pin)` | ADC channel. Returns integer counts | `int n = analogRead(A0);` |
| `analogReadResolution(bits)` | Requested ADC width on supported cores. void | `analogReadResolution(12);` |
| `analogWrite(pin, value)` | PWM pin and duty count, often 0–255. void | `analogWrite(5, 128);` |

PWM alternates between digital levels. Half duty yields about half the average voltage for a suitable load. Verify the selected core's resolution, pin capability and timer use.

### Time and scheduling

| Syntax | Parameters and return | Example |
|---|---|---|
| `millis()` | No arguments. Unsigned long elapsed milliseconds | `unsigned long now = millis();` |
| `micros()` | No arguments. Unsigned long elapsed microseconds, resolution varies | `unsigned long t = micros();` |
| `delay(ms)` | Milliseconds to block. void | `delay(100);` |
| `delayMicroseconds(us)` | Short blocking wait in microseconds. void | `delayMicroseconds(10);` |

Use unsigned subtraction, `if (millis() - last >= 100UL)`, to handle rollover. Update `last` inside the block. Compare against the [plotter sampling budget](wiki:guides/braille-plotter).

### Math and scaling

| Syntax | Parameters and return | Example |
|---|---|---|
| `map(x,a,b,c,d)` | Convert range a…b to c…d. Returns long, truncates, permits extrapolation | `long duty=map(raw,0,1023,0,255);` |
| `constrain(x,lo,hi)` | Return x limited to inclusive bounds | `duty=constrain(duty,0L,255L);` |
| `min(a,b)` | Return the smaller operand | `int low=min(x,y);` |
| `max(a,b)` | Return the larger operand | `int high=max(x,y);` |
| `abs(x)` | Return magnitude | `int error=abs(target-raw);` |
| `pow(base,exponent)` | Return floating-point power | `float area=PI*pow(r,2);` |
| `sqrt(x)` | Return floating-point square root for x ≥ 0 | `float rms=sqrt(meanSquare);` |

Evaluate reads and increments before macro-like functions to avoid accidental repeated evaluation. Ensure the input range of map has nonzero width.

### Sound, pulses and interrupts

| Syntax | Parameters and return | Example |
|---|---|---|
| `tone(pin,hz,duration)` | Pin, frequency, optional milliseconds. void | `tone(5,440,200);` |
| `noTone(pin)` | Stop the tone. void | `noTone(5);` |
| `pulseIn(pin,state,timeout)` | State to measure and timeout in µs. Returns unsigned long pulse width or zero on timeout | `auto us=pulseIn(2,HIGH,25000UL);` |
| `digitalPinToInterrupt(pin)` | Return interrupt mapping or NOT_AN_INTERRUPT | `int irq=digitalPinToInterrupt(2);` |
| `attachInterrupt(irq,handler,mode)` | Interrupt, no-argument callback and trigger. void | `attachInterrupt(irq,onEdge,RISING);` |
| `detachInterrupt(irq)` | Disable this interrupt. void | `detachInterrupt(irq);` |

Check the mapping first. A small callback such as `void onEdge(){ pending=true; }` can mark a global `volatile bool pending`. Print in loop. Volatile alone does not protect multi-byte access or count simultaneous events.

### Serial, Wire and SPI

| Syntax | Parameters and return | Example |
|---|---|---|
| `Serial.begin(baud)` | Bits per second. void on standard Arduino UART | `Serial.begin(115200);` |
| `Serial.print(value,format)` | Optional integer base or decimal places. Returns bytes written | `Serial.print(volts,2);` |
| `Serial.println(value)` | Add a line ending. Returns bytes written | `Serial.println(raw);` |
| `Serial.available()` | Return number of buffered bytes | `if(Serial.available()>0) readOne();` |
| `Serial.read()` | Return next byte as int, or −1 if empty | `int c=Serial.read();` |
| `Wire.begin()` | Initialize the default I2C controller. Return depends on core | `Wire.begin();` |
| `Wire.beginTransmission(addr)` | 7-bit address. void | `Wire.beginTransmission(0x3C);` |
| `Wire.write(data)` | Queue byte or buffer. Returns byte count | `Wire.write(0x00);` |
| `Wire.endTransmission()` | Send queued bytes. Status 0 means success | `byte err=Wire.endTransmission();` |
| `Wire.requestFrom(addr,n)` | Request n bytes. Returns received count | `Wire.requestFrom(0x48,2);` |
| `Wire.read()` | Return a buffered byte or −1 | `int b=Wire.read();` |
| `SPI.begin()` | Initialize bus. Usually void | `SPI.begin();` |
| `SPI.beginTransaction(settings)` | Clock rate, bit order and bus mode. void | `SPI.beginTransaction(SPISettings(1000000,MSBFIRST,SPI_MODE0));` |
| `SPI.transfer(byte)` | Exchange a byte and return received byte | `byte data=SPI.transfer(0);` |
| `SPI.endTransaction()` | Finish bus access. void | `SPI.endTransaction();` |

Include `<Wire.h>` or `<SPI.h>`. For SPI configure chip select as an output, pull it LOW after beginning the transaction, return it HIGH after the transfer, then end the transaction. Match clock and mode to the peripheral.

## Further reading

[Arduino Programming](https://docs.arduino.cc/programming/) covers core APIs, libraries and examples. Marcelo Rovai’s [XIAO: Big Power, Small Board](https://mjrovai.github.io/XIAO_Big_Power_Small_Board-ebook/chapter_1-1.html) introduces the XIAO through hands-on experiments. The sketches here use lowlvl-cli’s local workflow.
