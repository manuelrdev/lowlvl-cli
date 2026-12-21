---
title: VxWorks
nav: VxWorks SDK
description: Set up the free non-commercial VxWorks SDK, build RTP and DKM projects with CMake and wr-cc, and run them on QEMU or a Raspberry Pi 4B.
---
> [!WARNING] Licence
> The Wind River VxWorks SDK is free for non-commercial use, but it may not be redistributed. lowlvl-cli never downloads it.

## Host requirements

The SDK's host tools are **Linux x86-64**. On Windows, use **WSL2**; on macOS, a Linux VM.

## Setup wizard

**RTOS Manager → OS Setup → VxWorks → [[Enter]]**:

1. Download the SDK for your target from <https://labs.windriver.com/vxworks-sdk/>: *QEMU x86-64*, *QEMU sabrelite (i.MX6)* or *Raspberry Pi 4B*.
2. Unpack it to `~/wrsdk-vxworks7-<bsp>`, or set `WIND_SDK_HOME`.
3. Press [[R]]. lowlvl-cli finds `sdkenv.sh`, the `wr-cc` compiler and the BSP. It sets `WIND_SDK_HOME`, `WIND_CC_SYSROOT` and `PATH` for builds.

## RTP and DKM projects

- **RTP** (real-time process): a protected user-mode program, `app.vxe`. This is the default.
- **DKM** (downloadable kernel module): code that runs inside the kernel.

The template uses CMake with `cmake/vxworks.cmake`, which calls `wr-cc -rtp` or `wr-cc -dkm`. ▶ Run builds the project and prints the commands for your target:

```bash
# QEMU x86-64: boot the SDK's kernel
qemu-system-x86_64 -m 1G -kernel $WIND_SDK_HOME/vxsdk/bsps/<bsp>/vxWorks -nographic \
  -net nic -net user,hostfwd=tcp::1534-:1534,hostfwd=tcp::2323-:23
# kernel shell (telnet localhost 2323)
rtpSp "/host/build/debug/app.vxe"
# DKM instead: ld < /host/build/debug/app.out
```

Debug with the SDK's GDB, connecting to the target agent on port 1534. VxWorks needs a processor with an MMU, so microcontrollers are not supported.
