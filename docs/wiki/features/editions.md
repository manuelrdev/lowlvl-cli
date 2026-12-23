---
title: Editions (Terminal & Desktop)
description: lowlvl-cli runs in a terminal. lowlvl-desktop runs the same IDE in its own window, drawn by the CPU with no GPU needed.
---
lowlvl-cli comes in two editions. They share projects, settings and the Developer folder, so you can switch at any time.

## lowlvl-cli (terminal)

Runs in any terminal: local, over SSH, inside tmux or on a Raspberry Pi console. It has no graphical dependencies at all.

```sh
lowlvl-cli                 # open the IDE
lowlvl-cli sketch.ino      # open a sketch
lowlvl-cli --debug-mouse   # show the mouse events your terminal sends
```

## lowlvl-desktop (window)

Opens the same IDE in its own native window on macOS, Windows and Linux. It is useful when you don't want to set up a terminal, font or key mappings.

- **CPU-only rendering.** Cells are drawn into a CPU framebuffer and only the cells that changed are repainted. No GPU, OpenGL, Vulkan, Metal or DirectX is used, and while you are idle only the small CPU and RAM meter in the status bar is redrawn.
- **Native keys.** Cmd and Opt on macOS, Ctrl and Alt on Windows and Linux, and F1–F12.
- **Clipboard and mouse.** Copy and paste use the system clipboard. The pointer turns into a text cursor over the editor and a resize cursor over the plotter's A/B cursors.
- **Zoom.** Cmd/Ctrl + `=` and `-` change the font size; Cmd/Ctrl + `0` resets it.
- **Plotter windows.** A detached plotter opens in a second window.

```sh
lowlvl-desktop             # open the IDE in a window
lowlvl-desktop sketch.ino  # open a sketch
lowlvl-desktop --font-size 17
```

Debuggers and other tools that need a terminal ask you to use lowlvl-cli instead. Updates are downloaded from the releases page.

## lowlvl-sim (circuit simulator)

lowlvl-sim is a separate download: a circuit and microcontroller simulator that either edition can flash with `Ctrl+U`. It is drawn on the CPU too. See the [Circuit Simulator guide](wiki:guides/circuit-simulator).

```sh
lowlvl-sim                 # open the simulator (empty circuit)
lowlvl-sim circuit.lsim    # open a saved circuit
lowlvl-sim --legacy        # 1x, 30 FPS mode for older machines
```

## Downloads

Every release has the archives for both editions and the simulator:

| System | lowlvl-cli | lowlvl-desktop | lowlvl-sim |
|---|---|---|---|
| macOS Apple Silicon | `lowlvl-cli-<version>-aarch64-apple-darwin.tar.gz` | `lowlvl-desktop-<version>-aarch64-apple-darwin.tar.gz` (`.app`) | `lowlvl-sim-<version>-aarch64-apple-darwin.tar.gz` (`.app`) |
| macOS Intel | `lowlvl-cli-<version>-x86_64-apple-darwin.tar.gz` | `lowlvl-desktop-<version>-x86_64-apple-darwin.tar.gz` (`.app`) | `lowlvl-sim-<version>-x86_64-apple-darwin.tar.gz` (`.app`) |
| Windows x64 | `lowlvl-cli-<version>-x86_64-pc-windows-msvc.zip` | `lowlvl-desktop-<version>-x86_64-pc-windows-msvc.zip` | `lowlvl-sim-<version>-x86_64-pc-windows-msvc.zip` |
| Linux x86_64 | `lowlvl-cli-<version>-x86_64-unknown-linux-musl.tar.gz` | `lowlvl-desktop-<version>-x86_64-unknown-linux-gnu.tar.gz` | `lowlvl-sim-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux arm64 | `lowlvl-cli-<version>-aarch64-unknown-linux-musl.tar.gz` | `lowlvl-desktop-<version>-aarch64-unknown-linux-gnu.tar.gz` | `lowlvl-sim-<version>-aarch64-unknown-linux-gnu.tar.gz` |

## Measured on a MacBook Pro

`{{bench:machine}}`

| | lowlvl-cli | lowlvl-desktop |
|---|---|---|
| Binary size | `{{bench:cli-binary}}` | `{{bench:desktop-binary}}` |
| Download size | `{{bench:cli-archive}}` | `{{bench:desktop-archive}}` |
| Idle memory (RSS) | `{{bench:cli-rss}}` | — |
| Idle memory footprint, 1280×720 window | — | `{{bench:desktop-small}}` |
| Idle memory footprint, 1920×1080 window | — | `{{bench:desktop-large}}` |
| Idle CPU | `{{bench:cli-cpu}}` | `{{bench:desktop-cpu}}` |
| Startup to first painted frame | `{{bench:cli-start}}` | `{{bench:desktop-start}}` |

The laptop's screen is smaller than a 1920×1080 window, so macOS shrinks it. The sizes in pixels are what was really drawn.

The window edition uses more memory because the operating system keeps its own copies of the window's pixels. Numbers on other systems and older hardware are estimates until measured.
