---
id: "5-2-debugger"
title: "Lesson 5.2: Step with the Debugger"
track: "guided-learning"
module: 5
module_title: "Advanced Systems"
step: 2
duration_min: 9
difficulty: "advanced"
modes: ["cli"]
prereqs: ["3-2-diagnostics"]
objectives:
  - "Stop a program at a breakpoint"
  - "Find a wrong value while the program runs"
---
A debugger stops a program between two lines and shows its variables. lowlvl-cli uses LLDB on macOS and GDB on Linux and Windows. This lesson debugs a program on your computer, so you need no board. If the compiler or the debugger is missing, `lowlvl-cli setup-cpp` offers to install it.

## Predict

:::predict
This program should print the average of 2, 4 and 9, which is 5. What does it print?

```cpp title="average.cpp"
#include <cstdio>

int main() {
  int values[] = {2, 4, 9};
  int sum = 0;
  for (int i = 1; i < 3; ++i) {
    sum += values[i];
  }
  std::printf("average %d\n", sum / 3);
  return 0;
}
```
---
`average 4`. The loop starts at 1 and misses the first value: (4 + 9) / 3 = 4, because whole numbers drop the fraction.
:::

## Run

:::lab
1. Save the program as `average.cpp` and open it in `lowlvl-cli`.
2. Put the cursor on the line `sum += values[i];` and press [[F9]]. A dot marks the breakpoint.
3. Press [[Alt+F5]] to start the debugger.
:::

The program stops before it runs the marked line. The tab **Locals** shows `i`, `sum` and `values`.

## Investigate

| Key | What it does |
|---|---|
| [[F10]] | Runs one line |
| [[F11]] | Goes into the function that is called |
| [[Shift+F11]] | Runs to the end of the function |
| [[F5]] | Continues to the next breakpoint |
| [[Shift+F5]] | Stops the program |

At the first stop, `i` is 1. That is the mistake: the first value has the index 0.

:::check The debugger stops at the line sum += values[i]. Has this line already run?
( ) Yes :: Then `sum` would already contain the new value.
(x) No :: It stops before the line. Press F10 to run it and watch `sum` change.
( ) Only in the first turn :: The rule is the same in every turn.
:::

## Modify

Repair the program and check the value of `sum` after the loop.

:::hint 1
Compare the first value of `i` with the index of the number 2.
:::
:::hint 2
Change the start value in the `for` line.
:::
:::hint 3
```cpp
for (int i = 0; i < 3; ++i) {
```

After the loop, `sum` is 15 and the average is 5.
:::

## Make

Add a watch for `sum / (i + 1)` and follow the average while the loop runs.

:::check
- [ ] The program stopped at your breakpoint
- [ ] You saw the wrong value of `i` in **Locals**
- [ ] The repaired program prints `average 5`
:::

:::deep-dive
CMake projects, watches and registers are in the [C/C++ IDE guide](wiki:guides/cpp-ide-guide).
:::
