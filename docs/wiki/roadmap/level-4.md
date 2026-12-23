---
title: "Level 4: Pointers, Memory & Bit Manipulation"
description: "Addresses and pointers, where variables live, bit masks, and the parts of C++ that cost nothing."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 3](wiki:roadmap/level-3).

Two exercises use C++. A C++ compiler comes with the C compiler on most systems, and `lowlvl init` shows whether you have one.

## Core Concept

### Pointers

Memory is a long row of bytes, and each byte has an address. A **pointer** is a variable that holds an address and knows the type found there.

```c
uint16_t value = 500;
uint16_t *p = &value;   // & takes the address
*p = 600;               // * goes to that address: value is now 600
```

A function gets copies of its arguments. To let it change your variable, pass the address.

An array name turns into a pointer to the first element in most expressions, and `a[i]` means `*(a + i)`. Adding 1 moves by one **element**: a `uint32_t *` moves by 4 bytes. The array's length is lost on the way, so pass it too.

`NULL` is the pointer that points nowhere. A `const uint8_t *p` promises not to change what it points to.

### Where data lives

| Section | Contents | Kept in | Exists |
|---|---|---|---|
| text, rodata | Code and constants | Flash | Always |
| data | Globals and statics with a start value | RAM, start values in flash | Always |
| bss | Globals and statics that start at 0 | RAM | Always |
| heap | Blocks from `malloc` | RAM | Until `free` |
| stack | Local variables, return addresses | RAM | Until the function returns |

The stack usually grows down from the end of RAM and the heap grows up. Nothing stops them from meeting. Small systems therefore avoid the heap and use arrays or pools whose size is fixed when compiling.

> [!NOTE] Constants on an AVR
> On an ATmega328P, a `const` array is copied to RAM, because flash has its own address space there. `PROGMEM` keeps it in flash. Level 5 returns to this.

Members of a `struct` start at addresses that suit their size, so the compiler may add **padding** between them. Sorting the members from large to small usually saves space.

### Bits and masks

A mask selects bits. Four operations cover nearly every register:

| Goal | Code |
|---|---|
| Set bit n | `reg \|= (1u << n);` |
| Clear bit n | `reg &= ~(1u << n);` |
| Flip bit n | `reg ^= (1u << n);` |
| Test bit n | `if (reg & (1u << n))` |

For a field of several bits, clear it first, then insert the new value:

```c
reg = (reg & ~MASK) | ((value << SHIFT) & MASK);
```

### Registers and volatile

A hardware register is an address. This is how a driver reaches it:

```c
#define PORTB (*(volatile uint8_t *)0x25)
```

**`volatile`** says that the value can change without your code, or that writing it has an effect. The compiler then performs every read and write you wrote. Without it, a loop that waits for a flag may read the flag once and never again. `volatile` does not make an access atomic. That is a topic for Level 6.

### Byte order

The number 0x1234 takes two bytes. **Little-endian** machines, such as AVR, most ARM chips and RISC-V, store 0x34 first. **Big-endian** stores 0x12 first, and many sensors and network protocols send it that way. Build numbers with shifts, `in[0] << 8 | in[1]`, and your code works on every machine.

### The parts of C++ that cost nothing

- **`constexpr`** calculates at compile time. Only the result reaches the chip.
- **`enum class`** is an enumeration that does not mix with integers or other enumerations by accident.
- **Templates** create code for each parameter: `Pin<5>` knows its mask when compiling, so `high()` can become one instruction.
- **RAII:** the constructor takes something, the destructor gives it back. An object that pulls chip select low releases it on every way out of the block.
- **`static_assert`** stops the build when an assumption is wrong.

Exceptions, run-time type information and containers that use the heap do have a cost. Embedded projects often switch them off.

### C or C++ for a driver?

Both languages produce the same instructions for the same register access. C gives you a small, portable interface that every project can use. C++ checks more while compiling: a pin number out of range becomes a build error, and an object releases what it took. The [engineer's guide](wiki:roadmap/engineering-playbook) has a table for the decision, and `l4-c-and-cpp-driver` lets you write one driver both ways.

> [!TIP] Principal Engineer's Notebook
> Before I write a data structure, I write its budget: how many records, how many bytes each, how long until the memory is full. Half of my designs change at this point. A record that shrinks from 12 to 8 bytes stores 50 % more, and no clever code later achieves that.

## Worked Example

**The timer of a chip has the control register `TCR` at address 0x40001000. Bits 2:0 select the prescaler and bit 7 starts the timer. Set prescaler 5 and start it, without touching the other bits.**

1. **Access.** `#define TCR (*(volatile uint32_t *)0x40001000)`
2. **Masks.** The prescaler has the mask `0x7`, the start bit is `1u << 7`.
3. **Read once** into a local variable: `uint32_t r = TCR;`. Suppose it holds 0x62.
4. **Clear the field.** `r &= ~0x7u;` gives 0x60. An OR alone would mix the old 2 with the new 5 and give 7.
5. **Insert.** `r |= 5u;` gives 0x65, and `r |= 1u << 7;` gives 0xE5.
6. **Write once.** `TCR = r;`. The timer never sees a half-finished value.

## Common Pitfalls & Safety Notes

> [!CAUTION] It seems to work
> An access outside an array or through an old pointer is undefined. It may work for weeks and then damage another variable. Test on your computer with `-fsanitize=address,undefined`, as the checker does where the compiler supports it.

- Never return the address of a local variable. It is gone when the function returns.
- `sizeof` of an array parameter is the size of a pointer.
- `reg = 1 << 5` clears all other bits. `reg |= 1 << 5` does not.
- `1 << 31` overflows a signed `int`. Write `1u << 31`, or `(uint32_t)1 << 31` where `int` has 16 bits.
- `reg |= mask` is wrong for flag registers where writing 1 clears a bit: it clears every flag that was set. Read the register description first.
- Casting a `uint8_t *` to `uint32_t *` can crash on a chip that needs aligned addresses.
- An object with a destructor that releases something must not be copied by accident. Delete the copy constructor.

## Hands-On Exercises

Do them in this order. Level 5 opens when all eleven are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

- `l4-pointer-basics`: Work with pointers
- `l4-bit-fields`: Pack fields into a register
- `l4-register-bits`: Set and clear register bits
- `l4-memory-map`: Find where data lives
- `l4-byte-order`: Read and write byte order
- `l4-block-pool`: Replace malloc with a block pool
- `l4-cpp-guard`: Let C++ clean up for you
- `l4-plan-the-data`: Blank desk: plan the memory of a logger (blank desk)
- `l4-c-and-cpp-driver`: One driver in C and in C++ (thought to code)
- `l4-memory-bugs`: Fix four memory bugs (fault finding)
- `l4-portable-driver`: Write a driver that fits any board (mini-capstone)

```sh
lowlvl start l4-pointer-basics
lowlvl check l4-pointer-basics
```

## Book References

- *Como Programar em C* (Deitel, Deitel; Portuguese edition): Chapter 7 pointers (PDF pp. 301-330), §10.2 structures (PDF pp. 462-464), §10.9 bit operators (PDF pp. 477-486), §12.3 dynamic memory (PDF pp. 551-552)
- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §6.5 memory map, pp. 344-346; §6.6 byte order, pp. 355-356; Appendix C, §C.8 and §C.11, pp. 545.e21-545.e50

The books do not cover modern C++. That part of the lesson was written for this roadmap.
