---
title: C/C++ IDE Guide
nav: C/C++ IDE (CMake, clangd, Debugger)
description: Write, build, run and debug native C and C++ programs in lowlvl-cli, from a single file to a CMake project with clangd and an integrated GDB/LLDB debugger.
---
lowlvl-cli is a complete C/C++ IDE for programs that run on your computer. You don't need a board. Code Studio shows **[Mode: C++20 · CMake]** (or similar) in the toolbar for these projects, and ▶ Run and Debug are always available.

## Install the toolchain

Open **Preferences → Environment & Packages → C/C++ Toolchain**, or run:

```bash
lowlvl-cli setup-cpp
```

lowlvl-cli detects `clang`/`clang++`, `gcc`/`g++`, MSVC `cl.exe`, MinGW, `cmake`, `ninja`, `make`, `lldb`, `lldb-dap`, `gdb`, `clangd` and `clang-format`. For anything missing, it shows the exact command and runs it only after you press [[Y]]:

| System | What it offers |
|---|---|
| macOS | `xcode-select --install` (clang, lldb, clangd, make), then `brew install cmake ninja llvm` |
| Windows | `winget install LLVM.LLVM`, `Kitware.CMake`, `Ninja-build.Ninja`, `BrechtSanders.WinLibs.POSIX.UCRT` (GCC + GDB) |
| Debian / Ubuntu | `sudo -n apt-get install build-essential clang gdb lldb clangd clang-format cmake ninja-build` |
| Fedora | `sudo -n dnf install …` · Arch: `sudo -n pacman -S …` · openSUSE: `sudo -n zypper install …` |

Package-manager commands use `sudo -n`, which never asks for a password. If sudo needs one, run the printed command yourself.

For CMake and Ninja there's also a **portable** download that needs no admin rights. lowlvl-cli fetches the official GitHub releases, checks their SHA-256 hashes and unpacks them into `<LOWLVL_HOME>/toolchains/cpp/`, then deletes the archives. On Windows the downloads run without opening console windows.

## Single-file programs

Open any `.c` or `.cpp` file and press [[Ctrl+U]] (▶ Run) or [[Ctrl+R]] (✓ Verify). lowlvl-cli compiles it to `<LOWLVL_HOME>/cache/cpp-runs/<name>` with `-Wall -Wextra -g` plus the toolbar's optimization level (`[-O0 ▾]`). It then runs the program in the integrated terminal, where you can type its input.

## CMake projects

**Home → New C/C++ or RTOS Project → C / C++ Project (Native · CMake)**, then pick a standard: C17, C23, C++17, C++20 or C++23. lowlvl-cli creates:

```text
demo/
├── CMakeLists.txt      # CMAKE_EXPORT_COMPILE_COMMANDS ON
├── CMakePresets.json   # debug · release · relwithdebinfo (Ninja when installed)
├── .clangd             # points clangd at build/debug/compile_commands.json
├── lowlvl.toml         # [project] mode = "cpp", [env.native] kind = "cmake"
└── src/main.cpp
```

▶ Run configures the project once with `cmake --preset debug`, builds it with `cmake --build --preset debug --target demo` and runs the result. To switch configuration or target, edit the environment:

```toml
[env.native]
kind = "cmake"
preset = "release"        # debug | release | relwithdebinfo
target = "demo"           # an add_executable() name
```

Compiler errors appear in the gutter and the Problems drawer like any other build.

## clangd: diagnostics, hover, Go to Definition, format

When `clangd` is installed, it starts on demand and reads `compile_commands.json`:

CMake writes that file with the Ninja and Makefile generators. On Windows without Ninja, CMake uses Visual Studio, which doesn't write it, so install Ninja (or the portable download above) for full clangd support.

| Action | Keys |
|---|---|
| Hover information | [[F2]] |
| Go to Definition | [[F12]] |
| Next diagnostic | [[F8]] |
| Format with clang-format | [[Ctrl+T]] or [[Alt+Shift+F]] (Opt+Shift+F on macOS) |

## Integrated debugger

Press [[Alt+F5]] (Debug) to build with debug info and open the debugger drawer under the editor. lowlvl-cli uses **LLDB through lldb-dap** on macOS and **GDB/MI** on Linux and Windows; when one is missing it falls back to the other.

| Action | Keys |
|---|---|
| Toggle breakpoint ● | [[F9]] or click the gutter (also [[Alt+F9]]) |
| Continue | [[F5]] |
| Step Over | [[F10]] |
| Step Into | [[F11]] |
| Step Out | [[Shift+F11]] |
| Stop | [[Shift+F5]] |

F5, F9 and F10 act as debugger keys only in C/C++ and RTOS files, or while a session is running. In Arduino sketches they keep their usual meaning (Verify, Upload, Preferences).

The drawer has **Locals**, **Watch**, **Call Stack** and **Registers** tabs, plus the program's output. Use **[+ Watch]** to add an expression, and click a watch to remove it. Clicking a stack frame opens its source line, and ▶ in the gutter marks where execution stopped.

> [!NOTE] macOS
> macOS asks an administrator to allow debugging the first time. Approve the Developer Tools prompt, or run `sudo DevToolsSecurity -enable` once.

## Choosing the mode

Click the **[Mode: …]** badge to switch between Arduino, C / C++, RTOS (FreeRTOS, Zephyr, QNX, VxWorks) or *Auto-detect*. The choice is saved in `lowlvl.toml` (`[project] mode = "cpp"`). Folders without a `lowlvl.toml` save it in `.lowlvl/mode` instead. Auto-detect reads the files: `CMakeLists.txt` → C/C++, `prj.conf` or `west.yml` → Zephyr, `FreeRTOSConfig.h` → FreeRTOS, `*.ino` → Arduino.
