---
title: Introduction & How lowlvl-cli Works
nav: Introduction
description: What lowlvl-cli is, how its workspaces fit together, and a short tour for macOS, Windows and Linux.
---
## What lowlvl-cli is

lowlvl-cli is a code editor and hardware workbench that runs inside a terminal. You write an Arduino sketch or a C/C++ program, compile it, upload it to a board, and watch what the board prints, all in one window. It uses `arduino-cli` for boards and your system compiler for programs that run on the computer itself.

![Home dashboard with environment status and three action cards](screenshots/home.png)

## The workspaces

The top row lists numbered workspaces. Press [[Ctrl+1]] to [[Ctrl+8]] or click a tab. On macOS, [[Cmd]] works too.

| Tab | What you do there |
|---|---|
| **1: Home** | See what is installed, which board is plugged in, recent projects and quick actions. |
| **2: Code Studio** | Edit files in tabs, verify with [[Ctrl+R]], run or upload with [[Ctrl+U]], open examples and split the view. |
| **3: Serial** | Read what the board prints and send text back to it. |
| **4: Plotter** | Draw numbers from the board as live graphs, with cursors, triggers and FFT. |
| **5: Libs & Pkgs** | Find and install Arduino libraries, lowlvl-cli packages and third-party board support. Every install asks first. |
| **6: Preferences** | Themes, editor options, plotter settings, boards, updates and folders. |

**Boards Manager**, the **Library & Package Manager** and **Examples** open from Home, from Code Studio or from the command palette ([[F1]]). They close by themselves when you move to another workspace.

## Without a board

Code Studio and **Verify** work with nothing plugged in. **Serial**, **Plotter** and **Run** need a board, so they are dimmed until one is detected. If you open one of them anyway, a **No Board Connected** dialog explains what to do:

![No Board Connected dialog with Rescan Ports, Boards Manager and Close](screenshots/no-board.png)

| Key | Does |
|---|---|
| [[R]] | Scans the USB ports again and opens the tool when a board appears. |
| [[B]] | Opens Boards Manager to install support for your board. |
| [[Esc]] | Closes the dialog and keeps you where you were. |

Programs that run on the computer, such as a plain C++ file with `main()`, run and plot without a board.

## Why it is small

lowlvl-cli is one native program written in Rust. It draws text, not a web page, and redraws only when something changes. With the Serial Monitor open it usually stays under 20 MB of RAM. It sends no usage data. It only contacts the internet when you install boards or libraries, or when you turn on update checks. See [Privacy](wiki:policy/privacy).

## A quick tour

1. Install it with the [interactive installer](wiki:getting-started/interactive) and start `lowlvl-cli`.
2. Pick a theme. You can change it later in Preferences.
3. Plug in a board with a data USB cable. Home shows its name, for example `Arduino UNO R4 WiFi` or `XIAO-ESP32-S3`.
4. Press [[Opt+E]] on macOS or [[Alt+E]] on Windows and Linux, and open **Blink**.
5. Press [[Ctrl+R]] to verify and [[Ctrl+U]] to upload. The board's LED starts blinking.
6. Press [[Ctrl+3]] to read the Serial Monitor, or [[Ctrl+4]] to plot.

| | macOS | Windows | Linux |
|---|---|---|---|
| Modifier for editor shortcuts | [[Opt]] | [[Alt]] | [[Alt]] |
| Typical port name | `/dev/cu.usbmodem…` | `COM3` | `/dev/ttyACM0`, `/dev/ttyUSB0` |
| Recommended terminal | Ghostty, iTerm2, Terminal | Windows Terminal | Any modern terminal |

Next, learn the language in the [programming guide](wiki:guides/programming-guide) and check your wiring with [hardware essentials](wiki:guides/board-hardware-essentials).
