---
title: Environment Doctor & Troubleshooting
nav: Doctor & Troubleshooting
description: Check your whole setup with one command, read its report, and fix the most common problems.
---
![Doctor finds installers on PATH and in standard tool folders. Enter installs a dependency. D removes tracked files and keeps files needed by other tools.](screenshots/doctor.svg)

## Run the Doctor

```sh
lowlvl-cli --doctor
```

Or from inside the app: Home → Quick Actions → **Environment Doctor**. The report checks your compilers, board tools, drivers, permissions and settings, and for anything that's wrong it prints the fix **for your system** on the next line.

In the interactive view, use **↑ / ↓** or **j / k** to select a dependency. **Enter** runs a supported install or repair plan after showing the exact command; **D / Delete** offers removal only for files recorded in `config/installed-manifest.toml`. Shared files trigger an additional confirmation, and `config/`, `themes/` and `sketches/` are protected. Tools not owned by lowlvl-cli are shown as **System Managed** rather than removed. Linux package plans never prompt for a password or run an interactive `sudo`.

```output title="A healthy setup"
lowlvl-cli 0.3.2 environment doctor (aarch64-apple-darwin, macOS)

[ OK ] Config file          ~/Developer/lowlvl-cli/config/config.toml — loaded
[ OK ] Themes               9 available, active: Lowlvl Dark
[ OK ] Terminal             Ghostty, truecolor
[ OK ] arduino-cli          1.6.1 (~/Developer/lowlvl-cli/bin/arduino-cli)
[ OK ] clang                Apple clang version 17.0.0
[ OK ] clangd               Apple clangd version 17.0.0
[ OK ] clang-format         23.1.8 (~/Developer/lowlvl-cli/bin/clang-format)
[ OK ] clang-tidy           23.1.7 (~/Developer/lowlvl-cli/bin/clang-tidy)
[ OK ] arduino-fwuploader   2.4.1 (~/Developer/lowlvl-cli/bin/arduino-fwuploader)
[INFO] cppcheck             not found — Static Code Check (alternative)
[ OK ] Arduino cores        arduino:avr, esp32:esp32
[ OK ] Serial ports         /dev/cu.usbmodem1101

10 ok, 0 warnings, 0 failures
```

### Reading the report

| Mark | Means | Do you need to act? |
|---|---|---|
| `[ OK ]` | works | no |
| `[INFO]` | optional, or just for your information | only if you want that feature |
| `[WARN]` | works, but something you'll probably want is missing or misconfigured | soon |
| `[FAIL]` | a core feature won't work | yes; follow the `↳` line |

The line starting with `↳` under a problem is the fix. On a Developer-folder install, missing required tools say *re-run the installer*: it adds only what's missing and keeps everything else.

### What it checks

| Area | Checks |
|---|---|
| Setup | the settings file, themes, and what your terminal supports (colors, keys) |
| Board tools | arduino-cli, arduino-fwuploader, installed board cores and their compilers |
| C/C++ tools | clang / gcc, clangd, clang-format, clang-tidy, cppcheck, gdb, PlatformIO (`pio`) |
| Serial | connected ports; on Linux also your serial-port group, the udev rules, ModemManager and brltty |
| Windows | Visual Studio Build Tools, if present (informational) |

### In scripts and CI

`lowlvl-cli --doctor --json` prints the same report as JSON. The exit code is `1` if anything **failed**, and `0` otherwise (warnings alone don't fail), so you can use it in setup scripts.

## Common problems

### Installing and starting

**`lowlvl-cli: command not found` right after installing**
: The installer added it to your PATH for **new** terminals. Open a new terminal window. If it still isn't found, run `~/Developer/lowlvl-cli/bin/lowlvl-cli` (or your chosen folder) directly, and check that your shell's startup file has the `# >>> lowlvl-cli >>>` block.

**macOS says the app "cannot be opened"**
: Only happens when the archive was downloaded with a browser. Run `xattr -d com.apple.quarantine ./lowlvl-cli` after checking the download. See [Step-by-Step Install](wiki:installation/install#manual-install).

**Windows: "running scripts is disabled"**
: Use the one-line command (`irm … | iex`), which doesn't need script permission, or run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` once.

### Boards and uploading

**"Permission denied" opening the port (Linux)**
: Log out and back in once after installing, so the new serial-port group applies. Check with `id -nG`. Details: [Boards & USB Drivers](wiki:hardware/boards-drivers#getting-the-port-to-show-up).

**No port appears**
: Try another USB cable (many only charge) and a port without a hub. On Windows, look for a ⚠ in Device Manager. See [Boards & USB Drivers](wiki:hardware/boards-drivers).

**"Port is busy" / "Access is denied"**
: Another program has the port open: the Arduino IDE, a 3D-printer slicer, another terminal or a second lowlvl-cli. Close it. Inside lowlvl-cli, uploads release the monitor's port automatically.

**"Platform not installed" / unknown board**
: Install the core in the Boards Manager ([[Alt+B]]), then run **Reload Board Data** from the Command Palette.

**`fatal error: Foo.h: No such file or directory`**
: The library isn't installed. Open the Library Manager ([[Alt+I]]), search for it and press [[Enter]].

**Upload works, but the board doesn't seem to run (ESP32-S3, RP2040)**
: Some boards need a reset after upload, or to leave bootloader mode. Press the board's **RESET** button once.

### The editor

**No live errors or completion while typing**
: clangd is missing (run the Doctor), or this is an `.ino` sketch that hasn't been verified yet: press [[Ctrl+R]] once. See [C/C++ SDK & Error Warnings](wiki:using/sdk-errors#live-errors-while-you-type).

**Auto Format does nothing**
: clang-format is missing. Re-run the installer, which adds it.

### Keys and display

**[[Ctrl+1]], [[Ctrl+Tab]] or [[Ctrl+Shift+M]] do nothing**
: Your terminal doesn't send these chords. Use the second key shown on the Home screen ([[Alt+1]], [[F6]], [[Alt+M]]), or see [Keybindings](wiki:using/keybindings) for your terminal.

**[[⌘+Q]] or [[⌘+W]] closes the terminal (macOS)**
: Your terminal uses those keys itself. Use [[Ctrl+Q]] / [[Ctrl+W]], or unbind them in the terminal: [Keybindings → Cmd](wiki:using/keybindings#macos-and-the-cmd-key).

**[[Alt]] shortcuts type symbols like `¡` (macOS)**
: Set the Option key to act as Meta in your terminal's settings: [Keybindings](wiki:using/keybindings#your-system).

**Boxes, arrows or plotter dots show as `?` or squares**
: Use a font with box-drawing and Braille characters: Cascadia Mono, JetBrains Mono, Iosevka, DejaVu Sans Mono or any Nerd Font.

**Colors look wrong**
: Force the color level with `LOWLVL_COLORS=256` (or `16`, `truecolor`), or switch to the **Terminal Native** theme.

**The terminal looks broken after lowlvl-cli exits**
: That shouldn't happen: the terminal is restored even after a crash. Run `reset` (macOS/Linux) or open a new tab, and please report it with the crash report from the `logs/` folder.

## Still stuck?

1. Run `lowlvl-cli --doctor` and copy the output.
2. Note your system, terminal and board.
3. Open an issue on [GitHub](https://github.com/manuelrdev/lowlvl-cli/issues) with both. Crash reports from `logs/` help a lot.
