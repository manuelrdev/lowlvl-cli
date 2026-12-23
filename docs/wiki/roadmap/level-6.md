---
title: "Level 6: Bare-Metal Microcontrollers"
description: "Registers, timers, interrupts and a ring buffer, without the Arduino core."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 5](wiki:roadmap/level-5).

You need `avr-gcc`, which came with the board package of Level 5. Keep the [ATmega328P datasheet](https://www.microchip.com/en-us/product/atmega328p) open: from now on it is your most important book.

## Core Concept

### Registers instead of functions

Everything a library does ends as a write to a register. `#include <avr/io.h>` gives each register its name from the datasheet:

| Arduino | Register |
|---|---|
| `pinMode(13, OUTPUT)` | `DDRB \|= _BV(PB5);` |
| `digitalWrite(13, HIGH)` | `PORTB \|= _BV(PB5);` |
| `pinMode(2, INPUT_PULLUP)` | `DDRD &= ~_BV(PD2); PORTD \|= _BV(PD2);` |
| `digitalRead(2)` | `(PIND & _BV(PD2)) != 0` |

`_BV(n)` is `1 << n`. A bare-metal program has a `main()` that sets everything up and then loops forever.

### Timers

A timer counts clock ticks in hardware while your program does something else. Three settings matter:

- The **prescaler** divides the clock: 1, 8, 64, 256 or 1024. Timer 2 also offers 32 and 128.
- The **mode** decides where the counter turns around. **Normal** counts to the maximum. **CTC** goes back to 0 after the compare value. **Fast PWM** does the same and also switches a pin.
- The **compare value** (OCR) sets the period or the pulse length.

```text
ticks = time x 16 MHz / prescaler
compare value = ticks - 1
```

The -1 is there because the counter starts at 0. Timers 0 and 2 have 8 bits, Timer 1 has 16. Choose the smallest prescaler whose tick count still fits.

### Interrupts

An interrupt stops the main program, runs a short function and returns:

```c
ISR(TIMER1_COMPA_vect) {
    count++;
}
```

Three conditions have to be met: the event has set its flag, the interrupt is enabled in the peripheral's own register, and `sei()` has enabled interrupts in general. While a handler runs, other interrupts wait. So keep handlers short: store the data, set a flag, leave.

### Sharing data with a handler

Two rules prevent almost every bug:

1. **`volatile`** for each variable that both sides use. Otherwise the compiler may keep an old copy in a register.
2. **Atomic access** for everything larger than one byte, and for every read-modify-write. An 8-bit processor copies a `uint32_t` in four steps, and an interrupt can come between any two of them.

```c
uint32_t copy;
ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {   // <util/atomic.h>
    copy = count;
}
```

The block switches interrupts off and afterwards back to the state they had before. Keep it as short as possible.

### The ring buffer

A handler produces bytes, the main program uses them later. A ring buffer decouples the two:

```text
index    0   1   2   3   4   5   6   7
data     .   .   A   B   C   .   .   .
                 ^           ^
                tail        head
```

The writer stores at `head` and moves it on. The reader takes from `tail` and moves it on. Each index has only one writer and fits into one byte, so no interrupt lock is needed. If `head` equals `tail`, the buffer is empty. One place stays free, so that full looks different.

### Share out the hardware first

Timers, channels and interrupts are parts, just like resistors, and the chip has only a few of them. List the jobs, then give each one to the hardware:

| Job | Best done by |
|---|---|
| Exact pulses, PWM | A timer with an output pin. The processor is not involved |
| A steady tick | A timer in CTC mode with an interrupt |
| Rare, short events | An external or pin-change interrupt |
| Slow things | The main loop |

> [!TIP] Principal Engineer's Notebook
> When a register does not do what I want, I read it back and print it in hexadecimal. Then I compare bit by bit with the datasheet. Nine times out of ten, the clock of the module is off, a mode bit is in the second control register, or a later line has overwritten the first one.

## Worked Example

**Timer 1 has to call a handler exactly 200 times per second. Which registers, and which values?**

1. **Period.** 1 / 200 Hz = 5 ms.
2. **Ticks** at 16 MHz without a prescaler: 80,000. That does not fit into 16 bits (65,536).
3. **Prescaler 8:** 80,000 / 8 = 10,000 ticks. That fits, and there is no remainder.
4. **Compare value:** `OCR1A = 9999;`
5. **Mode CTC and prescaler 8:** `TCCR1B = _BV(WGM12) | _BV(CS11);`
6. **Interrupt:** `TIMSK1 = _BV(OCIE1A);` and then `sei();`
7. **Cross-check.** 16 MHz / 8 / 10,000 = 200 Hz.

If the handler takes 60 clock cycles, it uses 200 x 60 = 12,000 of 16,000,000 cycles per second, less than 0.1 %.

## Common Pitfalls & Safety Notes

> [!WARNING] An interrupt without a handler
> If you enable an interrupt and forget its `ISR`, or misspell the vector name, the program starts again from the beginning each time the event occurs. A program that restarts for no visible reason often has this fault.

- Never wait inside a handler. No `_delay_ms()`, no loop for a flag that another interrupt has to set.
- Interrupt flags are cleared by writing a **1**: `TIFR1 = _BV(OCF1A);`. With `|=` you would also clear every other flag that is set.
- An enabled `USART_UDRE_vect` fires as long as the transmit register is empty. Switch it off when there is nothing to send.
- Reading a counter and clearing it are two steps. Put both into one atomic block.
- The Arduino core uses Timer 0 for `millis()`. If you change it in a sketch, `delay()` and `millis()` are wrong.
- `_delay_ms()` needs the right `F_CPU` and optimization switched on.

## Hands-On Exercises

Do them in this order. Level 7 opens when all ten are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

- `l6-register-math`: Calculate register values
- `l6-gpio-registers`: Switch pins without Arduino
- `l6-timer-tick`: Build your own millis() (thought to code)
- `l6-servo-pwm`: Drive a servo with Timer 1
- `l6-pin-interrupt`: Count pulses with an interrupt
- `l6-ring-buffer`: Write a ring buffer
- `l6-plan-the-chip`: Blank desk: share out the timers (blank desk)
- `l6-why-does-it-hang`: Find out why the program hangs (fault finding)
- `l6-uart-interrupt`: A serial port that never waits
- `l6-fan-speed`: Control a fan without any library (mini-capstone)

```sh
lowlvl start l6-register-math
lowlvl check l6-register-math
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris), online chapter: §9.3.3 digital I/O, pp. 542.e5-542.e9; UART, pp. 542.e23-542.e29; §9.3.6 timers, pp. 542.e29-542.e30; pulse-width modulation, pp. 542.e34-542.e37; §9.3.8 interrupts, pp. 542.e39-542.e43
- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §13.2 microcontrollers, pp. 844-863; §13.5, pp. 874-892
- ATmega328P datasheet (Microchip): chapters I/O-Ports, External Interrupts, 16-bit Timer/Counter1, USART0

The Harris book uses a RISC-V chip. The ideas are the same, but the registers have other names.
