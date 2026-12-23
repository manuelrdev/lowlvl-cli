---
title: Quick Start
description: From nothing to a blinking LED in about five minutes, then a plain C++ program.
---
## 1. Install

::: tabs
@@ macOS
Open **Terminal** and run:

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
```
@@ Windows
Open **Windows Terminal** (or PowerShell) and run:

```powershell
irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex
```
@@ Linux
Open a terminal and run:

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh
```
:::

The installer asks a couple of questions (where to put your Developer folder, which optional extras you want) and checks every download before using it. When it's done it runs the Environment Doctor, which should end with **0 failures**. The full walk-through is in [Step-by-Step Install](wiki:installation/install).

> [!TIP]
> Open a **new** terminal window after installing, so the `lowlvl-cli` command is found.

## 2. Start it and pick a theme

```sh
lowlvl-cli
```

The first time, a Welcome screen lists the themes. Press [[↑]] and [[↓]] to preview them live, [[Enter]] to keep one, or [[Esc]] to use **Terminal Native**, which matches your terminal's own colors. You can change it later. Then you land on the **Home** window.

## 3. Install your board's core

![Open Preferences for themes, diagnostics and updates. Press F to filter recent projects.](screenshots/home.png)

A *core* is the compiler and settings for a family of boards. You install it once per family.

1. Press [[Alt+B]] (or [[Ctrl+Shift+B]]) to open the **Boards Manager**.
2. Pick a ★ preset, such as **Arduino AVR** (Uno, Nano, Mega), **Arduino UNO R4** or **ESP32** (which includes the Seeed XIAO ESP32 boards), and press [[Enter]].
3. Wait for the download to finish. It can take a few minutes for ESP32.

## 4. Write the sketch

1. Go back to Home with [[Alt+1]] and choose **New Arduino Sketch** (or press [[Ctrl+N]]). An untitled sketch opens. Press [[Ctrl+S]] to name it `Blink`, choose a destination and select Save Here.
2. The editor opens as window 2. Type or paste:

```cpp title="Blink.ino"
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  Serial.println("on");
  delay(500);
  digitalWrite(LED_BUILTIN, LOW);
  Serial.println("off");
  delay(500);
}
```

3. Save with [[Ctrl+S]].

## 5. Plug in, verify, upload

1. Connect the board with a USB **data** cable. Many cheap cables only charge.
2. Press [[Alt+P]] (**Select Board & Port**) and choose your board and its port. Connected boards are usually recognized for you.
3. Press [[Ctrl+R]] (or [[F5]]) to **Verify**. If there's a typo, the error banner shows the line, and [[F8]] jumps to it.
4. Press [[Ctrl+U]] (or [[F9]]) to **Upload**. The LED starts blinking.

## 6. Watch the Serial Monitor

Press [[Alt+M]] (or [[Ctrl+Shift+M]]). You should see `on` and `off` every half second. Garbled characters mean the speed doesn't match: press [[F3]] and choose **115200**.

Try the **Serial Plotter** too ([[Alt+L]]): print `Serial.print("a:"); Serial.println(analogRead(A0));` and watch the line move.

> [!NOTE]
> On Linux, if the port can't be opened ("permission denied"), log out and back in once after installing. The installer added you to the serial-port group, and that only takes effect in a new session.

## 7. A plain C++ program

lowlvl-cli also builds programs that run on your computer:

1. Home → **New Single C/C++ File**, name it `hello.cpp`.
2. Write:

```cpp title="hello.cpp"
#include <cstdio>

int main() {
  for (int i = 1; i <= 3; ++i) std::printf("hello %d\n", i);
  return 0;
}
```

3. Press [[Ctrl+U]] to build and run it. The output appears in its own window.

## Where to next

- Learn step by step, with short lessons: [Guided Learning](wiki:learn)
- Learn the windows and the Home screen: [Home Screen & Workspaces](wiki:using/home-screen)
- Every shortcut, and Cmd keys on macOS: [Keybindings](wiki:using/keybindings)
- Make errors look the way you like: [C/C++ SDK & Error Warnings](wiki:using/sdk-errors)
