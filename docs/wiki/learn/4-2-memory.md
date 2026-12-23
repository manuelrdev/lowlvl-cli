---
id: "4-2-memory"
title: "Lesson 4.2: Flash & RAM Budgets"
track: "guided-learning"
module: 4
module_title: "Signals, Memory & Hardware Design"
step: 2
duration_min: 10
difficulty: "intermediate"
modes: ["cli"]
prereqs: ["2-2-serial", "3-2-diagnostics"]
verify: "ram:300"
objectives:
  - "Read the memory report of a build"
  - "Find the largest variables with the Memory Inspector"
  - "Move text from RAM to flash"
---
A microcontroller has two memories. **Flash** holds the program and keeps it without power. **RAM** holds the variables. An UNO has 32 KB of flash, but only 2 KB of RAM. The stack needs a part of the RAM as well. If both meet, the sketch behaves strangely, and no message tells you why.

## Predict

:::predict
Does the text in `Serial.println("Ready")` use flash, RAM or both?
---
Both, on an UNO. The text is stored in flash and copied to RAM at the start. `F("Ready")` leaves it in flash.
:::

## Run

:::lab
Save this sketch as `Weather`, choose an UNO and press [[Ctrl+R]]. You do not need a board.
:::

```cpp title="Weather.ino"
char history[600];
unsigned int used = 0;

void setup() {
  Serial.begin(9600);
  Serial.println("Weather station starting, please wait");
  Serial.println("Commands: r = read, c = clear, h = help");
}

void loop() {
  history[used] = analogRead(A0) / 4;
  used = (used + 1) % sizeof(history);
  Serial.println(history[used]);
  delay(500);
}
```

```output title="Build result"
Sketch uses 1882 bytes (5%) of program storage space. Maximum is 32256 bytes.
Global variables use 868 bytes (42%) of dynamic memory, leaving 1180 bytes for local variables.
```

## Investigate

Press [[F1]] and choose **Firmware Memory Inspector**. It lists functions and variables, the largest first. At the top of the RAM list is `history` with 600 bytes. `Serial` needs memory too, for its buffers.

:::check What saves the most RAM in this sketch?
( ) A shorter name for history :: Names do not exist in the finished program.
(x) A smaller history :: 600 of the 868 bytes belong to it.
( ) F() around both texts :: That helps, but the two texts need only about 80 bytes.
:::

## Modify

Bring the RAM below 300 bytes. The last 60 values are enough.

:::hint 1
There are two things to change: the array and the texts.
:::
:::hint 2
Use `history[60]`, a `byte` for the values, and `F("…")` around each text.
:::
:::hint 3
```cpp title="Weather.ino"
byte history[60];
byte used = 0;

void setup() {
  Serial.begin(9600);
  Serial.println(F("Weather station starting, please wait"));
  Serial.println(F("Commands: r = read, c = clear, h = help"));
}

void loop() {
  history[used] = analogRead(A0) / 4;
  used = (used + 1) % sizeof(history);
  Serial.println(history[used]);
  delay(500);
}
```

The result is 249 bytes (12 %) of RAM. The flash grows a little, to 2070 bytes. That is a good trade on an UNO.
:::

## Make

Open one of your own sketches in the Memory Inspector. Find its largest variable and decide if it must be that large.

:::check
- [ ] The build reports less than 300 bytes of RAM
- [ ] You found the largest variable in the inspector
- [ ] You can say when `F()` helps
:::

:::deep-dive
[Level 5](wiki:roadmap/level-5) has an exercise with a table in flash. [Level 9](wiki:roadmap/level-9) shows where the stack and the variables are.
:::
