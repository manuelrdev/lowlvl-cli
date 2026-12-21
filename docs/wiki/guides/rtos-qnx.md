---
title: QNX
nav: QNX SDP 8.0
description: Set up the free non-commercial QNX SDP 8.0, build with CMake and qcc, run on QEMU or a Raspberry Pi over SSH and debug with pdebug and GDB.
---
> [!WARNING] Licence
> QNX Software Development Platform 8.0 is free for non-commercial use, but it may not be redistributed. lowlvl-cli never downloads it. You install it yourself from QNX, and lowlvl-cli finds it.

## Host requirements

The QNX SDP host tools run on **Linux x86-64**. On Windows, install them inside **WSL2** (Ubuntu) and run lowlvl-cli there. On macOS, use a Linux VM or another Linux machine.

## Setup wizard

**RTOS Manager → OS Setup → QNX → [[Enter]]** shows these steps, and [[O]] opens the download page:

1. Create a myQNX account and request a free non-commercial licence at <https://www.qnx.com/getqnx>.
2. Install **QNX Software Center**, then install *QNX Software Development Platform 8.0* into `~/qnx800`.
3. Press [[R]] in the RTOS Manager. lowlvl-cli finds `~/qnx800` (or `$QNX_TARGET`), `qnxsdp-env.sh` and `qcc`. It sets `QNX_HOST`, `QNX_TARGET` and `PATH` for builds, so you don't need to source the script.

## Projects

QNX targets need an MMU: a Raspberry Pi 4/5, an i.MX 8M EVK or QEMU (see the [board catalog](wiki:guides/rtos-board-catalog)). The template is a CMake project with `cmake/qnx.cmake`, which uses `qcc -Vgcc_ntoaarch64le` (or `gcc_ntox86_64`), and a POSIX-threads `main.c`.

▶ Run builds the project and prints the next steps for your target. **RTOS Manager → Targets** keeps your SSH target (`user@host`, edit it with [[E]]):

```bash
# QEMU
mkqnximage --type=qemu --arch=x86_64 --ssh-ident=none --build --run
scp -P 2222 build/debug/app root@localhost:/tmp/
ssh -p 2222 root@localhost /tmp/app
# Raspberry Pi 4 over SSH
scp build/debug/app root@<pi>:/tmp/ && ssh root@<pi> /tmp/app
# Debug: start pdebug on the target, then attach GDB
pdebug 8000 &
ntoaarch64-gdb build/debug/app   # (gdb) target qnx <ip>:8000
```
