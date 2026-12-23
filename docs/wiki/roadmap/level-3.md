---
title: "Level 3: Binary, Logic Gates & C Basics"
description: "Binary and hexadecimal numbers, logic gates, and the structure of a C program."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 2](wiki:roadmap/level-2).

From this level on you write C, so you need a C compiler. `lowlvl init` shows whether one is installed, and [Start Here](wiki:roadmap/start) explains how to get one.

## Core Concept

### Numbers are patterns of bits

A wire is high or low, so a digital circuit counts in twos. Each binary digit is worth twice as much as the one to its right:

| Bit | 7 | 6 | 5 | 4 | 3 | 2 | 1 | 0 |
|---|---|---|---|---|---|---|---|---|
| Weight | 128 | 64 | 32 | 16 | 8 | 4 | 2 | 1 |
| 0x5A | 0 | 1 | 0 | 1 | 1 | 0 | 1 | 0 |

64 + 16 + 8 + 2 = 90. A group of `n` bits has `2ⁿ` patterns, so 8 bits count from 0 to 255.

**Hexadecimal** is shorthand for binary. One hex digit stands for exactly four bits, which is why datasheets use it for registers and addresses:

| Hex | Binary | Hex | Binary | Hex | Binary | Hex | Binary |
|---|---|---|---|---|---|---|---|
| 0 | 0000 | 4 | 0100 | 8 | 1000 | C | 1100 |
| 1 | 0001 | 5 | 0101 | 9 | 1001 | D | 1101 |
| 2 | 0010 | 6 | 0110 | A | 1010 | E | 1110 |
| 3 | 0011 | 7 | 0111 | B | 1011 | F | 1111 |

C writes hexadecimal with `0x`. The prefix `0b` for binary is accepted by GCC and Clang.

### Negative numbers

In **two's complement** the highest bit has a negative weight. For 8 bits that is -128, so the range is -128 to 127. To negate a number, invert all bits and add 1.

The bits do not say whether they are signed. `0xFF` is 255 as a `uint8_t` and -1 as an `int8_t`. The type decides.

### Gates

| Gate | Output is 1 when | C operator on bits |
|---|---|---|
| AND | all inputs are 1 | `a & b` |
| OR | at least one input is 1 | `a \| b` |
| XOR | the inputs differ | `a ^ b` |
| NOT | the input is 0 | `~a` |
| NAND | not all inputs are 1 | `~(a & b)` |

The C operators work on every bit of a number at once. A **full adder** needs two XOR gates for the sum bit and a few AND and OR gates for the carry. Eight of them in a row add two bytes.

A circuit whose output depends only on its inputs is **combinational**. A circuit that remembers something is **sequential**. A **state machine** is the most useful sequential circuit: it stores one state, and a table says which state comes next. In C that is an `enum` and a `switch`.

### The structure of a C program

```c
#include <stdint.h>                  // names such as uint8_t

#define LIMIT 100                    // replaced before compiling

static uint8_t clamp(uint16_t x) {   // return type, name, parameters
    if (x > LIMIT) {
        return LIMIT;
    }
    return (uint8_t)x;
}

int main(void) {                     // the program starts here
    uint8_t level = clamp(250);
    return level == LIMIT ? 0 : 1;
}
```

The compiler translates each `.c` file on its own. A **header** (`.h`) holds the declarations that several files share. The linker then joins the results.

### Types with a known size

`int` has 16 bits on an Arduino UNO and 32 on most larger chips. Firmware therefore uses the types from `stdint.h`:

| Type | Bits | Range |
|---|---|---|
| `uint8_t` | 8 | 0 to 255 |
| `int8_t` | 8 | -128 to 127 |
| `uint16_t` | 16 | 0 to 65,535 |
| `int16_t` | 16 | -32,768 to 32,767 |
| `uint32_t` | 32 | 0 to 4,294,967,295 |

Integer division drops the remainder: `7 / 2` is 3. So multiply first, divide last, and make sure the product fits the type.

### From a sentence to a state machine

Requirements come as sentences, programs need states. Do the translation on paper:

1. **Underline the nouns and the numbers.** They become inputs, outputs and constants.
2. **List the states** in which the device can stay for a while: *closed*, *open*, *alarm*. "The door is being opened" is an event, not a state.
3. **Make a table:** one row per state, one column per event. An empty cell is a question you have not asked yet.
4. **Decide the start and the fault.** Which state comes after power-on? Which one if an input is impossible?
5. **Only then write the `switch`.** Each cell becomes one line.

```c
typedef enum { CLOSED, OPEN, ALARM } door_state;

switch (state) {
case OPEN:
    if (!door_open) state = CLOSED;
    else if (now - since >= 30000u) state = ALARM;
    break;
/* ... */
}
```

> [!TIP] Principal Engineer's Notebook
> The empty cells of the table are the best part of the work. "What happens if the button is pressed during the alarm?" costs a minute on paper and a week when a customer finds it. I ask about every empty cell before I open the editor.

## Worked Example

**A sensor delivers the byte `0xE7`. It is a temperature in degrees Celsius, in two's complement. What does it say, and how does C get there?**

1. **Split it.** E is `1110` and 7 is `0111`: `1110 0111`.
2. **Sign.** Bit 7 is 1, so the value is negative.
3. **Magnitude.** Invert: `0001 1000`. Add 1: `0001 1001`, which is 25. The temperature is -25 °C.
4. **Cross-check.** 0xE7 is 231 without a sign, and 231 - 256 = -25.
5. **In C.** `int8_t t = (int8_t)raw;` changes no bit. It only tells the compiler how to read them.
6. **To Fahrenheit, with integers.** `t * 9 / 5 + 32` gives -225 / 5 + 32 = -13. Written as `9 / 5 * t + 32` it gives 7, because `9 / 5` is 1.

## Common Pitfalls & Safety Notes

> [!WARNING] = is not ==
> `if (x = 5)` stores 5 in x and is always true. Compile with `-Wall -Wextra` and treat every warning as an error. The checker does.

- `&` works on bits, `&&` on whole values. `6 & 1` is 0, but `6 && 1` is 1.
- An array of `n` elements ends at index `n - 1`. A loop with `i <= n` reads past it.
- Without `break`, a `case` runs on into the next one.
- Unsigned arithmetic wraps around: `uint8_t` 255 + 1 is 0. Signed overflow is undefined in C, so the compiler may do anything.
- `raw * 5000` with a 16-bit `int` overflows from raw = 7. Convert first: `(uint32_t)raw * 5000`.
- A string needs one more byte than it has characters, for the zero at its end.
- `'7'` is a character with the code 55. The number is `'7' - '0'`.

## Hands-On Exercises

Do them in this order. Level 4 opens when all nine are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

- `l3-number-systems`: Read binary and hexadecimal
- `l3-gates-to-adder`: Build an adder from gates
- `l3-parity`: Compute a parity bit
- `l3-integer-math`: Scale a sensor value with integers
- `l3-number-to-text`: Turn numbers into text
- `l3-state-machine`: Control a traffic light (thought to code)
- `l3-plan-the-logic`: Blank desk: plan a door alarm (blank desk)
- `l3-fix-the-bugs`: Fix four classic C bugs (fault finding)
- `l3-fan-controller`: Turn a requirement into code (mini-capstone)

```sh
lowlvl start l3-number-systems
lowlvl check l3-number-systems
```

## Book References

- *Digital Design*, 6th ed. (Mano, Ciletti): §1.2 to §1.6 number systems (PDF pp. 31-58), §2.8 gates (PDF pp. 144-155), §3.8 exclusive-OR (PDF pp. 224-233), §4.5 adders (PDF pp. 293-299)
- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §1.4 and §1.5, pp. 7-20; §3.4 state machines, pp. 121-137; Appendix C, C programming, pp. 545.e3-545.e50
- *Como Programar em C* (Deitel, Deitel; Portuguese edition): Chapter 2 (PDF pp. 37-57), §4.7 switch (PDF pp. 145-151), Chapter 5 functions (PDF from p. 187), Chapter 8 strings (PDF from p. 366)
