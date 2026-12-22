---
title: RTOS Overview
nav: RTOS Overview & Manager
description: Real-time operating systems in lowlvl-cli: FreeRTOS, Zephyr, QNX and VxWorks, the RTOS Manager, projects, the task inspector and the trace timeline.
---
A real-time operating system (RTOS) runs several **tasks** (threads) on one processor and switches between them by priority, with predictable timing. lowlvl-cli supports four:

| RTOS | Licence | Runs on | Installed by lowlvl-cli |
|---|---|---|---|
| [FreeRTOS](wiki:guides/rtos-freertos) | MIT | MCUs (ESP32, RA4M1, STM32, RP2040, AVR…), POSIX/Win32 simulator | Yes: the kernel, SHA-256 checked |
| [Zephyr](wiki:guides/rtos-zephyr) | Apache-2.0 | 800+ boards, `native_sim`, QEMU | Yes: an isolated `west` workspace |
| [QNX SDP 8.0](wiki:guides/rtos-qnx) | Free non-commercial licence | MMU boards (Raspberry Pi 4/5, i.MX 8), QEMU | No: setup wizard only |
| [VxWorks SDK](wiki:guides/rtos-vxworks) | Free non-commercial licence | MMU boards (Raspberry Pi 4B), QEMU | No: setup wizard only |

QNX and VxWorks may not be redistributed, so lowlvl-cli never downloads them. Their setup wizards link to the official download pages and find the SDK once you've installed it.

## The RTOS Manager

Open it with [[Alt+Shift+R]] (Opt+Shift+R on macOS; also [[Ctrl+Shift+O]]), from **5: Libs & Pkgs → 3: RTOS**, from **Home → Tools → RTOS Manager**, or from **Preferences**. Switch panels with [[Tab]] or [[←]]/[[→]], or click their tabs:

| Panel | What it does |
|---|---|
| C/C++ Toolchain | Compilers, CMake, Ninja, debuggers and clangd, with [[Y]]/[[N]] installs |
| Board Catalog | Every supported board: search with [[/]], filter by RTOS with [[F]], show only My Boards with [[M]] |
| OS Setup | Install FreeRTOS or Zephyr; open the QNX and VxWorks setup wizards; [[O]] opens the official site |
| Kernel Config | Edit `FreeRTOSConfig.h`, the CMake heap scheme, Zephyr `prj.conf`, and add Devicetree overlay snippets |
| Task Inspector | Live tasks: name, state, priority, stack used / high-water mark %, CPU % |
| Trace Timeline | A Gantt chart of when each task ran, was blocked or served an interrupt |
| Targets | How code reaches the target: USB, SWD/JTAG probe, SSH or QEMU/simulator |

## Create a project

**Home → New C/C++ or RTOS Project → RTOS Project**, then pick the RTOS and a target. Your **My Boards** come first, simulators next. Boards that can't run the chosen RTOS explain why (see the [MMU rule](wiki:guides/rtos-board-catalog)). Code Studio then shows a badge such as **[Mode: Zephyr · xiao_esp32c6]** or **[Mode: FreeRTOS · posix]**.

▶ Run and Debug stay enabled for simulator and QEMU targets. Serial and Plotter are dimmed only when there is no physical port.

## Task Inspector and Trace Timeline

Both panels fill in live from ▶ Run output and from the Serial Monitor. They understand:

```text
lowlvl:task name=sensor state=blocked prio=3 stack=2048 used=812 cpu=4.2
lowlvl:trace 120500 in sensor          # also: out, block, ready, isr, isr_end
```

They also read FreeRTOS `vTaskList()` and `vTaskGetRunTimeStats()` tables and Zephyr's thread analyzer. The RTOS templates already print these lines.

Stack use turns **yellow above 75 %** and **red above 90 %**. In the timeline, zoom with [[+]]/[[-]] or the mouse wheel at the pointer, pan with [[H]]/[[L]] or [[Shift+←]]/[[Shift+→]], reset with [[0]], and hover a bar for its exact times.

See also: [Board catalog](wiki:guides/rtos-board-catalog) · [C/C++ IDE](wiki:guides/cpp-ide-guide).
