<div align="center">
  <p align="center"><img src="docs/assets/lowlvl-logo.svg" alt="lowlvl-cli" width="420"></p>
  <h1>lowlvl-cli</h1>

  ---

  <strong>A fast, keyboard-driven Arduino, C/C++ &amp; RTOS IDE right in your terminal.</strong>

  <p>macOS (Apple Silicon &amp; Intel) · Windows x64 · Linux (CachyOS/Arch, Fedora, Debian)<br>
  Everything stays cleanly inside your Developer folder.</p>

  <a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest"><img alt="Download macOS tar.gz" src="docs/assets/badges/download-macos.svg"></a>
  <a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest"><img alt="Download Windows zip" src="docs/assets/badges/download-windows.svg"></a>
  <a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest"><img alt="Download Linux tar.gz" src="docs/assets/badges/download-linux.svg"></a>
  <br><br>
  <a href="https://manuelrdev.github.io/lowlvl-cli/"><img alt="Website and playground" src="docs/assets/badges/playground.svg"></a>
  <a href="https://manuelrdev.github.io/lowlvl-cli/wiki/"><img alt="lowlvl Wiki" src="docs/assets/badges/wiki.svg"></a>

  <p><a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest">All files, SHA-256 checksums, and release notes</a></p>
</div>

## Public test (v1.5.0): try it and report feedback

Thanks for testing lowlvl-cli. Install it with one command (see [Quick install](#quick-install)), plug in a board, and tell us what works and what does not.

**What to try**

1. Open **Blink** from Examples (`Opt+E` / `Alt+E`), verify with `Ctrl+R` and upload with `Ctrl+U`.
2. Watch the board in the Serial Monitor (`Ctrl+3`) and the Braille Plotter (`Ctrl+4`). Drag the A and B cursors.
3. Unplug the board: Serial, Plotter and Run dim, and opening one shows **No Board Connected** with Rescan and Boards Manager.
4. Open **5: Libs & Pkgs**, search for a library such as `servo`, read its Details and install it (every install asks **[Y] / [N]** first). Then open a second plotter with `Opt+P` / `Alt+P` → 2.
5. **New in 1.4.0:** download **lowlvl-sim**, the companion circuit simulator, and open it from Home → Tools → **Circuit Simulator** (or the `[Sim]` button in Code Studio). Once it is running, Home shows `Board : [SIM] Arduino UNO R3` and `Port : sim://127.0.0.1:… (Virtual USB)`. `Ctrl+U` then flashes your sketch into the simulated board, and its serial output appears in the Serial Monitor. See the [Circuit Simulator guide](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/circuit-simulator/).
6. **New in 1.3.0:** Home → **New C/C++ or RTOS Project**. Build a C++20 CMake project and step through it with the integrated debugger (`F9` breakpoint, `F5`/`F10`/`F11`), or run the FreeRTOS simulator and watch its tasks in the **RTOS Manager** (`Opt+Shift+R` / `Alt+Shift+R`). `lowlvl-cli setup-cpp` installs any missing compilers, CMake, Ninja or debuggers.

**New here?** [Quick Start](https://manuelrdev.github.io/lowlvl-cli/wiki/getting-started/quick-start/) · [Guided Learning](https://manuelrdev.github.io/lowlvl-cli/wiki/learn/) · [Learning Roadmap](https://manuelrdev.github.io/lowlvl-cli/wiki/roadmap/start/) · [Circuit Simulator](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/circuit-simulator/) · [Hardware Essentials](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/board-hardware-essentials/) · [Braille Plotter Lab](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/braille-plotter/) · [Language Reference](https://manuelrdev.github.io/lowlvl-cli/wiki/reference/language-reference/) · [STM32 & ARM](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/stm32-arm-programming/) · [C/C++ IDE](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/cpp-ide-guide/) · [RTOS Overview](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/rtos-overview/) · [Updates & Feedback](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/updates-and-feedback/)

**Report what you find**

| You want to… | Use |
|---|---|
| Report a bug | [Bug report](https://github.com/manuelrdev/lowlvl-cli/issues/new?template=bug_report.yml) (OS, terminal, board, `lowlvl-cli --version`, steps, logs) |
| Say whether your board worked | [Board compatibility](https://github.com/manuelrdev/lowlvl-cli/issues/new?template=board_compatibility.yml) |
| Suggest an improvement | [Feature request](https://github.com/manuelrdev/lowlvl-cli/issues/new?template=feature_request.yml) |

Logs for failed board updates are in `<LOWLVL_HOME>/logs/board-updates/<brand>/`. Read them before pasting; nothing is uploaded automatically.

**App size on Apple Silicon** · about <!--b:cli-binary-->12.0 MB<!--/b--> for the executable. With `arduino-cli` and `arduino-fwuploader`, the three executables total about <!--b:cli-with-tools-->71.9 MB<!--/b-->. Board packages, compilers and caches are separate and can take several GB. Sizes vary by platform.

**Want a full course?** The [Learning Roadmap](https://manuelrdev.github.io/lowlvl-cli/wiki/roadmap/start/) goes from Ohm's law to your own firmware in ten levels, with exercises that check themselves. Install it with `--with-learn` and start with the [student quickstart](learn/STUDENT_QUICKSTART.md). Lessons are free for non-commercial use (CC BY-NC-SA 4.0).

## Two editions and a simulator

| | **lowlvl-cli** | **lowlvl-desktop** | **lowlvl-sim** |
|---|---|---|---|
| What | the IDE, in a terminal | the same IDE in its own native window | circuit and microcontroller simulator |
| Rendering | text cells in your terminal | CPU-only framebuffer: no GPU, OpenGL, Vulkan, Metal or DirectX | CPU-only (tiny-skia + softbuffer), no GPU API |
| Binary (Apple Silicon, <!--b:version-->v1.4.2<!--/b-->) | <!--b:cli-binary-->12.0 MB<!--/b--> | <!--b:desktop-binary-->12.4 MB<!--/b--> | 6.6 MB |
| Memory on macOS (measured) | <!--b:cli-rss-->11.1 MB<!--/b--> RSS idle | <!--b:desktop-small-->121 MB (2560×1440 px)<!--/b--> footprint in a 1280×720 window, <!--b:desktop-large-->148 MB (3024×1654 px)<!--/b--> in a 1920×1080 window | 72 MB footprint (High) / 64 MB (Legacy), running, 2720×1654 px |
| CPU (measured) | <!--b:cli-cpu-->0.3 %<!--/b--> idle | <!--b:desktop-cpu-->1.1–1.5 %<!--/b--> idle | 0% paused · 63% of one core running (High), 54% (Legacy) |
| Download | `lowlvl-cli-<version>-<target>` | `lowlvl-desktop-<version>-<target>` | `lowlvl-sim-<version>-<target>` |

All three are on every [release](https://github.com/manuelrdev/lowlvl-cli/releases/latest) and share the same projects, settings, themes and Developer folder. lowlvl-sim links with lowlvl-cli over loopback only (`127.0.0.1`, token-checked): `Ctrl+U` flashes the simulated board, and its serial output and probes reach the Serial Monitor and Plotter. The lowlvl-sim figures come from a Blink circuit running on Apple Silicon. `lowlvl-sim --stats` prints the frame rate on your machine.

> **macOS browser download?** Install via curl or run: `xattr -cr lowlvl-sim.app` (or `xattr -cr lowlvl-desktop.app`). The apps are signed but not notarized by Apple yet, so macOS blocks a browser download until you do. The installer adds both apps for you:
>
> ```sh
> curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --with-desktop --with-sim
> ```

> **Windows tip:** verify the zip with the release's `checksums.txt` (SHA-256, `Get-FileHash`). Until the `.exe` is code-signed, SmartScreen may warn: choose **More info → Run anyway**.

![lowlvl-desktop drawing the Home dashboard with its CPU renderer](website/assets/desktop/home.png)

## Learn with short lessons: `lowlvl-cli learn`

[Guided Learning](https://manuelrdev.github.io/lowlvl-cli/wiki/learn/) has 21 lessons of 5 to 10 minutes. Read them in the wiki and practice in the terminal, or press `F1` in the IDE and choose *Guided Learning*.

```sh
lowlvl-cli learn                    # lessons, progress and what comes next
lowlvl-cli learn start 1.1          # create ./lowlvl-learn/1-1-blink with the starter files
lowlvl-cli learn check              # build the sketch and test the goal
lowlvl-cli learn hint 2             # 1 nudge, 2 where to look, 3 solution
```

## Free disk space: My Boards and `lowlvl-cli clean`

The Boards Manager opens on **My Boards**, the boards you own. `lowlvl-cli clean` (or Preferences → Application → Storage & Cleanup) uses that list to find what you can delete: installer archives, older core versions, platforms none of your boards use and ESP32 chip SDKs for chips you don't own.

```sh
lowlvl-cli clean --dry-run          # report only
lowlvl-cli clean                    # choose, then confirm with y
lowlvl-cli clean --all --arduino-ide --dry-run
```

On the author's Mac, the first cleanup (v1.2.0) found 18.6 GB to reclaim in 31.4 GB of Arduino data. Nothing is deleted without confirmation, and developer `target/` folders are only reported.

![My Boards](docs/assets/my-boards.png)

![Storage & Cleanup](docs/assets/storage.png)

## See it in action

### Home

Open Preferences for themes, diagnostics and updates. Press F to filter recent projects.

Arrows follow the tool grid. Esc closes a dialog or clears a filter first, then goes back one screen at a time. Home remembers your selection. Ctrl+W closes the tab.

Preferences and F1 switch the local CPU and RAM meter between bar, numbers and off. The telemetry_style setting is saved in config.toml. Off stops sampling. Clicks work everywhere; turn them off or on in Preferences → Application → Mouse clicks. If clicks select text instead, run `lowlvl-cli --debug-mouse`. Screenshot readings are examples.

![Home with CPU and RAM bars](docs/assets/home.png)

### Boards, libraries and firmware memory

Open Boards Manager with **Alt+B** and the Library & Package Manager (tab **5: Libs & Pkgs**) with **Alt+I**. Library search covers the whole Arduino Library Registry (10,000+ libraries) from arduino-cli's cached index, and board search includes 41 third-party platforms. Every item has a Details pane, and nothing downloads until you press **Y**. In the memory inspector, compare Flash and RAM usage and look up the largest symbols in your ELF file.

![Board families and core installation](docs/assets/boards.png)

![Library & Package Manager with the Libraries section and the Details pane](docs/assets/libraries.png)

![Install prompt with Yes, Install and No, Cancel buttons](docs/assets/install-confirm.png)

![Boards Manager search with the third-party board catalog](docs/assets/boards-search.png)

![Flash, RAM and ELF symbols](docs/assets/memory.png)

### Live Theme Picker

Open Live Theme Picker from Preferences → Appearance or F1. Tab switches to Customize. Edit bg, accent and accent2 with #RRGGBB values. Enter saves themes/custom.toml and applies it. Esc restores the previous theme.

![Theme picker with syntax highlighting, diagnostics and a Braille trace](docs/assets/theme-picker.png)

### Boards and libraries

Benchmark measurements on the website refer to the v0.4.0 release.

Press `/` to search in either manager. In Boards Manager, press `P` to cycle ports and `T` to show all ports. Use `→` to browse a package’s boards and `S` to select an installed board for the open project. Use `+` for a custom index, a local definition, or manual metadata. Review the FQBN before saving.

### Explore examples offline

Press `Opt+E` on macOS or `Alt+E` on Windows and Linux. Use `/` to find Blink or SineAndCosinePlot. Press Enter for an editable copy, then Ctrl+S to name it and choose a folder. Boards Manager starts with installed platforms. Press `/` there to discover additional boards.

![Built-in Examples](docs/assets/examples.png)

[Six starter projects](docs/wiki/guides/programming-start.md) · [Braille Plotter walkthrough](docs/wiki/guides/braille-plotter.md) · [Arduino & C/C++ Language Reference](docs/wiki/reference/language-reference.md)

![Import a custom board](docs/assets/custom-board.png)

In the Library & Package Manager, `F` filters sources, `G` accepts an HTTPS GitHub repository and `A` inserts a header. Check the owner and source before building third-party code. A GitHub install needs Git and creates a shallow clone in `<LOWLVL_HOME>/libraries/`.

Open a source file from each of two projects and press `F4`. Click a pane to work in it. Set a distinct serial port for each project. Choose **Link A ↔ B** with `Opt+L` on Mac or `Alt+L` elsewhere. With the same modifier, `C` opens or stops both ports at 115200 baud, `X` toggles hex, and `A` or `B` sends a test packet on that port. The devices need a physical link or firmware that responds. Opening a port may reset the board.

![Split workspace with serial and shared header controls](docs/assets/bridge.png)

Use `Opt+H` or `Alt+H` to enable one-way sync. Save `shared_proto.h` at project A’s root. A different existing file or unsaved edits in project B pause the copy. The bridge keeps the last 128 log entries.

Press `Esc` once for Back. Press it twice within 400 ms to return Home. Dirty editors are kept open. The browser playground simulates device and repository actions locally.

### Modular firmware workspace

Use Ctrl+1 through Ctrl+6 for Home, Code Studio, Serial, Plotter, Libs & Pkgs and Preferences. Installed modules unlock Ctrl+7 and Ctrl+8. Esc retraces your steps. On macOS, Cmd works when the terminal forwards it.

Open two files, press F4 for a split view and use Tab to switch between editors.
Ctrl+S saves the active file. In the plotter, press P to switch modes in Preferences.

![Code Studio toolbar and output](docs/assets/studio.png)

### Test an example or choose a tab

Open an example with `Opt+E` or `Alt+E` and verify it with `Ctrl+R`. The preview starts clean. Run edits directly with `Ctrl+U`. Save a permanent copy with `Ctrl+S`. With several tabs open, press Enter for the highlighted file or choose a number. Closing the last tab creates a blank sketch.

![Run target picker](docs/assets/run-picker.png)

### Plot alongside your code

Use `Opt+P` or `Alt+P` and choose 1 to split the editor or 2 to open a second terminal. Drag that terminal to another monitor. The IDE owns the serial port and streams samples to the companion over a local connection. The plotter resumes after uploads. On a headless or SSH session choose 1.

![Code Studio with live plotter](docs/assets/split-plotter.png)

### C/C++ projects and the integrated debugger

The toolbar's `[Mode: …]` badge switches between Arduino, C/C++ and RTOS. C/C++ projects build with CMake presets (or a single file with `-Wall -Wextra -g`) and run in the integrated terminal without a board. Press `F9` or click the gutter for a breakpoint, then `Opt+F5` / `Alt+F5` to debug with LLDB (macOS) or GDB (Linux, Windows): `F5` Continue, `F10` Step Over, `F11` Step Into, `Shift+F11` Step Out, `Shift+F5` Stop. See the [C/C++ IDE guide](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/cpp-ide-guide/).

![Integrated debugger paused at a breakpoint](docs/assets/debugger.png)

### RTOS Manager

**5: Libs & Pkgs → 3: RTOS** (`Opt+Shift+R` / `Alt+Shift+R`) installs FreeRTOS and Zephyr. QNX and VxWorks are never redistributed, so it guides you through their free non-commercial setup instead. It also lists which of 26 boards run each RTOS (QNX and VxWorks need an MMU), edits `FreeRTOSConfig.h` and `prj.conf`, and shows live tasks (stack high-water marks turn yellow above 75 %, red above 90 %) and a trace timeline. See the [RTOS overview](https://manuelrdev.github.io/lowlvl-cli/wiki/guides/rtos-overview/).

![RTOS Manager board catalog](docs/assets/rtos-manager.png)

<details>
<summary>Preferences, packages and module examples</summary>

The captures use demonstration input and sample build and diagnostic results.
The ten optional packages run on demand with Python 3. Install them from **5: Libs & Pkgs → 2: Packages** or with `lowlvl-cli --install-package <id>`. Inspect local packages
before execution. They run with your permissions.

![Workspace preferences](docs/assets/preferences.png)

![Application and updates](docs/assets/application.png)

![About this installation](docs/assets/about.png)

![Library & Package Manager with the Packages section](docs/assets/packages.png)

![What's New summary shown once after an update](docs/assets/changelog.png)

![Task and queue snapshot](docs/assets/rtos.png)

![Register bit calculator](docs/assets/memhex.png)

![Minimal plotter](docs/assets/minimal.png)

</details>

[Package guide](docs/wiki/packages/modules.md) · [Firmware labs](docs/wiki/guides/embedded-examples.md)

### Editor and diagnostics

The editor highlights the failing line. Press Enter to jump to the error or Esc to dismiss the banner.

![Editor and diagnostics](docs/assets/editor-error.png)

### Environment Doctor

Doctor finds installers on PATH and in standard tool folders. Enter installs a dependency. D removes tracked files and keeps files needed by other tools.

![Environment Doctor](docs/assets/doctor.png)

### Board updates

Board updates, installs and uploads show live output. The bar moves until the tool reports a percentage. Use Page Up to review the log and End to follow it.

Open **Preferences → Environment & Packages**. Use ↑ and ↓ to preview categories, → to enter the settings pane and ← to return. Press Enter or Space, or click a card, to change it. **Board update** enables scheduled checks. **Check for update** runs one now.

![Automatic checks, interval and manual check in Environment and Packages](docs/assets/board-settings.png)

Check the board, port and version before pressing **Y**. The UNO R4 WiFi connectivity update replaces your sketch. Keep a copy and upload it again afterward. Save your work first. The updater releases the serial port and verifies the result with the IDE still open. **N** or **Esc** defers the update.

![Board update confirmation with the proposed version change](docs/assets/board-update.png)

On Apple Silicon, an Intel-only flashing helper can require Rosetta 2. **R** accepts Apple’s license, installs Rosetta and retries the interrupted step. **Esc** cancels. See the [recovery guide](docs/TROUBLESHOOTING.md#board-update-failures) for port errors and local logs.

![Rosetta consent and retry on Apple Silicon](docs/assets/rosetta.png)

![Live installation output](docs/assets/progress.png)

### Serial Plotter

The monitor and plotter share one serial reader. For local C/C++ programs, flush stdout after each sample. Try temp:23 or rpm=900. Ctrl+4 or Cmd+4 opens the graph. Keys 1–3 toggle traces, Space pauses and Esc returns without stopping the program. You can also use Ctrl+Shift+L or Cmd+Shift+L from the editor or build output.

In **Advanced** mode, drag the cyan A and amber B handles to measure a pulse. Crosses mark the interpolated values on each trace. The shaded interval shows Δt, its reciprocal and the change in the first visible channel. Press F3 to change baud.

![Advanced Braille Plotter with cyan and amber cursors, crossing markers and a shaded measurement interval](docs/assets/plotter.png)

Try the [browser playground](https://manuelrdev.github.io/lowlvl-cli/#playground) to
edit a sketch, switch themes, verify code, upload to a virtual board, and explore
the Serial Monitor and Plotter.

## What is `lowlvl-cli`?

- An Arduino and host C/C++ workflow in a keyboard-driven terminal UI: edit,
  verify, upload, run, monitor serial data, and inspect firmware memory.
- A `lowlvl.toml` multi-environment project format with a PlatformIO
  `platformio.ini` importer and optional PlatformIO Core delegation.
- An Environment Doctor for toolchain checks, guided installation and
  ownership-checked removal of manifest-tracked files.
- Live-selectable themes, four diagnostic presentation styles, and an
  automatically restarting, signature- and SHA-256-verified self-updater.

## Pretty, yet lightweight

The terminal redraws on changes. Active jobs request a frame every 80 ms and
the visible plotter requests one about every 34 ms. Actual throughput depends on the
terminal and the workload.


## Quick install

| Platform | Command |
|---|---|
| macOS / Linux | `curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh \| sh` |
| Windows PowerShell | `irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 \| iex` |

Installers put the CLI, configuration, themes, tools and sketches under
`<Developer>/lowlvl-cli/`. For package managers, archive verification, driver
setup and choosing a Developer folder, follow the
[installation guide](https://manuelrdev.github.io/lowlvl-cli/wiki/installation/install/).

To add a desktop icon (macOS app bundle, Windows shortcut or Linux `.desktop` launcher), run
`lowlvl-cli --install-desktop-icon` or use **Preferences → Application → Create Desktop Icon**.

## Keybindings

| Action | macOS | Windows / Linux |
|---|---|---|
| Workspaces | `Ctrl+1..8` | `Ctrl+1..8` |
| Select / close a code tab | `Opt+1..9` / `Opt+W` | `Alt+1..9` / `Alt+W` |
| New / open / examples | `Opt+N` / `Opt+O` / `Opt+E` | `Alt+N` / `Alt+O` / `Alt+E` |
| Split / plotter / link | `Opt+S` / `Opt+P` / `Opt+L` | `Alt+S` / `Alt+P` / `Alt+L` |
| Save / verify / upload | `Ctrl+S` / `Ctrl+R` / `Ctrl+U` | `Ctrl+S` / `Ctrl+R` / `Ctrl+U` |

Press Esc to go back or twice to return Home. See the
[keybindings guide](https://manuelrdev.github.io/lowlvl-cli/wiki/using/keybindings/).

## Diagnostics and benchmarks

Update checks require your action. Use `lowlvl-cli --offline` after installing
toolchains. Disconnect networking for a strict offline session with external tools.
Run `lowlvl-cli --bug-report` or choose Support in F1 for a local Markdown report.
Review it before optionally sharing via the [bug form](https://github.com/manuelrdev/lowlvl-cli/issues/new?template=bug_report.yml).

Run `lowlvl-cli --bench` with a release build or use `scripts/bench-macos.sh`,
`scripts/bench-linux.sh` or `pwsh -File scripts/bench-windows.ps1`. The runners
download a checksum-verified release unless you pass a trusted `--BinaryPath`.
JSON and Markdown stay in `$LOWLVL_HOME/benchmark/`. The default installer paths
are `~/Developer/lowlvl-cli/benchmark/` and `C:\Developer\lowlvl-cli\benchmark\`.
Use `--out DIR` (`-OutDir DIR` in PowerShell) to override the destination.
Each run replaces the previous pair for that platform. Nothing is uploaded.
Hardware combinations
may be identifying. Keep files private unless you choose to share them.

After reviewing a log, copy only the approved JSON to `docs/benchmarks/` and include it with
`python3 scripts/sync-benchmarks.py --reviewed docs/benchmarks/bench-windows-x64.json`
(substitute your file), then run `python3 scripts/build-wiki.py`. To submit it,
stage only that reviewed JSON with `git add -f` along with the generated pages and
catalog. The default importer validates local files and publishes staged logs only.
Pages adds archive and executable sizes from checksum-verified releases at deploy time.

[Measurement method](https://manuelrdev.github.io/lowlvl-cli/wiki/features/updater-benchmarks/) ·
[Privacy](https://manuelrdev.github.io/lowlvl-cli/wiki/policy/privacy/)

## Release notes

See [CHANGELOG.md](CHANGELOG.md) for every release and the [GitHub releases](https://github.com/manuelrdev/lowlvl-cli/releases) for downloads and checksums.

## License and disclaimer

`lowlvl-cli` is licensed under the [Apache License 2.0](LICENSE). The software
is provided “AS IS”, without warranty; users are responsible for selecting the
correct board, port, toolchain and firmware operations. See the
[disclaimer and acceptable use policy](NOTICE) and [third-party licenses](THIRD_PARTY_LICENSES.md).
