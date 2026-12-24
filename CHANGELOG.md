# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/). The release workflow publishes the
section matching the tag as the GitHub release notes.

## [Unreleased]

## [1.6.1] - 2026-12-23

### Fixed

- Debugging with LLDB no longer ends at random on Step Over, Step Into, Step Out or Continue. `lldb-dap` could crash when the panel still asked for registers or variables while the program was already running again. lowlvl-cli now asks only while the program is paused.
- When several threads stop together, the debugger stays with the thread that you are stepping. It used to jump to the last one.
- If the debugger itself fails, the output now says so. On Windows it also names a missing DLL, which is usually Python's.

## [1.6.0] - 2026-12-23

### Added

- **Learning Roadmap: eight breadboard builds, 109 exercises in total.** You get a schematic, a kit and an empty breadboard in Levels 1, 2, 5, 6 and 7, and in the last three you also write the firmware that runs in your circuit. Every layout that is electrically right passes. The checker looks for danger first, then shows expected and measured values and names likely causes such as a reversed LED, a missing ground or a floating input. If you had already finished a level, its new builds have to be passed before the next level opens again. Your earlier results stay.
- The wiki shows a schematic, a parts list, a checklist before power-on and quick fault finding for each build.

## [1.5.1] - 2026-12-23

### Added

- **Learning Roadmap: 32 new exercises, 101 in total.** Many start with an empty desk or a failed device instead of a finished circuit: bench labs, blank-desk designs, fault finding, C and C++ drivers, and a capstone at the end of every level. If you had already finished a level, its new exercises have to be passed before the next level opens again. Your earlier results stay.
- **How an Engineer Thinks:** a new wiki guide from requirements and power budget to pins, protection, circuit board, first power-on and firmware layers, with a pin table for ATmega328P, ESP32, ESP32-S3, ESP32-C6 and STM32F411.
- Level 1 explains every dial position, button and socket of a multimeter, and measures resistance, current and capacitance step by step. Level 2 does the same for the oscilloscope. Both show the real board and lowlvl-sim side by side.
- The Circuit Simulator guide shows how to measure branch currents, resistance and time constants, in all eight languages.

### Fixed

- A new FreeRTOS or Zephyr project no longer opens with false errors such as *FreeRTOS.h file not found*. The editor waits for the first build, then reads the settings that the build has written. CMake projects also pick them up after the first build, without reopening.
- Windows: the FreeRTOS simulator project no longer asks for an output buffer that Windows does not allow.
- Windows: C++ files build again when Visual Studio is newer than the installed Clang.
- Homebrew: the formula installs the current version again. Its checksums were placeholders.

## [1.5.0] - 2026-12-23

### Added

- **Learning Roadmap:** ten levels from Ohm's law to your own firmware, with a wiki page for each level. The new `lowlvl` program (`crates/lowlvl-learn`) creates exercise files, checks answers and opens the next level. All ten levels are complete with 69 exercises: electricity and the multimeter, oscilloscopes and datasheets, binary and C, pointers and memory, Arduino, bare-metal programming, serial buses and sensor drivers, RISC-V assembly, startup code and scheduling, and a thermostat firmware as the final project. The lesson and exercise texts use the CC BY-NC-SA 4.0 license.
- The installers can add `lowlvl`: `--with-learn` on macOS and Linux, `-WithLearn` on Windows, or the add-ons menu. Each release has a `lowlvl-learn` archive for all platforms.
- `lowlvl open` shows the circuit of an exercise in lowlvl-sim, also when the simulator is installed as a macOS app.
- lowlvl-sim: SPI devices, the ATmega328P watchdog timer and an RV32I processor core in the simulation engine. They are available to the exercise checker, not in the simulator window yet.
- `lowlvl-sim --render picture.png circuit.lsim` draws a saved circuit without opening a window.
- Website: the wiki's Auto/Dark/Light choice is now in the website header too, and both share it.
- **Guided Learning:** 21 lessons of 5 to 10 minutes in the wiki, from the first blink to an RTOS. In each one you predict, run, investigate, change and build. A lesson can be done in the browser, in lowlvl-sim, on a board or in the terminal, as it says at the top. It has quizzes, three hints, a checklist and a circuit to download where one is useful. Progress stays in your browser; you can export, import and reset it. The lesson texts are in English, everything around them in all eight languages.
- **`lowlvl-cli learn`:** the same lessons in the terminal, without a network connection. `learn start 1.1` creates a folder with the sketch, `lowlvl.toml` and the circuit, `learn check` builds your sketch and tests what the lesson asks for, `learn hint 2` helps, `learn reset` starts over. In the IDE, the `F1` palette has *Guided Learning*. The wiki can import the progress file.
- Wiki search shows if a result is a lesson, a how-to, a reference or a support page, and can filter by kind.
- Playground: links can open an example or a guided lab. Level 5 of the Learning Roadmap has three labs (Blink, Button, Analog input), and Guided Learning has twelve; the page shows the task, notices when the running sketch reaches the goal and leads back to the lesson. Progress stays in your browser.
- lowlvl-sim: `Ctrl+B` hides the right dock, and **View → Focus Canvas** (`F11` or `Ctrl+Shift+B`) leaves only the canvas and the control bar.
- lowlvl-sim warns about a button on an input that nothing pulls high or low.
- Six starter circuits for the guided lessons in `learn/circuits`, with notes on pins and resistor values.

### Changed

- lowlvl-sim: fault banners say what is wrong and how to fix it, for example *Burnt LED (82 mA > 30 mA max) — Add a 220 Ω–330 Ω resistor in series, then press Reset.*
- lowlvl-sim: the link button shows whether the link is off, waiting, linked (with the chip) or flashing, and opens the Bridge tab.
- lowlvl-sim: nets show `HIGH` or `LOW` beside their voltage, also when you point at a wire in the schematic, and scope traces carry their channel number.
- Website: each edition says what it is best for, the notes about checksums and system warnings are in one place, and the playground's demo buttons are grouped apart from the real controls.
- lowlvl-desktop: the RAM bar is full at 256 MB instead of 64 MB, so normal use no longer shows as red. Both editions now warn at 60% and turn red at 85%.
- In a narrow terminal, the tab bar keeps the name of the open window.
- Pressing `7` or `8` before its package is installed says how to get it. The command palette names every window, and the *No Board Connected* dialog also points to lowlvl-sim.
- `--doctor` gives a next step for every row that is not OK, and `--help` starts with examples to copy.
- Lowlvl Dark: line numbers and comments are lighter and easier to read. In light mode, the website and the wiki use a darker teal, with white text on solid buttons.

### Fixed

- The text of a selected row or tab is readable (4.5:1) in every true-color theme, also in custom ones.
- The titles of panels without focus no longer fade into their border.
- lowlvl-sim no longer calls Lowlvl Dark by the name of a theme that is not installed. It says so at startup, and the theme list marks such themes *not installed*.
- lowlvl-sim: small labels in Fritzing Classic Light, and the text of banners and buttons in all themes, are easier to read. The link button also fits the smallest window.
- Wiki on phones: the closed menu no longer casts a shadow on the page or takes keyboard focus. "Reduce motion" now also applies to the wiki's menus.
- Running or debugging a single C or C++ file works on a fresh install. The build failed because its output folder was never created.
- Playground: "Sensor → plotter" opens its own sketch again instead of `sensor.cpp`.
- The website shows its measured numbers and the playground its real theme from the first paint, also without JavaScript.
- Board logs and saved Plotter captures always get a readable UTC date in their file name. On Windows a slow PowerShell could leave a plain number instead.

## [1.4.2] - 2026-12-22

A fix release for the circuit simulator, **lowlvl-sim**. lowlvl-cli and lowlvl-desktop change only in how they find it.

### Fixed: the breadboard and its parts

- Moving a breadboard takes its parts, probes and wire bends along. Hold `Shift` to move the board alone.
- Parts can be resized: drag a corner of the selected part, press `+` or `-`, or type a *Size %* in the inspector. A plugged-in part keeps its leads in their holes.
- Clicking a small part on a breadboard selects the part instead of starting a wire from the hole beneath it.

### Changed: startup and examples

- lowlvl-sim starts with an empty, paused circuit and a quick-start card, instead of a running demo. *File → Open Last Circuit* reopens the previous one.
- An **Examples** menu, button and browser with six wired circuits that include their firmware: Blink, Servo Sweep, Pushbutton Toggle, DC Motor, Voltage Divider and I2C OLED. They open paused.

### Changed: schematic and PCB

- The schematic uses standard symbols, supply and ground flags, and probe tags. Wires run at right angles around the symbols, and labels do not overlap. Symbols can be dragged and rotated, and *Auto-Layout Schematic* starts over.
- The PCB tab shows a compact two-layer board with through-hole footprints, pads, silkscreen and routed 45° traces with vias. Breadboards, probes and notes stay off it. Footprints can be dragged and rotated, and the ratsnest, traces and layers switched on and off.

### Changed: oscilloscope and Logic Analyzer

- A real edge trigger, so PWM signals stand still: rising or falling edge, CH1–CH4, auto, single-shot or free-run, at half the signal's height or a fixed level.
- Both have controls for time per division (100 µs to 500 ms, or auto-fit), Single, Hold, Clear and simulation speed (0.05× to 1×).

### Fixed: CPU and memory

- Paused or idle, the window draws nothing and uses no CPU. It used to redraw all the time.
- Running Blink in High quality on an Apple Silicon Mac at 2720×1654 pixels takes 63% of one core instead of 123%, and 72 MB of memory instead of 145 MB. Legacy mode takes 54% and 64 MB.
- High quality is capped at 30 FPS, and readings are refreshed 18 times a second.

### Fixed: starting the other programs

- *Launch lowlvl-cli* and *Launch lowlvl-desktop* find programs installed in more places on macOS, Windows and Linux, including the login shell's `PATH`, and ask for the location once if they are nowhere. The answer is saved as `cli_path` or `desktop_path` in `sim.toml`.
- lowlvl-cli opens in Ghostty, iTerm2 or Terminal on macOS, Windows Terminal or a console on Windows, and the installed terminal on Linux.
- Messages wrap to the window's width instead of running off its right edge.

## [1.4.1] - 2026-12-22

### Fixed: macOS says the app "is damaged"

- The 1.4.0 **lowlvl-desktop** and **lowlvl-sim** apps carried a broken signature (Apple Silicon) or none (Intel). The whole `.app` is now signed as the last step, and the finished archive is unpacked and verified before it is published.
- `install.sh` can install both apps: `--with-desktop`, `--with-sim`, or the add-ons menu. It checks the SHA-256, removes the quarantine flag and verifies the signature.
- The apps are not notarized by Apple yet, so a **browser** download is still blocked the first time. Install with `install.sh`, or run `xattr -cr lowlvl-sim.app`. The release workflow signs with a Developer ID and notarizes once those secrets exist.

### Fixed: lists, tabs and shortcuts

- The selected row is clearly visible in every list and theme: a stronger fill, bold text and a `▸` marker. In the RTOS Manager the highlight was painted over, and in Tokyo Night, Solarized Light and Paper Light it was too faint to see.
- RTOS Manager: `←` and `→` always switch panels. On **Trace Timeline** they used to pan the trace, which did nothing while it was empty, so **Targets** could not be reached. Pan with `h`/`l` or `Shift+←/→`; zoom with `+`/`-` or the wheel.
- RTOS Manager: the panel tabs fit an 80-column terminal. Looking for SDKs and tools runs in the background and gives up after 10 seconds, so a slow disk or network folder no longer freezes the program.
- `Ctrl+Q`, the command palette and the shortcuts to other screens work on Libs & Pkgs, the RTOS Manager and Preferences, which used to ignore them.
- Long lists that did not scroll with the selection now do, such as tasks, trace lanes and stack frames.
- Preferences: `Esc` leaves after moving through the sidebar instead of stepping back through every category.
- Detecting compilers and creating the desktop icon no longer pause the interface.

### Fixed: lowlvl-sim

- Closing the window, opening another circuit or loading a template asks before discarding unsaved changes.
- Circuit solver: capacitors keep their charge when parts or wires change, motors and LEDs on a PWM pin see the averaged drive, and the stale currents of removed parts are cleared.
- ATmega328P: A6 and A7 can be read, the ADC's free-running mode works, and inputs and `analogRead` see a circuit solved up to that instant.
- Virtual HAL: `Serial` output keeps its order around other calls, `tone` stops after its duration, `pulseIn` returns 0 on a timeout, and `shiftOut`, `shiftIn` and `String::remove(i)` exist.
- MPU-6050 ranges and reset, resizing NeoPixel strips, inverted OLEDs, and I2C parts edited while the simulation runs.
- The servo's pulse range defaults to 544–2400 µs, as in the Arduino Servo library, and an LED's forward voltage follows its color unless you set one.
- The I2C, Stepper and Potentiometer templates route each wire in its own lane instead of on top of each other, and zoom-to-fit includes the wires.
- Adding or clicking a second board no longer moves the running firmware to it. *CLI link → use this board* in the inspector switches boards.
- Damaged or deeply nested `.fzpz`, `.hex` and project files are rejected with a message instead of stopping the program.
- Several lowlvl-cli windows can connect at once, and each gets the current state.

### Fixed: lowlvl-cli

- Serial Monitor: sending more text than the port can buffer no longer freezes or closes the connection, and closing never waits on a board that stopped reading.
- Plotter: a number in an unlabelled line (`tick 47`) gets its own trace instead of landing in the first labelled one, such as the simulator's CH1.
- Saving a file keeps its permissions and writes through symbolic links instead of replacing them.
- Help and About no longer crash in terminals under 10 rows, nor does panning an RTOS trace whose oldest events were dropped.
- The link to lowlvl-sim recovers when the simulator is restarted, and a leftover session file no longer causes repeated connection attempts.

## [1.4.0]

### lowlvl-sim: a circuit and microcontroller simulator

- New companion program **lowlvl-sim**, a separate download for macOS, Windows and Linux, drawn entirely on the CPU (winit, softbuffer, tiny-skia, resvg).
  - Five tabs: Breadboard, Schematic, PCB Layout, Code / lowlvl-cli Bridge and Logic Analyzer.
  - Menus: File, Edit, Part, View, Simulation, Tools, Window and Help, plus a control bar with Run, Pause, Reset, Zoom and Grid lists, the Probe tool and the link to lowlvl-cli.
  - A palette of 33 parts (Arduino, Seeed Studio, Adafruit, SparkFun, generic) drawn from detailed SVG artwork, with search, brand filters and three-column cards, plus an inspector, undo/redo, pan and zoom.
  - Wires route themselves at right angles with rounded corners; a click on a selected wire adds a bend. Pointing at a wire highlights its net with its voltage and current.
  - A movable, resizable oscilloscope overlay on the breadboard, the Probe tool (`P`), and yellow notes edited with a double-click.
- Circuit solver (Modified Nodal Analysis). It flags short circuits, pins carrying over 40 mA, overheated resistors and burned-out LEDs.
- A pure-Rust **ATmega328P** core runs the real compiled firmware for UNO R3, Nano and RedBoard: GPIO, Timers 0–2 and PWM, USART, the ADC, interrupts, I2C, SPI and EEPROM.
- ESP32-C6/S3, RP2040, nRF52840, UNO R4 and Mega sketches run against a virtual Arduino HAL, built with the computer's C++ compiler. Espressif QEMU is detected when installed.
- Imports Fritzing **`.fzpz`** parts and its own `.lowlvl-part.json`. SVGs cannot read local files or follow external links, and `.lsim` circuits embed the parts they use.
- Every lowlvl-cli theme plus **Fritzing Classic Light**, kept in sync with lowlvl-cli both ways.
- **High** (HiDPI, up to 60 FPS) and **Legacy** (1×, up to 30 FPS) modes. With no simulation running, nothing is redrawn until something changes. Measured on Apple Silicon at 2720×1654 pixels:

  | Mode | Frame rate | Footprint |
  |---|---|---|
  | High | about 52 FPS | 145 MB |
  | Legacy | about 29 FPS | 116 MB |

  `--stats` prints the figures on any machine; the status bar shows the frame rate, or *Idle (0% CPU)*.
- Eight starter templates (Blink, Servo Sweep, Button Toggle, Divider Probe, Motor H-Bridge, I2C sensors, Stepper, Potentiometer → Servo), and `--render` for headless PNG captures in CI.

### lowlvl-cli ↔ lowlvl-sim link

- lowlvl-sim publishes a private session file (`sim-session.json`, mode 0600) with a random token and a loopback port. lowlvl-cli connects automatically.
- Home → ENVIRONMENT STATUS shows the simulated board:
  - `Board : [SIM] Arduino UNO R3`
  - `Port : sim://127.0.0.1:<port> (Virtual USB)`
  - `Status : ● Connected to lowlvl-sim`
  - `Update : simulated board (virtual)`

  The status bar shows `[SIM]`, and the port picker lists the simulator first.
- **Ctrl+U** flashes the built `.hex` into the simulator, or for HAL boards sends the sketch folder. Simulated serial output reaches the Serial Monitor, typed input reaches the simulated board, and oscilloscope probes stream into the Braille Plotter.
- New ways to open the simulator: Home → Tools → **Circuit Simulator**, a `[Sim]` button in the Code Studio toolbar, and a *Circuit Simulator (lowlvl-sim)* command, which has no default key and can be bound under `[keys]` in `config.toml` as `tools.circuit_simulator`.
- The link listens on 127.0.0.1 only. A client must send the token within 5 s or it is dropped, and unauthenticated connections are capped.

### Also

- The Home tools panel has room for ten cards: Memory Inspector, RTOS Manager and Circuit Simulator now share a row, narrow cards use shorter labels, and card text keeps a cell of padding from the border.
- New Wiki guide: Circuit Simulator. The website gains a lowlvl-sim edition card, and the playground gains the simulator tile and `[Sim]` button in all eight languages.
- Releases include `lowlvl-sim` archives (a macOS `.app`, a Linux `.desktop` entry, and a Windows desktop-shortcut script), covered by `checksums.txt` and build attestations.

## [1.3.0]

### Three project modes: Arduino, C/C++ and RTOS

- Code Studio shows the project's mode as a clickable badge: `[Mode: Arduino]`, `[Mode: C++20 · CMake]`, `[Mode: Zephyr · xiao_esp32c6]`. Clicking it switches between Arduino, C / C++, RTOS (FreeRTOS, Zephyr, QNX, VxWorks) and Auto-detect.
- The mode is saved in `lowlvl.toml` (`[project] mode` and `rtos`), which keeps comments and order. Sketches and loose files, which have no `lowlvl.toml`, save it in `.lowlvl/mode`.
- Auto-detect reads the files: `CMakeLists.txt` → C/C++, `prj.conf`/`west.yml` → Zephyr, `FreeRTOSConfig.h` → FreeRTOS, `*.ino` → Arduino.
- ▶ Run and Debug are never disabled for C/C++ programs, CMake projects, cross builds, or simulator and QEMU targets. Serial and Plotter are dimmed only when there is no port.
- **New Project** (Home → New C/C++ or RTOS Project) offers an Arduino sketch, a C/C++ CMake project (C17, C23, C++17, C++20, C++23), a plain C/C++ folder, or an RTOS project for a board or simulator from the catalog, with My Boards first.

### Native C/C++ IDE

- `lowlvl-cli setup-cpp` and **Preferences → C/C++ Toolchain** detect clang/clang++, gcc/g++, MSVC, MinGW, cmake, ninja, make, lldb, lldb-dap, gdb, clangd and clang-format. Missing tools get one exact install command each, run only after [Y]:
  - macOS: `xcode-select --install`, then Homebrew.
  - Windows: winget (`LLVM.LLVM`, `Kitware.CMake`, `Ninja-build.Ninja`, `BrechtSanders.WinLibs.POSIX.UCRT`).
  - Linux: `sudo -n` apt-get, dnf, pacman or zypper, which never asks for a password.
- A portable CMake 4.5.2 + Ninja 1.13.2 download needs no admin rights. It is SHA-256 checked, size-capped, unpacked into `<LOWLVL_HOME>/toolchains/cpp/`, and the archives are deleted afterwards.
- Single files: ▶ Run on a `.c`/`.cpp` file builds `<LOWLVL_HOME>/cache/cpp-runs/<name>` with `-Wall -Wextra -g` and the toolbar's `-O` level, then runs it in the integrated terminal with input.
- CMake projects come with `CMakePresets.json` (debug, release, relwithdebinfo; Ninja when available), `CMAKE_EXPORT_COMPILE_COMMANDS` and a `.clangd` file. `[env] preset` and `target` choose the configuration and the executable.
- clangd starts on demand. clang-format also runs on Opt/Alt+Shift+F.
- **Integrated debugger** over LLDB (lldb-dap) on macOS and GDB/MI on Linux and Windows:
  - breakpoints with F9 or a gutter click (● marks a breakpoint, ▶ the line where execution stopped);
  - F5 Continue, F10 Step Over, F11 Step Into, Shift+F11 Step Out, Shift+F5 Stop, Opt/Alt+F5 to start;
  - Locals, Watch, Call Stack and Registers tabs beside the program's output.
  
  F5/F9/F10 keep their Arduino meanings in sketches. On macOS, lowlvl-cli explains the Developer Tools prompt.

### RTOS Manager

- New **5: Libs & Pkgs → 3: RTOS** section, also on Opt/Alt+Shift+R or Ctrl+Shift+O, Home → Tools, and Preferences. Panels: C/C++ Toolchain, Board Catalog, OS Setup, Kernel Config, Task Inspector, Trace Timeline, Targets.
- **FreeRTOS**: one-step install of FreeRTOS-Kernel V11.3.3, SHA-256 checked, into `<LOWLVL_HOME>/rtos/freertos/`. Templates:
  - POSIX/Win32 simulator (CMake, runs on this computer);
  - ESP32 (built-in FreeRTOS);
  - UNO R4 (`Arduino_FreeRTOS`);
  - STM32 (`STM32duino FreeRTOS`);
  - RP2040 (FreeRTOS SMP);
  - AVR (the community library).
- **Zephyr**: an isolated v4.5.1 `west` workspace with only your boards' HALs and Zephyr SDK 1.0.1 toolchains, plus `west build`, `west flash`, `native_sim` and QEMU. Board names are checked against Zephyr's source.
- **QNX SDP 8.0** and **VxWorks SDK**: setup wizards with the official download links and licence notes. Neither is ever redistributed. lowlvl-cli detects `~/qnx800`/`QNX_TARGET`/`qnxsdp-env.sh` and `wrsdk`/`vxsdk`/`WIND_SDK_HOME`, and generates CMake toolchains for `qcc` and `wr-cc` (RTP or DKM). ▶ Run prints the QEMU, SSH, pdebug and kernel-shell commands. The Linux host / WSL2 requirement is explained.
- **Board catalog**: 26 boards and simulators in `assets/catalog/rtos-boards.json`, searchable and filterable by RTOS and My Boards. It explains why QNX and VxWorks need an MMU. The Boards Manager shows each board's RTOS support.
- **Kernel Config** edits `FreeRTOSConfig.h` (range-checked; comments and CRLF kept), the CMake heap scheme, and Zephyr `prj.conf`. It also adds Devicetree overlay snippets.
- **Task Inspector**: name, state, priority, stack used / high-water mark (yellow above 75 %, red above 90 %) and CPU %. It reads `lowlvl:task` lines, `vTaskList()`, `vTaskGetRunTimeStats()` and Zephyr's thread analyzer from ▶ Run output and the Serial Monitor.
- **Trace Timeline**: a Gantt chart of running, blocked and ISR time per task, with hover details, zoom at the pointer and pan.
- **Targets**: USB, SWD/JTAG (probe-rs, OpenOCD, pyOCD), SSH (`user@host`) and QEMU/simulator, saved in `lowlvl.toml`.

### Also

- Home: the second Quick Action is **New C/C++ or RTOS Project**, and Tools gains **RTOS Manager**.
- Seven new Wiki guides: C/C++ IDE, RTOS overview, board catalog, FreeRTOS, Zephyr, QNX, VxWorks.
- The website playground has the mode badge and the `[3: RTOS]` catalog, in all eight languages.
- Toolchain detection also searches the Xcode Command Line Tools folder, `<LOWLVL_HOME>/toolchains/cpp`, and `C:\Program Files\CMake\bin`. Doctor knows openSUSE (zypper).

## [1.2.2]

### Plotter: zooming with the mouse no longer blanks the chart

- In Advanced mode, the chart, grid, axes, A/B cursors and stats line could vanish while zooming with the wheel or trackpad, leaving only the key row and the status bar. Channels that start later, or that are missing from some lines, are stored as empty (NaN) samples so all channels share one time axis. Zooming at the pointer can move the view into such a stretch, and when the first visible channel had no real sample in the zoomed range, the renderer stopped right after the key row.
- The chart is now always drawn. An empty range keeps the last Y scale and shows "No samples in zoomed range · [R / Double-Click] Reset Zoom" in the middle of the grid; the stats line shows dashes.
- Zoom is multiplicative and clamped: X 1×–40× in 1.15× wheel steps anchored at the pointer, Y (Shift + wheel) 0.25×–40×. The pointer column is clamped to the chart, a chart under 2 columns anchors at the middle, and pan is kept inside the history. Every frame first repairs any non-finite or out-of-range zoom, pan, gain, cursor or Y range.
- A fast trackpad flick applies at most four wheel steps per frame, so it zooms smoothly instead of jumping to 40× at once.
- Shift + wheel zooms Y in terminals that send it as horizontal scrolling (common on macOS) and in lowlvl-desktop, where macOS reports it as horizontal motion.
- lowlvl-desktop adds up small trackpad movements into wheel steps instead of dropping them, for both line-based (Windows, Linux wheels) and pixel-based (macOS, Wayland trackpads) scrolling.
- `R`, `Opt+R` / `Alt+R` and a double-click on the chart reset zoom, pan and Y gain and turn auto Y back on. The hover readout shows "—" for a channel with no value instead of "NaN".
- The website playground's plotter uses the same zoom steps, limits and per-frame pacing.

## [1.2.1]

### Board updates no longer fail with "could not be verified"

- The check after an update asked for two things that often fail even when the update worked: the board back on its exact original port within about 5 seconds, and the installed core version equal, as text, to the expected one. USB boards such as the UNO R4 WiFi and XIAO ESP32-S3/C6 re-enumerate after a flash, sometimes on another port, so the check failed. The flashed firmware version was only saved after that check passed, so the same update was offered and failed again on every attempt.
- Cores are now verified in arduino-cli's own list (`core list`, the installed version must be the target or newer, ids compared without case), never through the USB port. After a firmware flash the app waits up to 8 seconds for the board to come back, also on a new port with the same serial number; a slow board gets a note instead of a failure. The firmware version is saved as soon as the flash tool exits with code 0.
- Core updates run `arduino-cli cache clean` afterwards. `arduino-fwuploader` only runs for a module firmware update.
- A real failure shows its cause in the popup: the exit code and the last meaningful error line, next to the saved log. **[R] Retry** resumes at the failed step with a clean slate, and closing the popup clears the old error so it never shows up in a new attempt.

### Mouse hover

- Moving the mouse highlights the tab, button, card or list row under the pointer, in the terminal and in lowlvl-desktop: a light tint toward the theme's accent color, plus an underline on buttons. It is separate from the keyboard selection, which it never moves.
- Only the topmost popup reacts; nothing behind it lights up. Moving within one control or over empty space draws no new frame.
- lowlvl-desktop shows a hand pointer over clickable things, a text cursor over the editor and a resize cursor over the plotter's A/B cursors.

### Windows

- lowlvl-desktop.exe is a Windows GUI app: no console window opens behind it, and closing a console can no longer close the IDE.
- Background tools (arduino-cli, esptool, arduino-fwuploader, clangd, PowerShell probes, taskkill) start without a console window, so nothing flashes on screen during board detection, builds, uploads or updates.
- The release workflow can sign every Windows `.exe` with Azure Artifact Signing once the `AZURE_*` secrets are added in the repository settings. Until then the download card explains how to check `checksums.txt` and get past SmartScreen.

### Website

- The screenshot section shows four pictures in a 2×2 grid (one column on phones). Click a picture to see it at full size.

## [1.2.0]

### Mouse clicks: root cause fixed

- Clicks did nothing for anyone who first installed v0.3.x: that version saved `mouse_enabled = false` as its default, later versions changed the default but never migrated saved settings, and there was no switch to turn it back on. Mouse capture was never enabled, so clicks became terminal text selection. Config schema 2 turns the mouse back on once for those files.
- New **Preferences → Application → Mouse clicks** switch, an Environment Doctor "Mouse capture" check and `lowlvl-cli --debug-mouse`, which prints every mouse event the terminal sends for 30 seconds.
- Terminal setup order is now raw mode → alternate screen → mouse capture → flush. Capture is re-applied after resize, focus, suspend/resume and every job.
- New click tests for Home, the top tabs, Boards Manager, Library & Package Manager, Plotter and Preferences.

### My Boards

- The Boards Manager opens on **My Boards**: the boards you own, with their connection and core status, saved in `config/my-boards.toml`. Press **[A]** to browse every platform board, **[/]** to search any board, **[M]** to add one and **[D]** to remove one. Removing the last board that needs a core offers to uninstall that core.
- Plugging in a board identifies it and asks: *Detected <board>. Install required core (<platform>, ~X MB) and auto-clean installer cache? [Y] Yes / [N] No*. Only that core is installed, and the ESP32 chip pruner is offered afterwards.

### Storage & Cleanup

- `lowlvl-cli clean` and **Preferences → Application → Storage & Cleanup** (also **[C] Clean Storage** in the Boards Manager) show what uses disk space and remove what you select: installer archives, older core and tool versions, platforms none of My Boards use, ESP32 chip SDKs and compilers for chips you don't own, and build caches. Nothing is deleted before **[Y]**; `--dry-run` only reports. The Arduino IDE folder is only touched with `--arduino-ide`. Developer `target/` folders are reported, never deleted.
- Pruned ESP32 chip SDKs are remembered, and plugging in that chip later offers to restore them.
- `arduino-cli cache clean` runs after every core, library or package install.

### lowlvl-desktop (new)

- A second edition: the same IDE in its own native window on macOS, Windows and Linux, with no terminal needed. Rendering is CPU-only (winit + softbuffer + fontdue): no GPU, OpenGL, Vulkan, Metal or DirectX is used, only changed cells are repainted and nothing is drawn while idle.
- Native shortcuts (Cmd/Opt on macOS, Ctrl/Alt elsewhere, F1–F12), system clipboard, text and resize mouse cursors, font zoom with Cmd/Ctrl + = − 0, and the detached plotter in its own window. Builds and installs still run arduino-cli; tools that need a terminal (debuggers) ask you to use lowlvl-cli.

### Website

- **Choose Your Edition**, and a benchmark section that separates measured numbers from estimates.

## [1.1.0]

### Library & Package Manager

- Tab 5 is now **Libs & Pkgs**: one Library & Package Manager with a `[1: Libraries]` / `[2: Packages]` switcher (Tab, ←/→, 1/2 or a click). Home has a single Library & Pkg Mgr card.
- Library search covers the whole Arduino Library Registry (10,000+ libraries) from arduino-cli's cached index, with results as you type. 38 popular libraries are listed before you search.
- The Boards Manager search and the Packages list include a catalog of 41 third-party board platforms (Espressif, Seeed XIAO, RP2040/RP2350, STM32duino, Teensy, Adafruit, SparkFun, MCUdude, Spence Konde, Heltec, M5Stack, WCH CH32V and more).
- Browsing and searching never download anything. Every install asks first: **[Y] Yes, Install** or **[N] No, Cancel**, with the source, size and what it adds.
- A new Details pane shows badges, a wrapped description, author, category, version, architectures, dependencies, size, source URL and a usage box, with clickable actions.
- Four new optional packages: ESP32 Toolchain Helper, STM32 ST-Link / OpenOCD Pack, RP2040 Picotool Pack and Logic & Protocol Decoders (UART, I2C and SPI from logic-analyzer CSV).
- `lowlvl-cli --list-packages` and `--install-package ID` (asks before downloading).

### Input fixes

- macOS terminals that send Option symbols (`¡`, `™`, `∞`, `∑`, `π`…) instead of Alt, such as Ghostty without `macos-option-as-alt`, now trigger the matching Opt shortcuts. Letters that other keyboard layouts type (`ß`, `ø`, `å`…) stay text while you type. Turn it off with `macos_option_symbols = false`.
- Esc followed by a digit switches workspace tabs on any terminal.
- Windows: the memory/CPU meter no longer shares the console, which could switch mouse input off.
- External terminal launchers no longer read the IDE's keyboard input or draw over its screen.
- Mouse capture is switched on again after every build, upload or install job. Bare pointer motion no longer forces a redraw on every move.

### Updates and desktop

- After an update, a one-time **What's New** summary appears. It never repeats for the same version. Turn it off in Preferences → Application → Show update changelog on restart, or press [D] in the summary.
- Preferences → Application → **Create Desktop Icon**, `lowlvl-cli --install-desktop-icon` and an install-script option add a launcher: a `.app` on macOS (Ghostty, iTerm2 or Terminal), Desktop and Start Menu shortcuts on Windows (Windows Terminal) and a `.desktop` entry on Linux.

### Wiki

- New guides: STM32 & ARM Cortex-M programming, Learn embedded electronics, and the complete Arduino & embedded C/C++ language reference, in all eight languages.

## [1.0.0]

First public test release.

- Without a connected board, Serial, Plotter and Run are dimmed on the tab bar, in Code Studio and on Home. Opening one shows **No Board Connected** with [R] Rescan Ports, [B] Boards Manager and [Esc] Close. Verify still works offline, and local C/C++ programs still run and plot.
- The dirty marker in Code Studio tabs is separated from the file name (`test.c.ino ●`).
- Advanced plotter cursors: cyan A and amber B handles, crossing markers on every trace, Y ticks and a shaded Δt, 1/Δt and ΔY span. Opt/Alt+B moves cursor B in Advanced mode.
- The companion plotter (`--companion-plotter`) is fed by the IDE over a local connection, so uploads no longer interrupt it.
- Board connectivity updates are verified with the IDE still open.
- New beginner wiki: Introduction, Programming guide, Hardware essentials, a baud rate section in the Braille Plotter lab, and Updates & bug reports, in all eight languages.
- New GitHub issue forms for bug reports, board compatibility and feature requests.
- The website playground can unplug its virtual board to show the same dimmed tools and dialog.
- Removed the unused VHS demo script and the old v0.3 release notes from the README.

## [0.5.0]

- Serial Monitor and Plotter follow `Serial.begin()` from the sketch (Baud rate match: Auto), or keep a rate you pick (Manual). Changing the rate reopens the port cleanly.
- A banner warns when more than 35% of recent serial bytes are noise and offers Opt/Alt+B to switch to the likely rate.
- Serial lines are capped at 512 bytes, history at 2,000 lines, and redraws at about 30 FPS while streaming.
- The Plotter reads every Arduino Serial Plotter format (space, comma, tab and semicolon separated values, and `label:value` pairs) and shows the port, baud and mode in its header.
- Preferences → Braille Plotter gains Baud rate match and Plotter baud rate.
- Code Studio: Opt/Alt+1..9 switch tabs, Opt/Alt+W closes the active tab, and closing the last tab opens a blank sketch.
- Verify and Upload ask which tab to build when two or more are open.
- Opt/Alt+P splits the Plotter beside the code or opens it in a new terminal window (`--standalone-plotter`). Uploads pause and resume it.
- Built-in examples open clean and run from staged copies. Boards Manager lists installed platforms first; `/` searches the full index.
- XIAO-ESP32-C3, XIAO-ESP32-C6 and XIAO-ESP32-S3 auto-detection with an esptool probe, and one automatic rebuild after an esptool chip mismatch. Optional ESP32 development index.
- Labels use Opt on macOS and Alt on Windows and Linux.
- New guides: six starter projects, a Braille Plotter lab and an Arduino language reference, in all eight website languages.

## [0.4.0]

- Simplified Home and grouped editor, appearance, plotting, probe, package and application settings.
- Added split editing, clickable tabs, docked compiler output and firmware syntax highlighting.
- Added a Braille oscilloscope with grid, measurements, cursors, trigger and logic views.
- Added six optional Python tools with pinned downloads and local package discovery.
- Published five new wiki guides, translated navigation and fresh terminal captures.
- Made installer examples follow the deployment origin and project path.

## [0.3.5]

- Published maintainer benchmarks for macOS arm64, Windows x64 and Linux x64 with hardware details and measurement dates.
- Added predictable local benchmark folders, full output paths and support for piped runners.
- Expanded the website and wiki layout on wide screens and adjusted tablet navigation.
- Repainted Home tiles, separated empty gauge colors, spaced warning counts and tested key releases.

## [0.3.4]

### Added

- Local `--bench` measurements, native runners and reviewed benchmark imports.
- Local `--bug-report` diagnostics, an F1 support action and a voluntary issue form.
- Nested wiki navigation, platform guides, policy pages and OS-specific download comparisons in eight languages.

### Changed

- CLI update checks require user action. Website visitors no longer query third-party release APIs.

## [0.3.3]

### Changed

- Preview nine themes over your current screen and export custom colors without leaving the workspace.
- Plot live Arduino serial data or host C/C++ output. Return with Esc while the program keeps running.
- Move through Home tools by row and column. Esc retraces your steps without closing tabs.
- Choose bars, numbers or no CPU and RAM display. Process measurements stay local.

## [0.3.2]

### Changed

- Home puts Check / Install Update alongside sketches, themes and Doctor. Wide terminals show recent projects and tool cards beside the actions.
- Board updates, builds, uploads and package installs share a scrollable log with elapsed time, progress and a completion summary.
- Doctor resolves installer paths before launch and selects separate Homebrew packages for clang-format and clang-tidy.
- The updater reports download speed and verification before restart. The website and Wiki include five terminal captures.

## [0.3.1]

### Changed

- The website and every Wiki page now translate in place into Español,
  Português, Français, Deutsch, 日本語, 中文 and 한국어 from bundles shipped
  with the site: titles, headings, notes, tables and body text, with no
  external translation service. Code blocks, commands, paths, key names and the
  playground editor are never translated. The choice is remembered as
  `lowlvl_lang` and carried across website and Wiki links.
- The editor's undo history is bounded by size as well as by step count
  (64 MB of text across undo and redo), so repeated whole-file reformatting of a
  large file can no longer grow memory without limit. The newest step always
  stays undoable.

### Fixed

- The download card's "Detected / Selected" line now translates whichever
  operating system the visitor uses.
- Browser studio: the firmware-update demo, the ESP32 panic decoder and the
  download-fingerprint "copied" note no longer leave timers running when
  started again; keyboard window switching keeps focus in the terminal.
- Home: the robot's sentence wraps beside it instead of being cut off; Doctor
  status tags stay in one column whichever row is selected.
- `plotter.svg` shows the real Braille plotter output.

### Removed

- Installed tools (`bin/arduino-cli`, `bin/arduino-fwuploader`,
  `bin/lowlvl-cli`) that had been committed by mistake are gone from the
  repository history, and install folders are ignored. The unused
  `website/assets/favicon.svg` was deleted.

### Development

- CI runs the website and Wiki in headless Chromium (all 8 languages at `/`
  and `/lowlvl-cli/`, the playground's tabs, Verify, Inject Bug, Upload / Run,
  error styles and themes, with zero browser errors), checks that every
  translation bundle covers every string, and checks every local link, anchor
  and asset.
- New tests: serial ports are released when their last window closes, for an
  upload, when the board is unplugged and on quit; every window renders at any
  terminal size (down to 1×1) with non-UTF-8 serial input; Doctor removal never
  follows a symlink out of the Developer folder.

## [0.3.0]

### Added

- Interactive Environment Doctor with keyboard navigation, consent-gated
  package installation, streamed command output, and manifest-only removal of
  owned files. Linux package commands use non-interactive `sudo -n`; the Doctor
  never requests or collects a password. Shared files and dependencies are
  retained, and `config/`, `themes/` and `sketches/` are protected.
- A three-column Home hub for Quick Actions, Environment Status, Recent
  Projects, and Embedded / PlatformIO tools, with a responsive single-column
  layout on narrow terminals.
- A dedicated Wiki welcome page, shared header icons and theme selector,
  language menu that delegates page translation to Google Translate, per-page
  edit links, and scalable `LOWLVL-CLI` SVG branding.
- A README hero, platform download badges, keybinding table, refreshed
  screenshots, and measured startup / memory / binary-size observations.

### Changed

- macOS Auto Format now follows the `Cmd+T` primary keybinding.
- Idle TUI rendering is event-driven; the visible Serial Plotter is the only
  view that requests a periodic 20 FPS redraw.
- Successful self-updates now show a brief restart status and automatically
  relaunch the replacement binary with the original arguments (without
  repeating `--update`).
- Home status now includes the active theme and serial baud rate when relevant.

### Fixed

- Theme loading ignores hidden files and `index.toml` / `index.json` registry
  manifests rather than reporting them as malformed user themes.
- Doctor-owned-file removal rejects paths outside the portable install and
  never removes user configuration, themes, or sketches.

## [0.2.0]

### Added

- Automatic update check for lowlvl-cli: runs after the first frame, at most
  every 6 hours (ETag-cached, 4 s timeout, silent when offline). A newer release
  shows a `⬆` badge and a Home banner with **[U] Update Now**, **[S] Skip
  Version** and **[Esc] Later**; after a verified update lowlvl-cli offers to
  restart into the new version. New `--offline` flag and Preferences toggles.
- Board update checks on connect: newly plugged-in boards are identified
  (arduino-cli, or a USB VID:PID table for Arduino, Seeed XIAO, Espressif,
  RP2040/RP2350, STM32 and Teensy) and their core/SDK and, with
  arduino-fwuploader, Wi-Fi/BLE module firmware are compared with the latest
  versions. A prompt shows board, port, current → latest and safety notes:
  **Update Now** (releases the Serial Monitor, streams progress, reconnects),
  **Skip This Version** or **Remind Later**. Checks never flash or reset a board.
- Portable **Developer folder** layout (`bin/ config/ themes/ arduino-data/
  sketches/ logs/`), detected automatically; arduino-cli data, downloads and
  the sketchbook live inside it.
- Installers: `C:\Developer\lowlvl-cli` on Windows (asks before creating
  `C:\Developer`), `/Developer` or `~/Developer` on Linux and macOS (explains the
  read-only macOS root), `--yes` / `-Yes`, `--install-dir` / `-InstallDir`, and
  optional SHA-256-checked downloads of arduino-cli and arduino-fwuploader.
- Installers now set up everything required so `lowlvl-cli --doctor` is clean
  right after installing: arduino-cli, arduino-fwuploader, an arduino-cli
  config inside the Developer folder, and a C/C++ compiler with clangd,
  clang-format and clang-tidy (Apple Command Line Tools + LLVM builds on macOS,
  the package manager with consent on Linux, portable WinLibs GCC + LLVM on
  Windows). An optional add-ons menu offers cppcheck, gdb/OpenOCD, PlatformIO
  Core and starter board cores (`--all-optional`, `-AllOptional`). The
  installers write `LOWLVL_HOME` to your shell profiles / user environment and
  finish by running the doctor.
- A Developer-folder install copies your previous `config.toml` and themes on
  its first run, and finds tools in `<root>/tools/*/bin`.
- macOS: `Cmd` shortcuts (Cmd+1..9, Cmd+W, Cmd+Q, Cmd+S, Cmd+R, Cmd+U, …) in
  terminals that pass Cmd through; Ctrl and Alt keep working.
- Quitting (or SIGTERM/SIGHUP, or closing the terminal) stops every process
  lowlvl-cli started, including what those started (compilers, uploaders,
  programs run from the IDE); cancelling a job stops its whole process tree.
- New Home screen: an ASCII robot that shows what is going on, boxed menu
  sections, and System Status, Quick Keys and Recent Projects cards; one column
  below 90 columns.
- Website: an in-browser studio modelled on the app, with Home, Editor, Serial
  Monitor and Serial Plotter windows, every built-in theme, a real Verify
  linter shown in any of the four error styles (and an Inject Bug button), and
  Upload/Run on a virtual board driven by an Arduino C++ subset interpreter.
  Labelled demos show the ESP32 backtrace decoder and the board update prompt.
  A download card detects your OS and CPU and shows the archive's size and
  SHA-256; download sizes are compared with the Arduino IDE from both
  projects' live release data.
- Wiki at https://manuelrdev.github.io/lowlvl-cli/wiki/: 16 pages from getting
  started to security, with instant search (Ctrl/Cmd+K), OS tabs, light/dark
  mode and copyable commands. Built from `docs/wiki/` by
  `scripts/build-wiki.py`; CI checks it is up to date.

### Changed

- Close Window never touches Home and always returns to it.
- The doctor reports "no board cores yet" as information, and a fresh
  serial-group membership as "log in again" instead of a warning.
- `updates.check_on_start` is now `updates.auto_check_updates` and defaults to
  on (old configs still load).
- Home status lines wrap under their text instead of at the window edge;
  "no boards connected" and "no embedded toolchains yet" are shown as
  information, not warnings. arduino-cli's version is shown as `1.6.1`.
- Error banners use a shorter key hint in narrow windows instead of cutting it off;
  window tabs show full titles when they fit.
- The doctor shows paths in your home folder as `~/…` (so pasted reports don't
  include your user name), shortens Arduino tools' version lines to
  `arduino-cli 1.6.1`, and treats a missing arduino-fwuploader as a warning.
- Screenshots in `docs/assets` regenerated from a Developer-folder install
  (new: Preferences and the doctor).

### Fixed

- clang-tidy's version was shown as "LLVM (http://llvm.org/):"; version
  detection now uses the first line that contains a version number.

## [0.1.1]

### Fixed

- `lowlvl-cli --update` and **Check for Updates** failed with "HTTP 415
  Unsupported Media Type": the update check asked the GitHub API for raw
  bytes instead of JSON. **If you are on 0.1.0, update once by re-running the
  installer** (`curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh`,
  `irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex`, or your
  package manager); from 0.1.1 on, the built-in updater works.

## [0.1.0]

First public release.

### Added

- Terminal IDE with a pinned Home window and numbered windows 2–9
  (`Ctrl+1..9`, `Alt+1..9` fallbacks), command palette, and a remappable keymap.
- Rope-backed editor with C/C++/Arduino highlighting, find & replace, undo/redo,
  Auto Format (clang-format) and `$EDITOR` hand-off.
- Diagnostics parsed from GCC, Clang, MSVC, clang-tidy and arduino-cli output,
  shown as a banner, inline text, a toast or a problems drawer. Optional clangd
  for live diagnostics, completion, hover and go-to-definition, `.ino` sketches
  included.
- arduino-cli integration: verify, upload, upload using programmer, export
  binary, burn bootloader, board/port selection, board info, Boards Manager with
  presets, Library Manager, debugging hand-off.
- Host C/C++ projects (clang, gcc, zig), Static Code Check, Run Tests.
- `lowlvl.toml` multi-environment projects and a clean-room `platformio.ini`
  importer (`--import-pio`); PlatformIO projects can also be built with `pio`.
- Serial Monitor with smart filters (time, hexlify, colorize, nocontrol,
  log2file, ESP32/ESP8266 exception decoder), command history and logging.
- Braille Serial Plotter with up to 16 labelled series.
- Automatic serial port hand-off around uploads, including USB re-enumeration.
- Firmware Memory Inspector (sections, largest symbols, flash/RAM bars).
- Theme engine: Terminal Native plus 8 built-in themes, first-run live picker,
  Theme Creator, downloader for the community registry and HTTPS URLs.
- Environment Doctor (`--doctor`, `--doctor --json`).
- Self-updater verifying a minisign signature and SHA-256 (`--update`).
- Installers (`install.sh`, `install.ps1`), Homebrew formula, AUR and RPM
  packaging, udev rules, GitHub Pages website.

[Unreleased]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.6.1...HEAD
[1.6.1]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.6.0...v1.6.1
[1.6.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.5.1...v1.6.0
[1.5.1]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.4.2...v1.5.0
[1.4.2]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.4.1...v1.4.2
[1.4.1]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.2.2...v1.3.0
[1.2.2]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.2.1...v1.2.2
[1.2.1]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.2.0...v1.2.1
[1.2.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.5.0...v1.0.0
[0.5.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.3.5...v0.4.0
[0.3.5]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/manuelrdev/lowlvl-cli/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/manuelrdev/lowlvl-cli/releases/tag/v0.1.0
