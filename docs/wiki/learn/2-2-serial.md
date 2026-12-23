---
id: "2-2-serial"
title: "Lesson 2.2: Serial Monitor, Baud Rates & Line Endings"
track: "guided-learning"
module: 2
module_title: "Sensing & Live Telemetry"
step: 2
duration_min: 8
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["1-1-blink"]
playground_example: "blink"
sim_project: "1-1-blink.lsim"
verify: "compile"
starter: "1-1-blink"
objectives:
  - "Send readable values from the board to the computer"
  - "Find the cause of unreadable characters"
  - "Send a command to the board"
---
The serial port sends text between the board and the computer, one bit after the other. The **baud rate** is the number of bits per second. Both sides must use the same rate.

## Predict

:::predict
A sketch uses `Serial.begin(115200)`, but the monitor listens at 9600. What do you see?
---
Unreadable characters or nothing. The monitor cuts the stream of bits in the wrong places. The sketch itself runs normally.
:::

## Run

:::lab
Blink prints `led:1` and `led:0`. Change the label so that it prints `state:1` and `state:0`.
:::

:::mode playground
Run the sketch and open the Serial window (`3`). The playground can only receive, so skip the command at the end of this lesson.
:::
:::mode sim
Flash Blink from lesson 1.1 with [[Ctrl+U]], then press [[Alt+M]] for the Serial Monitor. The text comes from the simulated board.
:::
:::mode hardware
Flash Blink from lesson 1.1 with [[Ctrl+U]], then press [[Alt+M]] for the Serial Monitor.
:::

## Investigate

lowlvl-cli reads the rate from `Serial.begin(...)` in your sketch, so both sides usually agree. [[F3]] picks another rate by hand. If the text looks wrong, a banner suggests a rate.

`Serial.print()` stays on the same line. `Serial.println()` ends the line. When **you** send something, the monitor adds a **line ending**. [[F4]] chooses it: none, NL, CR or both.

:::check A sketch waits for the character NL before it acts. Your command does nothing. What do you check first?
( ) The USB cable :: You already see output, so the connection works.
(x) The line ending, with F4 :: With the setting "none", the NL that the sketch waits for never arrives.
( ) The theme :: Colors do not change what is sent.
:::

## Modify

Change the label from `led` to `state`.

:::hint 1
Only the text in quotes changes. The variable can stay as it is.
:::
:::hint 2
Look for `Serial.print("led:")`.
:::
:::hint 3
```cpp title="Solution"
const int LED = LED_BUILTIN;
int state = LOW;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  state = !state;
  digitalWrite(LED, state);
  Serial.print("state:");
  Serial.println(state);
  delay(500);
}
```
:::

## Make

On the simulator or a board, switch the LED with the commands `1` and `0`:

```cpp title="Command.ino"
void setup() {
  Serial.begin(115200);
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  if (Serial.available() > 0) {
    char c = Serial.read();
    if (c == '1') digitalWrite(LED_BUILTIN, HIGH);
    if (c == '0') digitalWrite(LED_BUILTIN, LOW);
  }
}
```

:::check
- [ ] The monitor prints `state:1` and `state:0`
- [ ] You can explain what `println` adds
- [ ] The LED obeys `1` and `0`, or you work in the browser
:::

:::deep-dive
Logging, hex view and timestamps are in [Serial Monitor & Braille Plotter](wiki:using/serial).
:::
