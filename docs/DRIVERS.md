# OS setup: drivers, serial permissions and C/C++ SDKs

Run `lowlvl-cli --doctor` first. It checks everything on this page and prints
the exact command for anything missing (`--doctor --json` gives the same
report in machine-readable form). This page explains the background.

What you need:

| Tool | Needed for | Required? |
|---|---|---|
| [arduino-cli](https://arduino.github.io/arduino-cli/latest/installation/) | Arduino builds, uploads, boards and libraries | for boards |
| clangd | live diagnostics, completion, go-to-definition | recommended |
| clang-format | Auto Format (`Ctrl+T`) | optional |
| a host compiler (clang, gcc or zig) | plain C/C++ projects | for host projects |
| clang-tidy or cppcheck | Static Code Check | optional |
| PlatformIO Core (`pio`) | building PlatformIO projects as-is | optional |

lowlvl-cli finds tools on `PATH` and in common install folders. Set absolute
paths under `[tools]` in `config.toml` to override detection (see
[REFERENCE.md](REFERENCE.md#configtoml)).

After installing arduino-cli, install the cores for your boards from the
**Boards Manager** (`Ctrl+Shift+B` / `Alt+B`). Its ★ presets add the right
board-manager URL and install the core in one step: Arduino AVR, Uno R4, ESP32
(including Seeed XIAO ESP32-C3/S3), ESP8266, Seeed XIAO SAMD21, Raspberry Pi
Pico / RP2040, STM32 and Teensy.

---

## Windows (10/11, PowerShell / Windows Terminal)

### Tools

```powershell
winget install ArduinoSA.CLI          # arduino-cli
winget install LLVM.LLVM              # clang, clangd, clang-format, clang-tidy
winget install Cppcheck.Cppcheck      # optional
```

LLVM's installer doesn't always add itself to PATH: lowlvl-cli also looks in
`C:\Program Files\LLVM\bin`. For gcc, install [MSYS2](https://www.msys2.org/),
then in the *MSYS2 UCRT64* shell run `pacman -S mingw-w64-ucrt-x86_64-gcc`.
lowlvl-cli looks in `C:\msys64\ucrt64\bin`, `clang64\bin` and `mingw64\bin`
automatically. `zig` (`winget install zig.zig`) also
works as a host compiler (`zig cc`).

lowlvl-cli detects Visual Studio Build Tools and parses MSVC-style errors, but
host builds use clang, gcc or zig.

### USB-serial drivers

Boards show up as `COM3`, `COM4`, and so on. Open **Device Manager → Ports (COM &
LPT)** while you plug the board in to see which one.

| Chip / board | Driver |
|---|---|
| Arduino Uno R3/Mega (ATmega16U2), Leonardo/Micro, Uno R4 Minima/WiFi, Nano ESP32, ESP32-S2/S3/C3/C6 native USB, RP2040, Teensy | built into Windows 10/11 (USB CDC), nothing to install |
| CH340 / CH341 / CH9102 (most clones, many ESP32/ESP8266 boards) | Usually installed by Windows Update. Otherwise use WCH's CH341SER driver from wch-ic.com |
| CP2102 / CP2104 (NodeMCU, many ESP32 DevKits) | Silicon Labs "CP210x Universal Windows Driver" |
| FTDI FT232R (older Arduinos, USB-serial adapters) | FTDI VCP driver (usually from Windows Update) |

**Uno R4 WiFi / Minima:** if the board appears as an *Unknown device* or under
*Universal Serial Bus devices* instead of *Ports*, install the **Arduino UNO
R4 Boards** core once with arduino-cli. It ships the signed driver files. In
bootloader mode (double-tap reset) the R4 uses a separate DFU/WinUSB
interface. arduino-cli handles it, so don't replace it with Zadig.

**Clone boards with "fake" chips:** some counterfeit CH340/FTDI chips stop
working with the newest vendor drivers. If a board appears with a yellow ⚠ in
Device Manager, roll back to an older driver.

### Terminal

Use **Windows Terminal**. It supports truecolor and Unicode Braille (the
plotter) and passes most `Ctrl` chords through. In the legacy console host,
pick the *Terminal Native* or *High Contrast Mono* theme. Some Windows Terminal
key bindings (`Ctrl+Tab`, `Ctrl+Shift+P`, ...) are taken by the terminal itself.
See [KEYBINDINGS.md](KEYBINDINGS.md).

---

## macOS (Apple Silicon and Intel)

### Tools

```sh
xcode-select --install        # clang, clangd, make (Command Line Tools)
brew install arduino-cli
brew install llvm             # optional: newer clangd, clang-format and clang-tidy
brew install cppcheck         # optional
```

Apple's Command Line Tools include `clang` and `clangd` but not
`clang-format` or `clang-tidy`. lowlvl-cli finds Homebrew LLVM in
`/opt/homebrew/opt/llvm/bin` (Apple Silicon) or `/usr/local/opt/llvm/bin`
(Intel) without changing your PATH.

### Serial ports

Boards appear as two device files. **Use `/dev/cu.*`** (for example
`/dev/cu.usbmodem1101` or `/dev/cu.usbserial-110`), not `/dev/tty.*`.
lowlvl-cli lists only the `cu.` devices. No group membership is needed.

| Chip / board | Driver |
|---|---|
| Native USB boards (Uno R4, Leonardo, ESP32-S3/C3, RP2040, Teensy, ATmega16U2) | built-in |
| CH340 / CH9102 | built into macOS 11+ (`/dev/cu.wchusbserial*` or `/dev/cu.usbserial-*`). Remove old WCH kernel extensions if ports appear twice |
| CP210x | built into macOS 11+ via DriverKit. For older systems, use Silicon Labs' VCP driver |
| FTDI | built-in (`AppleUSBFTDI`) |

If a board doesn't appear, try a different cable (many are charge-only), then
check *System Information → USB*.

### Terminal

Terminal.app supports only 256 colors: themes are downsampled automatically.
iTerm2, WezTerm, kitty, Ghostty and Alacritty support truecolor. To use `Alt`
shortcuts, set the Option key to act as Meta/Esc+ (see
[KEYBINDINGS.md](KEYBINDINGS.md)).

---

## Linux

### Serial permissions (all distros)

Serial devices (`/dev/ttyACM0`, `/dev/ttyUSB0`) belong to a group. Join it
**once**, then log out and back in. lowlvl-cli never asks for root.

| Distro | Group | Command |
|---|---|---|
| Arch, CachyOS, Manjaro | `uucp` | `sudo usermod -aG uucp "$USER"` |
| Fedora, RHEL | `dialout` | `sudo usermod -aG dialout "$USER"` |
| Ubuntu, Debian, Mint, Raspberry Pi OS | `dialout` | `sudo usermod -aG dialout "$USER"` |

Check with `id -nG`. The Doctor also shows it.

### Optional udev rules

[`scripts/60-lowlvl-arduino.rules`](../scripts/60-lowlvl-arduino.rules) (also
in each Linux release archive) does two things:

- tags common boards, USB bootloaders and debug probes (ST-Link, Atmel-ICE,
  J-Link, CMSIS-DAP, RP2040 BOOTSEL, Teensy HalfKay) with `uaccess`, so the
  logged-in user can use them without joining a group;
- tells **ModemManager** to ignore them. Otherwise it probes new serial devices
  for ~10 seconds, which breaks uploads and swallows the board's first output.

```sh
sudo install -m 644 60-lowlvl-arduino.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Then unplug and replug the board. The AUR and RPM packages install the rules
for you.

### Arch Linux / CachyOS

```sh
sudo pacman -S arduino-cli clang base-devel     # clang includes clangd and clang-format
sudo pacman -S cppcheck                          # optional
sudo usermod -aG uucp "$USER"
```

If you don't use a modem, you can also disable ModemManager instead of using
the udev rules: `sudo systemctl disable --now ModemManager`.

### Fedora

```sh
sudo dnf install clang clang-tools-extra gcc gcc-c++   # clangd and clang-format are in clang-tools-extra
sudo dnf install cppcheck                              # optional
sudo usermod -aG dialout "$USER"
```

arduino-cli isn't packaged in Fedora. Install it without root:

```sh
curl -fsSL https://raw.githubusercontent.com/arduino/arduino-cli/master/install.sh | BINDIR="$HOME/.local/bin" sh
```

### Ubuntu / Debian / Raspberry Pi OS

```sh
sudo apt install build-essential clang clangd clang-format clang-tidy
sudo apt install cppcheck                       # optional
sudo usermod -aG dialout "$USER"
sudo apt remove brltty                          # see below
```

Install arduino-cli with the same no-root script as on Fedora.

**brltty** (a braille display daemon, installed by default on Ubuntu desktop)
claims CH340/CH341 adapters, so `/dev/ttyUSB0` appears for a second and then
disappears. Remove it if you don't use a braille display. The Doctor detects
this.

### Raspberry Pi / low-memory boards

Use the `aarch64-unknown-linux-musl` build on 64-bit Raspberry Pi OS. For
32-bit Raspberry Pi OS, build from source on the Pi (`cargo install`). Building
with arduino-cli is the slow part on a Pi, not lowlvl-cli. For ESP32 builds on
a 1–2 GB Pi, add swap.

---

## Embedded toolchains

You don't install board compilers yourself. arduino-cli downloads them with
each core (`avr-gcc`, `arm-none-eabi-gcc`, `xtensa-esp-elf-gcc`,
`riscv32-esp-elf-gcc`, ...). The Memory Inspector and the ESP exception decoder
use that core's own `size`, `nm` and `addr2line`. If they can't find them, they
fall back to `llvm-size`, `llvm-nm` and `llvm-addr2line` from LLVM.

## PlatformIO

To build a PlatformIO project with your own `pio`, install
[PlatformIO Core](https://docs.platformio.org/en/latest/core/installation/index.html)
and make sure `pio` is on PATH (or set `tools.pio`). See
[PLATFORMIO_MIGRATION.md](PLATFORMIO_MIGRATION.md).
