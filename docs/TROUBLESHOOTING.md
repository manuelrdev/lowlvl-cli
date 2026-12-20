# Troubleshooting

Start with `lowlvl-cli --doctor`. It catches most of the problems below and
prints the fix for your OS.

## Uploading and serial ports

**"Permission denied" opening `/dev/ttyACM0` / `/dev/ttyUSB0` (Linux)**
: Join the serial group and log in again: `sudo usermod -aG dialout "$USER"`
  (`uucp` on Arch/CachyOS). Or install the udev rules, see
  [DRIVERS.md](DRIVERS.md#linux).

**The port appears for a second, then disappears (Ubuntu, CH340 boards)**
: `brltty` grabs the adapter. Run `sudo apt remove brltty`.

**Upload fails right after plugging in; the first serial lines are missing (Linux)**
: ModemManager is probing the board. Install `60-lowlvl-arduino.rules` or run
  `sudo systemctl disable --now ModemManager`.

**"port is busy" / "Access is denied" (Windows `COM3`)**
: Another program has the port open: the Arduino IDE, a slicer, Cura, a
  second lowlvl-cli, or a serial terminal. Close it. Inside lowlvl-cli, uploads
  release the monitor's port automatically.

**No port at all**
: Try another USB cable (many are charge-only) and another USB port without a
  hub. On Windows, look in Device Manager → *Ports (COM & LPT)* for a yellow ⚠
  (driver missing, see [DRIVERS.md](DRIVERS.md#usb-serial-drivers)). On macOS,
  only `/dev/cu.*` devices are listed: that's intentional.

**The monitor doesn't reconnect after an upload**
: lowlvl-cli waits up to 12 seconds for the board to come back. It matches the
  same port name, or the same USB vendor/product and serial number if the board
  re-enumerates under a new name (common with native-USB ESP32-S3, RP2040 and
  Leonardo). If the board takes longer (a manual BOOT/RESET dance), press
  `Ctrl+K` in the monitor to reconnect.

**Garbage characters in the Serial Monitor**
: The baud rate doesn't match `Serial.begin(...)`. Press `F3` and pick the
  right one. To make it permanent, set `monitor_baud` in `lowlvl.toml` or
  `serial.default_baud` in `config.toml`.

**ESP32 crash backtrace isn't decoded**
: The decoder needs the ELF from your **latest build** of the same sketch, and
  the core's `addr2line`. Verify (`Ctrl+R`) first, then reproduce the crash. It's
  on by default for `esp32:`/`esp8266:` boards; elsewhere add
  `esp_exception_decoder` to `monitor_filters`.

**"⚠ N bytes dropped" in the monitor header**
: The board sends faster than the terminal can draw (for example 2 Mbaud with no
  delays). The reader keeps going and counts what it had to drop. Lower the baud
  rate or print less often. Turning off `colorize` and `time` helps a little.

## Building

**"arduino-cli not found"**
: Install it (see [DRIVERS.md](DRIVERS.md)) or set `tools.arduino_cli` to its
  absolute path in `config.toml`.

**"platform not installed" / unknown FQBN**
: Open the Boards Manager (`Ctrl+Shift+B` / `Alt+B`) and install the core (★
  presets for common boards), then **Reload Board Data** from the palette.

**Library not found (`fatal error: Foo.h: No such file or directory`)**
: Install it from the Library Manager (`Ctrl+Shift+I` / `Alt+I`). Libraries
  listed in `lowlvl.toml` aren't installed automatically yet.

**No live errors or completion while typing**
: clangd is missing or `diagnostics.lsp = "off"`. Errors still appear after
  every Verify, parsed from compiler output. For `.ino` sketches, clangd only
  gets the right core headers after **one successful Verify**: that build
  writes the compile database lowlvl-cli passes to clangd.

**Auto Format does nothing**
: Install clang-format (`brew install clang-format`, `apt install
  clang-format`, LLVM on Windows). Put a `.clang-format` file in the project to
  choose the style.

**Host project: "no compiler found" (Windows)**
: Install LLVM (`winget install LLVM.LLVM`), MSYS2 gcc or zig. MSVC alone isn't
  enough yet. See [DRIVERS.md](DRIVERS.md#windows-1011-powershell--windows-terminal).

## Keyboard and display

**`Ctrl+1`..`Ctrl+9`, `Ctrl+Tab` or `Ctrl+Shift+…` do nothing**
: Your terminal doesn't send them. Use the fallbacks (`Alt+1..9`, `F6`, `Alt+M`,
  ...) shown on the Home screen, or remap them. See
  [KEYBINDINGS.md](KEYBINDINGS.md). In Windows Terminal, some chords are
  reserved by the terminal itself.

**`Alt` shortcuts type special characters (macOS)**
: Make Option act as Meta: Terminal.app → *Profiles → Keyboard → Use Option as
  Meta key*; iTerm2 → *Profiles → Keys → Left Option key: Esc+*.

**Boxes, Braille or arrows show as `?` or squares**
: Use a font with Unicode box-drawing and Braille glyphs (Cascadia Mono, JetBrains
  Mono, Iosevka, DejaVu Sans Mono, any Nerd Font). On Linux virtual consoles
  (no X/Wayland), the plotter's Braille can't be drawn.

**Colors look wrong or washed out**
: Your terminal probably supports fewer colors than detected, or more. Force
  the depth with `LOWLVL_COLORS=256` (or `16` / `truecolor`), or pick *Terminal
  Native*, which always uses your terminal's own palette.

**The terminal is broken after lowlvl-cli exited**
: That shouldn't happen: lowlvl-cli restores the terminal even after a panic. If
  it does, run `reset` (macOS/Linux) or open a new tab. Keep raw logs private.
  Use `lowlvl-cli --bug-report` and inspect the resulting file before sharing.

## Updates

**"self-update is disabled" / "no release repository configured"**
: This build was made from source without release keys. Update with the same
  method you used to install it.

**"SIGNATURE CHECK FAILED"**
: The downloaded `checksums.txt` wasn't signed by the release key compiled into
  your binary. Nothing was changed. Don't work around it: download the release
  manually from GitHub, check it as described in
  [INSTALL.md](INSTALL.md#verifying-a-download), and report the problem.

**Windows: "lowlvl-cli.exe is in use"**
: The updater renames the running executable aside, so updating while it runs
  works. The leftover `.lowlvl-cli.exe.old` is deleted on the next start.

---

## FAQ

**Does it replace the Arduino IDE?**
For everyday edit, verify, upload and monitor work, yes. It uses the same
arduino-cli engine as the Arduino IDE 2, so boards, cores, libraries and
sketches are fully compatible. Both can be used on the same sketchbook.

**Does it work over SSH, on a Raspberry Pi, or in WSL?**
Over SSH and on a Raspberry Pi, yes. Upload from the machine the board is
plugged into. In WSL 2, USB devices must be attached with
[usbipd-win](https://github.com/dorssel/usbipd-win) first. Running the
Windows build directly in Windows Terminal is simpler.

**Do I need PlatformIO?**
No. lowlvl-cli reads `platformio.ini` itself and can translate it. You only need
`pio` installed to build environments that use non-Arduino frameworks, or if
you choose to keep using PlatformIO.

**Why is clangd optional?**
Compiler output is always parsed into structured diagnostics, so you get
errors in the editor without clangd. clangd adds live checking while you type,
completion, hover and go-to-definition.

**Does lowlvl-cli send telemetry?**
No. Check for CLI updates manually. Board checks use your saved **Board update** preference. Use `--offline` to skip both. External tools such as arduino-cli can
download files when you use package managers.

### Board update failures

Check the port on Home. Close other serial monitors and IDEs before retrying. The updater releases its own monitor, but another process can still hold the port.

| Symptom | Next step |
| --- | --- |
| Apple Silicon reports `bad CPU type in executable` | An Intel-only helper such as `bossac` needs Rosetta 2. Choose **R** only if you agree to Apple’s license. The updater verifies translation and retries the interrupted step. Choose **Esc** to cancel. |
| Rosetta installation failed | Check connectivity and device management restrictions. If authorized and you accept the license, run `/usr/sbin/softwareupdate --install-rosetta --agree-to-license`. Verify with `arch -x86_64 /usr/bin/true` before retrying. |
| Windows reports `Access is denied` | Close other owners of the COM port. Check the current port number and USB driver in Device Manager after reconnecting. |
| Linux reports `Permission denied` | Check the device owner with `ls -l /dev/ttyACM0` using your port. Check `id -nG` for the required group, commonly `dialout` or `uucp`. Check the board vendor’s udev rules and sign in again after group changes. |

![Rosetta installation and retry options](assets/rosetta.png)

Choose **Open Log** on failure. Start with **Bug Report Summary** and review the command, local paths, identifiers and raw output before sharing. Logs stay under `<LOWLVL_HOME>/logs/board-updates/<brand>/<board>-<YYYYMMDD-HHMMSS>-error.log`. See the [reference](REFERENCE.md#board-update-logs) for details.

**The board update prompt says the firmware version is "unknown".**
Reading the Wi-Fi/BLE module's firmware version requires uploading a checker
sketch, which would replace your sketch, so lowlvl-cli never does that just to
check. It remembers the version it last flashed; until then it shows "unknown".
Choose **No** if your board is already up to date.

**No board update checks happen.**
They need arduino-cli (and, for module firmware, arduino-fwuploader) to be
found by the Doctor, a USB board that arduino-cli or the built-in USB table
recognizes (boards behind CH340/CP210x bridges are recognized only through the
open project's board setting). Enable **Board update** in Preferences → Environment & Packages
or choose **Check for update** to bypass the interval. Background errors
go to `lowlvl-cli.log` in the logs folder.

**Why is the license Apache-2.0 when arduino-cli is GPL-3.0?**
lowlvl-cli never includes or links arduino-cli's code. It runs the separate
`arduino-cli` program that you installed, and talks to it through command-line
arguments and JSON output. See [NOTICE](../NOTICE) and
[THIRD_PARTY_LICENSES.md](../THIRD_PARTY_LICENSES.md).

**Is it safe to flash my board with it?**
lowlvl-cli calls the same upload tools as the Arduino IDE, through arduino-cli.
As with any tool, burning bootloaders and changing fuses can brick a chip if
the settings are wrong. lowlvl-cli is provided **"AS IS", without warranty**
(see the [disclaimer](../README.md#license-disclaimer-and-acceptable-use)).
