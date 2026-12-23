---
title: "Level 8: Processor Internals & RISC-V Assembly"
description: "What a CPU does with each instruction, and how C becomes RV32I assembly."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 7](wiki:roadmap/level-7).

You need a RISC-V compiler. It comes with the ESP32 boards in the Boards Manager of `lowlvl-cli`, or as `riscv64-unknown-elf-gcc` from your system's package manager. The program then runs on a small simulated RV32I machine, so you need no board.

## Core Concept

### What a processor does

A processor repeats five steps, billions of times:

1. **Fetch** the instruction at the address in the program counter (`pc`).
2. **Decode** it: which operation, which registers?
3. **Execute** the calculation.
4. **Access memory**, if it is a load or a store.
5. **Write back** the result and move `pc` on.

A **single-cycle** processor does all of this in one long clock cycle. A **pipelined** one works on several instructions at once, each in a different step. That is faster, but a taken branch throws away work that has already begun.

RISC-V is an open instruction set. **RV32I** is its base: 32-bit registers, integers only, no multiplication. Every instruction is 32 bits long. Extensions add more: M multiplies, C has short instructions, F calculates with floating point.

### Registers

| Register | Name | Purpose | Kept by a function? |
|---|---|---|---|
| x0 | `zero` | Always 0 | |
| x1 | `ra` | Return address | No |
| x2 | `sp` | Stack pointer | Yes |
| x5-x7, x28-x31 | `t0`-`t6` | Temporary values | No |
| x8, x9, x18-x27 | `s0`-`s11` | Saved values | Yes |
| x10-x17 | `a0`-`a7` | Arguments, result in `a0` | No |

The last column is a contract between caller and function. If you need a value after a call, keep it in an `s` register or on the stack. If you use an `s` register, restore it before you return.

### The most important instructions

| Group | Examples | Meaning |
|---|---|---|
| Calculate | `add a0, a1, a2` | a0 = a1 + a2 |
| With a constant | `addi a0, a0, -1` | Constants from -2048 to 2047 |
| Shift | `slli t0, a1, 2` | t0 = a1 x 4 |
| Load | `lw t1, 8(a0)` | t1 = word at address a0 + 8 |
| Store | `sw t1, 8(a0)` | Word at address a0 + 8 = t1 |
| Branch | `bne t0, t1, loop` | If they differ, go to loop |
| Call, return | `call f`, `ret` | Address of the next instruction goes to `ra` |

Only loads and stores touch the memory. `lb` and `lbu` read one byte, with and without sign. **Pseudoinstructions** such as `li`, `mv`, `j` and `ret` are short names that the assembler translates: `mv a0, t0` is `addi a0, t0, 0`.

### From C to instructions

```c
while (n > 0) {
    n--;
}
```

```text
loop:
    blez a0, done       # leave when n <= 0
    addi a0, a0, -1
    j    loop
done:
```

A function that calls others saves `ra` first, because the call overwrites it:

```text
f:
    addi sp, sp, -16    # sp stays a multiple of 16
    sw   ra, 12(sp)
    call g
    lw   ra, 12(sp)
    addi sp, sp, 16
    ret
```

### Looking into a program

| Tool | Shows |
|---|---|
| `objdump -d file.elf` | The instructions |
| `objdump -S file.elf` | Instructions with the C lines, if compiled with `-g` |
| `nm -S --size-sort file.elf` | Every function and variable with address and size |
| `size file.elf` | Bytes for text, data and bss |
| `addr2line -e file.elf 0x800001a4` | The C line for an address |

The names begin with the compiler's prefix, for example `riscv64-unknown-elf-objdump`. `gcc -S` writes the assembly instead of a program. Compare `-O0` with `-Os`, and you see what the optimizer does.

### Choose a processor with numbers

"Is this chip fast enough?" has an answer: `clock / events per second` is the number of cycles you have for each event. Compare it with what the work costs, and leave half of it free. Then check what cannot be changed later: memory, voltage, pins, radio, and whether you can still buy the chip in five years.

### Read a crash

A RISC-V chip that stops leaves three clues: `mcause` says **why**, `mepc` says **where**, and `mtval` says **which address**. `ra` shows who called. Look up `mepc` in the disassembly, find the register in the brackets, and go back to the line where it got its value.

> [!TIP] Principal Engineer's Notebook
> I keep the ELF file of every version that leaves the house. A crash address from the field is worthless without the exact file it came from, and priceless with it: `addr2line` gives me the line in a second.

## Worked Example

**What does the compiler make of `x = a[i]`, if `a` is an array of `int`, its address is in `a0`, and `i` is in `a1`?**

1. **Offset.** An `int` has 4 bytes, so element i is at 4 x i. `slli t0, a1, 2` multiplies by 4.
2. **Address.** `add t0, a0, t0`
3. **Load.** `lw a0, 0(t0)`
4. **As a number.** `lw` has opcode `0000011` and funct3 `010`. The register numbers are rd = 10 (a0) and rs1 = 5 (t0), and the offset is 0:

```text
offset 12 bits   rs1    funct3  rd     opcode
000000000000     00101  010     01010  0000011   = 0x0002a503
```

5. **Cost.** Three instructions. On a simple processor a load can take longer than a calculation, because it has to wait for the memory.

If the loop runs over the whole array, a good compiler keeps a pointer instead, adds 4 in each pass and saves the first two instructions.

## Common Pitfalls & Safety Notes

> [!WARNING] The contract is not checked
> If you overwrite an `s` register without restoring it, your own function works perfectly. The caller fails later, in a place that has nothing to do with the mistake.

- Words are 4 bytes apart. Adding 1 to a word pointer in assembly moves by one byte.
- `lb` extends the sign: the byte 0xF0 becomes 0xFFFFFFF0. For text and registers of devices use `lbu`.
- `blt` compares with sign, `bltu` without. For addresses and sizes use the unsigned one.
- A function that calls another one has to save `ra`, or it returns to itself forever.
- Test the count **before** the first load. An empty array is a valid argument.
- `size` shows only what the linker knows. Stack and heap come on top.

## Hands-On Exercises

Do them in this order. Level 9 opens when all eleven are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

- `l8-read-assembly`: Read a disassembled function
- `l8-sum-array`: Sum an array in RISC-V assembly
- `l8-uppercase`: Change text byte by byte
- `l8-multiply`: Multiply without a multiplier
- `l8-uart`: Talk to a serial port in assembly
- `l8-call-function`: Call a function from assembly
- `l8-binary-tools`: Find out what fills the memory
- `l8-choose-the-chip`: Blank desk: choose the processor (blank desk)
- `l8-why-did-it-crash`: Read a crash report (fault finding)
- `l8-tiny-cpu`: Build a processor in C (thought to code)
- `l8-memory-monitor`: Write a memory monitor (mini-capstone)

```sh
lowlvl start l8-read-assembly
lowlvl check l8-read-assembly
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §6.2 assembly language, pp. 300-308; §6.3 programming, pp. 308-332; §6.4 machine language, pp. 332-343; §6.5 compiling and linking, pp. 344-355; §7.3 single-cycle processor, pp. 397-413; §7.5 pipelined processor, from p. 438
- *The RISC-V Instruction Set Manual, Volume I* (riscv.org): chapter RV32I
