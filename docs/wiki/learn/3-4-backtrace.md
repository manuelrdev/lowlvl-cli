---
id: "3-4-backtrace"
title: "Lesson 3.4: Decode an ESP32 Crash"
track: "guided-learning"
module: 3
module_title: "Real-World Embedded Workflows"
step: 4
duration_min: 8
difficulty: "intermediate"
modes: ["playground", "hardware"]
prereqs: ["2-2-serial", "3-2-diagnostics"]
playground_example: "xiao"
board: "esp32:esp32:XIAO_ESP32S3"
objectives:
  - "Find the source line behind a Guru Meditation Error"
  - "Explain what a backtrace is"
---
When an ESP32 crashes, it prints a **Guru Meditation Error** and restarts. The message contains a **backtrace**: the addresses of the functions that were running, the newest first. lowlvl-cli turns these addresses into names and line numbers.

## Predict

:::predict
A backtrace names `readSensor()`, then `loop()`, then `loopTask()`. Which of them crashed?
---
`readSensor()`. The first line is where it happened. `loop()` called it, and `loopTask()` is the part of the core that calls `loop()`.
:::

## Run

:::lab
Look at a decoded crash and find the line of the sketch that failed.
:::

:::mode playground
Open the Serial window (`3`) and press **Decode ESP32 panic**. The crash is a recorded example.
:::
:::mode hardware
You need an ESP32 board. Flash this sketch and open the Serial Monitor with [[Alt+M]]:

```cpp title="Crash.ino"
int* sensor = nullptr;

void readSensor() {
  Serial.println(*sensor);
}

void setup() {
  Serial.begin(115200);
  delay(2000);
}

void loop() {
  readSensor();
}
```
:::

```output title="A decoded backtrace"
0x400d1a2c: readSensor() at xiao_esp32s3_temp.ino:18
0x400d1b05: loop() at xiao_esp32s3_temp.ino:27
0x400e3a1d: loopTask(void*) at cores/esp32/main.cpp:74
```

## Investigate

`LoadProhibited` means that the program read from an address that it may not use. `EXCVADDR` is that address. If it is 0 or a very small number, look for a pointer that is still null.

The decoder needs the files of your **latest build**. If you changed the code after the upload, the line numbers no longer match.

:::check The backtrace points to a line that is a comment. What went wrong?
( ) The ESP32 is broken :: A broken chip does not shift line numbers.
(x) The code changed since the last upload :: Upload again, then make it crash once more.
( ) The baud rate is wrong :: Then you could not read the message at all.
:::

## Modify

Repair `Crash.ino` so that it prints a value.

:::hint 1
`sensor` points nowhere. A pointer needs something to point to.
:::
:::hint 2
Make a normal variable and store its address in the pointer.
:::
:::hint 3
```cpp
int value = 42;
int* sensor = &value;
```
:::

## Make

Add a check, so that a null pointer prints a message instead of a crash.

:::check
- [ ] You found the line that crashed
- [ ] You can say who called the function that crashed
- [ ] Your repaired sketch checks the pointer before it uses it
:::

:::deep-dive
[Serial Monitor](wiki:using/serial#esp32-crash-backtraces) lists the supported chips. Pointers are the subject of [Level 4](wiki:roadmap/level-4).
:::
