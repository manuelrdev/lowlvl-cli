---
title: "Level 9: Startup Code, Linker Scripts & Concurrency"
description: "What runs before main(), where the linker puts it, and how several tasks share one CPU."
translate: no
---
## Prerequisites & Unlock Requirement

Pass every required exercise of [Level 8](wiki:roadmap/level-8).

You need the RISC-V compiler from Level 8 and `avr-gcc` from Level 5.

## Core Concept

### Where a program lives

The compiler sorts everything into sections. The **linker script** gives each section an address:

| Section | Contents | In flash | In RAM |
|---|---|---|---|
| `.text` | Instructions | Yes | |
| `.rodata` | Constants | Yes | |
| `.data` | Variables with a start value | The start values | The variables |
| `.bss` | Variables that start with 0 | | Yes |
| Stack | Local variables, return addresses | | Yes, from the top down |

`.data` exists twice. The variables have to be in RAM, but RAM is empty after switching on, so the start values wait in flash. In the linker script, `> RAM AT > FLASH` says exactly that.

A linker script consists of two parts. `MEMORY` lists the memories of the chip with address and size. `SECTIONS` says what goes where. A line such as `__bss_start = .;` creates a symbol with the current address, which the startup code can use. A symbol has only an address and no contents, so in C you write `&__bss_start`.

### Before main()

After a reset the processor starts at a fixed address. C cannot run yet. The **startup code** has to:

1. set the stack pointer to the end of RAM
2. copy `.data` from flash to RAM
3. fill `.bss` with zeros
4. call `main()`

With Arduino, avr-libc does this for you. On most ARM and RISC-V chips it is a short file in your project.

### Several jobs, one processor

| Design | How it works | Suitable for |
|---|---|---|
| Superloop | One loop does everything in order | Small programs |
| Cooperative scheduler | A table of tasks with periods, each runs to its end | Most small firmware |
| Preemptive RTOS | An important task interrupts a less important one | Hard deadlines, long calculations |

In a cooperative system the longest task decides how long every other one may have to wait. In a preemptive one it does not, but now two tasks can touch the same data at the same time.

### How an RTOS switches

Each task has its own stack. To switch, the RTOS saves the registers of one task on its stack, remembers its stack pointer, loads the stack pointer of the next task and restores its registers. The `ret` at the end then returns into the other task.

The **scheduler** decides who is next: usually the ready task with the highest priority. A task that sleeps or waits costs no time.

### Sharing data

- A **critical section** switches interrupts off for a few instructions. Keep it short.
- A **semaphore** counts: give adds one, take waits until there is one. An interrupt uses it to wake a task.
- A **mutex** protects data. Only the task that locked it may unlock it.
- A **queue** copies data from one task to another. If you can use one, you often need no lock at all.

Two well-known problems come with locks. In a **deadlock**, two tasks each hold what the other one needs. In a **priority inversion**, an important task waits for a lock that an unimportant one holds, while a third one keeps that from running. Many RTOS mutexes solve it with priority inheritance: the holder gets the priority of the waiting task.

### Watchdog

A watchdog is a timer that resets the chip unless the program feeds it in time. It helps only if feeding means "everything is well". Let each task report, and feed when all reports are there. After a reset, read the cause and store or send it. Otherwise nobody learns that the device has restarted.

### Plan the tasks on paper

For each job write down: period, time it needs, latest moment it may finish, and what it waits for. Then:

1. Shortest period, highest priority.
2. Add up the load. Above about 70 % it needs a careful look.
3. Draw an arrow for each piece of data between tasks. Every arrow becomes a **queue**, and every place where two arrows meet the same variable needs an explanation.
4. Interrupt handlers only put data into a queue.
5. Give each stack a reserve of about 30 % and measure it.

If all jobs are short, a simple event loop is enough. An RTOS adds stacks, switches and new kinds of errors, so it should solve a problem you really have.

> [!TIP] Principal Engineer's Notebook
> A system that "hangs sometimes" nearly always has two parties that touch the same thing. I list everything that is shared: variables, buses, buffers inside library functions. The fault is on that list, usually in the line where somebody wrote "cannot happen".

## Worked Example

**Task A runs every 10 ms and needs 2 ms. Task B runs every 50 ms and needs 15 ms. A has the higher priority. Does it work?**

1. **Load.** 2/10 + 15/50 = 0.2 + 0.3 = 50 %. Below 100 %, so it is possible at all.
2. **Cooperative.** If B has just started, A waits for 15 ms and misses its period of 10 ms. It does not work.
3. **Way out without an RTOS.** Split B into parts of at most 8 ms. Then A waits for 8 ms, runs for 2 ms and is finished just in time. There is no reserve, so smaller parts are better.
4. **Preemptive.** A interrupts B every 10 ms. B gets 8 ms of each 10 ms: after 10 ms it has done 8 ms. It needs 7 ms more and is finished after 10 + 2 + 7 = 19 ms, well before 50 ms.
5. **The price.** Two stacks instead of one, time for the switches, and care with shared data.

## Common Pitfalls & Safety Notes

> [!WARNING] A watchdog is not a safety system
> While the chip hangs and restarts, its outputs may stay as they are or float. Hardware has to bring motors and heaters into a safe state by itself, for example with a pull-down resistor at the transistor and a thermal fuse.

- Never feed the watchdog from a timer interrupt. It keeps running when the main program hangs.
- On AVR chips the watchdog stays on after it has caused a reset, with about 16 ms. Switch it off first, or the chip resets forever.
- A stack that is too small overwrites other data without a message. Fill it with a pattern and look later how much is left.
- Take several locks always in the same order. Then no deadlock can occur.
- In an interrupt, never wait for a lock.
- If `*(COMMON)` or `.sbss` is missing in a linker script, some variables end up in an unexpected place. Look at the map file (`-Wl,-Map=out.map`).
- Compare times as `(int16_t)(uint16_t)(now - next) >= 0`. The comparison `now >= next` fails when the counter wraps around.

## Hands-On Exercises

Do them in this order. Level 10 opens when all ten are passed. The words in brackets name the [kind of exercise](wiki:roadmap/engineering-playbook#five-kinds-of-exercises).

- `l9-schedule-math`: Calculate a schedule
- `l9-linker-script`: Write a linker script
- `l9-startup`: Write the code before main()
- `l9-scheduler`: Write a cooperative scheduler
- `l9-watchdog`: Supervise three tasks with a watchdog
- `l9-context-switch`: Switch between two stacks
- `l9-plan-the-tasks`: Blank desk: divide the work into tasks (blank desk)
- `l9-why-does-it-stall`: Why does the system stall? (fault finding)
- `l9-rtos-core`: Decide which task runs (thought to code)
- `l9-event-kernel`: Build a small event kernel (mini-capstone)

```sh
lowlvl start l9-schedule-math
lowlvl check l9-schedule-math
```

## Book References

- *Digital Design and Computer Architecture, RISC-V Edition* (Harris, Harris): §6.5 compiling, assembling and loading, pp. 344-355; §6.6.2 exceptions, pp. 356-359; §9.3.6 timers and §9.3.8 interrupts, pp. 542.e29 and 542.e39-542.e43 (online chapter)
- *Practical Electronics for Inventors*, 4th ed. (Scherz, Monk): §13.2 watchdog timer, pp. 844-850
- *Como Programar em C* (Deitel, Deitel; Portuguese edition): §7.11 pointers to functions, PDF from p. 338

The books do not cover linker scripts in detail, RTOS scheduling or semaphores. Those parts were written for this roadmap. The wiki also has a page about [FreeRTOS](wiki:guides/rtos-freertos).
