---
title: Complete Arduino & Embedded C/C++ Language Reference
nav: Arduino & C/C++ Language Reference
description: Every Arduino function, variable type and structure keyword with short examples, plus embedded C++ tips.
---
Every part of the Arduino language in one place, grouped the way the [official Arduino language reference](https://docs.arduino.cc/language-reference/) groups it: **Functions**, **Variables** and **Structure**. Each group has a short example you can paste into Code Studio and verify with [[Ctrl+R]]. For a gentler introduction, start with [Arduino language basics](wiki:reference/arduino-language).

## Functions

### Digital I/O

| Function | What it does |
|---|---|
| `pinMode(pin, mode)` | Sets a pin to `INPUT`, `OUTPUT` or `INPUT_PULLUP`. |
| `digitalWrite(pin, value)` | Drives an output `HIGH` or `LOW`. |
| `digitalRead(pin)` | Returns `HIGH` or `LOW`. |

```cpp
pinMode(LED_BUILTIN, OUTPUT);
pinMode(2, INPUT_PULLUP);
digitalWrite(LED_BUILTIN, digitalRead(2) == LOW);
```

### Analog I/O

| Function | What it does |
|---|---|
| `analogRead(pin)` | Reads a voltage as a number (0–1023 at 10 bits). |
| `analogReference(type)` | Chooses the voltage that reads as the maximum. |
| `analogWrite(pin, value)` | Outputs PWM with a duty cycle from 0 to 255. |

### Zero, Due, MKR and UNO R4 family

| Function | What it does |
|---|---|
| `analogReadResolution(bits)` | Reads with up to 12 or 14 bits on boards that support it. |
| `analogWriteResolution(bits)` | Sets the PWM or DAC resolution. |

```cpp
analogReadResolution(12);              // 0..4095
analogWriteResolution(12);
analogWrite(DAC, 2048);                // UNO R4: about half the reference voltage
```

### Advanced I/O

| Function | What it does |
|---|---|
| `tone(pin, frequency[, duration])` / `noTone(pin)` | Plays or stops a square wave. |
| `pulseIn(pin, value[, timeout])` / `pulseInLong()` | Measures how long a pulse lasts, in microseconds. |
| `shiftOut(data, clock, order, value)` / `shiftIn()` | Sends or receives a byte one bit at a time. |

```cpp
long echo = pulseIn(ECHO, HIGH, 30000);   // ultrasonic sensor
float cm = echo / 58.0;
```

### Time

| Function | What it does |
|---|---|
| `millis()` / `micros()` | Time since start-up in milliseconds or microseconds. |
| `delay(ms)` / `delayMicroseconds(us)` | Pauses the sketch. |

```cpp
unsigned long last = 0;
void loop() {
  if (millis() - last >= 1000) { last = millis(); Serial.println("tick"); }  // no delay()
}
```

### Math and trigonometry

| Function | What it does |
|---|---|
| `abs()`, `min()`, `max()`, `constrain(x, a, b)` | Absolute value, smaller, larger and clamped values. |
| `map(x, inLow, inHigh, outLow, outHigh)` | Rescales a number from one range to another (integers). |
| `pow()`, `sq()`, `sqrt()` | Powers and square roots. |
| `sin()`, `cos()`, `tan()` | Trigonometry in radians. |

### Characters

| Function | What it does |
|---|---|
| `isAlpha()`, `isAlphaNumeric()`, `isDigit()`, `isHexadecimalDigit()` | Letter and number tests. |
| `isSpace()`, `isWhitespace()`, `isPunct()`, `isControl()`, `isPrintable()`, `isGraph()` | Spacing and symbol tests. |
| `isUpperCase()`, `isLowerCase()`, `isAscii()` | Case and ASCII tests. |

### Random numbers

| Function | What it does |
|---|---|
| `randomSeed(seed)` | Starts the sequence; seed it from a floating analog pin. |
| `random(max)` / `random(min, max)` | Returns a number from `min` up to, but not including, `max`. |

### Bits and bytes

| Function | What it does |
|---|---|
| `bit(n)`, `bitRead()`, `bitWrite()`, `bitSet()`, `bitClear()` | Read and change single bits. |
| `highByte()`, `lowByte()` | Split a 16-bit value into bytes. |

```cpp
uint8_t flags = 0;
bitSet(flags, 3);              // 0b00001000
if (bitRead(flags, 3)) Serial.println(highByte(0x1234), HEX);   // 12
```

### Interrupts

| Function | What it does |
|---|---|
| `attachInterrupt(digitalPinToInterrupt(pin), isr, mode)` | Runs `isr` on `RISING`, `FALLING`, `CHANGE` or `LOW`. |
| `detachInterrupt()` | Stops it. |
| `interrupts()` / `noInterrupts()` | Turn all interrupts on or off around critical code. |

Keep interrupt handlers short and mark shared variables `volatile`.

### Communication

| Object | What it does |
|---|---|
| `Serial` | UART and USB serial: `begin()`, `print()`, `println()`, `available()`, `read()`, `readStringUntil()`, `parseInt()`. |
| `Wire` | I2C: `begin()`, `beginTransmission()`, `write()`, `endTransmission()`, `requestFrom()`, `read()`. |
| `SPI` | SPI: `begin()`, `beginTransaction(SPISettings(...))`, `transfer()`, `endTransaction()`. |
| `Stream` | The shared reading functions of `Serial`, files and network clients. |
| `Keyboard` / `Mouse` | USB HID on boards with native USB (Leonardo, Micro, UNO R4). |

## Variables

### Constants

| Constant | Meaning |
|---|---|
| `HIGH` / `LOW` | Pin levels. |
| `INPUT` / `OUTPUT` / `INPUT_PULLUP` | Pin modes. |
| `LED_BUILTIN` | The board's built-in LED pin. |
| `true` / `false` | Boolean values. |
| Integer and floating-point literals | `0x1F` (hex), `0b1010` (binary), `10UL` (unsigned long), `1.5e3`. |

### Data types

| Type | Size and range |
|---|---|
| `bool` | `true` or `false`. |
| `byte`, `uint8_t` / `char`, `int8_t` | 8 bits. |
| `int` / `unsigned int` | 16 bits on AVR, 32 bits on ARM, ESP32 and RP2040. |
| `int16_t`, `int32_t`, `uint32_t` | Exact sizes on every board; prefer them in portable code. |
| `long` / `unsigned long` | 32 bits. Use `unsigned long` for `millis()`. |
| `float` / `double` | 32-bit floating point (`double` is 64 bits on 32-bit boards). |
| `String` / `char[]` | Text objects and plain character arrays. |
| `array`, `void`, `size_t` | Fixed lists, "no value" and object sizes. |

### Conversion

| Function | What it does |
|---|---|
| `(int)x`, `int()`, `float()`, `byte()`, `char()`, `long()`, `word()` | Convert a value to another type. |
| `String(value, base)` | Turns a number into text, for example `String(255, HEX)`. |

### Scope and qualifiers

| Keyword | Meaning |
|---|---|
| `const` | The value never changes; the compiler can keep it in flash. |
| `static` | Keeps a local variable's value between calls. |
| `volatile` | Always re-read the value; needed for variables shared with interrupts. |
| `PROGMEM` / `F("text")` | Keep constant data and strings in flash on AVR boards. |

### Utilities

| Function | What it does |
|---|---|
| `sizeof(x)` | Size of a variable or type in bytes. |
| `PROGMEM` with `pgm_read_byte()` | Read data stored in flash on AVR. |

```cpp
const char msg[] PROGMEM = "stored in flash";
Serial.println(F("also stored in flash"));
Serial.println(sizeof(msg));   // 16
```

## Structure

### Sketch

| Function | When it runs |
|---|---|
| `setup()` | Once, after power-on or reset. |
| `loop()` | Again and again, for as long as the board runs. |

### Control structures

| Keyword | Use |
|---|---|
| `if` / `else` | Run code only when a condition is true. |
| `switch` / `case` / `break` | Choose between many fixed values. |
| `for`, `while`, `do … while` | Repeat code. |
| `break`, `continue`, `return`, `goto` | Leave a loop, skip to the next pass, or leave a function. |

```cpp
for (int i = 0; i < 3; i++) {
  switch (i) {
    case 0: Serial.println("zero"); break;
    default: Serial.println(i);
  }
}
```

### Further syntax

| Syntax | Meaning |
|---|---|
| `;` and `{}` | End a statement and group statements. |
| `//` and `/* */` | Comments. |
| `#define NAME value` | Text replacement before compiling; prefer `const` or `constexpr`. |
| `#include <Library.h>` | Use a library or another file. |

### Operators

| Group | Operators |
|---|---|
| Arithmetic | `+`, `-`, `*`, `/`, `%`, `=` |
| Comparison | `==`, `!=`, `<`, `>`, `<=`, `>=` |
| Boolean | `&&` (and), `\|\|` (or), `!` (not) |
| Pointer access | `&` (address of), `*` (value at) |
| Bitwise | `&`, `\|`, `^`, `~`, `<<`, `>>` |
| Compound | `++`, `--`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` |

```cpp
uint8_t reg = 0b10100000;
reg |= (1 << 2);        // set bit 2
reg &= ~(1 << 7);       // clear bit 7
bool odd = reg & 1;
```

## Embedded C++ in lowlvl-cli

Plain `.cpp` and `.h` files in Code Studio are compiled as C++20. Useful patterns on microcontrollers:

```cpp
constexpr uint8_t LED = 13;              // compile-time constant, no RAM used
enum class Mode : uint8_t { Idle, Run };
template <typename T> T clamp01(T v) { return v < 0 ? 0 : v > 1 ? 1 : v; }
namespace adc { float volts(int raw) { return raw * 3.3f / 4095; } }
```

Avoid `new` and large `String` objects in long-running sketches: they fragment the small heap. Prefer fixed-size arrays and `std::array` where your core supports it.
