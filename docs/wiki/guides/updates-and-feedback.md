---
title: How Updates & Bug Reports Work
nav: Updates & bug reports
description: The three kinds of update, what happens on each system, and how to attach useful logs to a GitHub report.
---
## Three kinds of update

| Update | What changes | How you start it |
|---|---|---|
| **lowlvl-cli itself** | The `lowlvl-cli` program | Home → **Check / Install Update**, or `lowlvl-cli --update` |
| **Board core (platform)** | Compiler, libraries and upload tools for a board family, installed by `arduino-cli` | Prompt when you plug in a board, or **Boards Manager** |
| **Board connectivity firmware** | Firmware on a board's Wi-Fi/Bluetooth module, such as the UNO R4 WiFi's ESP32-S3 | Same prompt, after the core |

After lowlvl-cli updates itself, the next start shows a short **What's New** window for that version, once. Turn it off with [[D]] or in **Preferences → Application**.

Automatic checks are off by default. Turn them on in **Preferences → Environment & Packages**. Every program update is signature-checked before it replaces anything. See [Auto Updates & Board Firmware](wiki:hardware/updates) for the details.

> [!WARNING]
> A connectivity firmware update replaces the sketch on the board. Save your work first and upload it again afterwards. Keep the cable plugged in until it finishes.

## What happens on each system

- **Board updates** run inside the open IDE. The serial port is released during flashing and the IDE stays open; nothing restarts.
- **lowlvl-cli updates on macOS and Linux** replace the program and restart it in the same terminal.
- **lowlvl-cli updates on Windows** start the new version in a new Windows Terminal tab or console window, so the running program can be replaced safely.
- **Apple Silicon Macs**: some Arduino upload tools are Intel-only. When one needs Rosetta 2, lowlvl-cli asks first. Press [[R]] to install Rosetta 2 and retry, or [[Esc]] to cancel.

![Rosetta 2 prompt with Install and Retry](screenshots/rosetta.png)

## Finding logs

lowlvl-cli writes logs to the `logs` folder of its home folder. With the standard installers that is `~/Developer/lowlvl-cli` on macOS and Linux and `C:\Developer\lowlvl-cli` on Windows. If you set `LOWLVL_HOME`, it is that folder instead.

```text
<LOWLVL_HOME>/logs/lowlvl-cli.log                 general log
<LOWLVL_HOME>/logs/crash.log                      written after a crash
<LOWLVL_HOME>/logs/board-updates/<brand>/…        one report per failed board update
```

Each board-update report starts with a summary: version, operating system, board, FQBN, port, the failure category and a suggested fix. When a board update fails, the dialog offers [[Enter]] to open the report in Code Studio.

## Filing a good bug report

1. Run `lowlvl-cli --bug-report`. It writes a Markdown file with your version and platform, without paths, serial numbers or code.
2. Read it and remove anything you do not want to share. Nothing is uploaded automatically.
3. Open a [bug report](https://github.com/manuelrdev/lowlvl-cli/issues/new?template=bug_report.yml) and fill in your system, terminal, board and the steps that cause the problem.
4. For board-update problems, paste the matching file from `logs/board-updates/<brand>/`.

Board worked, or did not? Tell us with the [board compatibility form](https://github.com/manuelrdev/lowlvl-cli/issues/new?template=board_compatibility.yml). Ideas go in a [feature request](https://github.com/manuelrdev/lowlvl-cli/issues/new?template=feature_request.yml).
