<div align="center">
  <img src="docs/assets/lowlvl-logo.svg" alt="lowlvl-cli" width="420">
  <h1>lowlvl-cli</h1>

  ---

  <strong>A fast, keyboard-driven Arduino &amp; C/C++ IDE right in your terminal.</strong>

  <p>macOS (Apple Silicon &amp; Intel) · Windows x64 · Linux (CachyOS/Arch, Fedora, Debian)<br>
  Everything stays cleanly inside your Developer folder.</p>

  <a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest"><img alt="Download macOS tar.gz" src="https://img.shields.io/badge/DOWNLOAD-MACOS%20.TAR.GZ-2ec4b6?style=for-the-badge"></a>
  <a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest"><img alt="Download Windows zip" src="https://img.shields.io/badge/DOWNLOAD-WINDOWS%20.ZIP-2ec4b6?style=for-the-badge"></a>
  <a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest"><img alt="Download Linux tar.gz" src="https://img.shields.io/badge/DOWNLOAD-LINUX%20.TAR.GZ-2ec4b6?style=for-the-badge"></a>
  <a href="https://manuelrdev.github.io/lowlvl-cli/"><img alt="Website and playground" src="https://img.shields.io/badge/WEBSITE-PLAYGROUND-303844?style=for-the-badge"></a>
  <a href="https://manuelrdev.github.io/lowlvl-cli/wiki/"><img alt="lowvl wiki" src="https://img.shields.io/badge/DOCS-LOWLVL%20WIKI-303844?style=for-the-badge"></a>

  <p><a href="https://github.com/manuelrdev/lowlvl-cli/releases/latest">All files, SHA-256 checksums, and release notes</a></p>
</div>

## See it in action

| Home · quick actions, status and tools | Editor · diagnostics and error banner |
|---|---|
| ![lowlvl-cli Home](docs/assets/home.svg) | ![C++ editor with an error banner](docs/assets/editor-error.svg) |
| Interactive Environment Doctor | Live Unicode Braille Serial Plotter |
| ![Environment Doctor report](docs/assets/doctor.svg) | ![Serial Plotter waiting for serial input](docs/assets/plotter.svg) |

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

Measured on an Apple Silicon laptop with a release build in a 110×34 terminal:

| Measure | Observed |
|---|---:|
| First full frame | ~12 ms warm launch; ~160 ms on the first launch after install |
| Memory | ~9 MB RSS with a sketch and Serial Monitor open |
| Stripped binary | ~8 MB |
| Rendering | Event-driven while idle; the visible Plotter refreshes at 20 FPS |
| Graphics requirement | No GPU required by the terminal application |

These are local measurements, not performance guarantees. The idle CPU figure
and archive download size have not been independently benchmarked, so no
percentage or fixed download-size claim is made. Unlike Electron-based desktop
IDEs, `lowlvl-cli` is a native Rust terminal application; see the
[Arduino IDE 2 source](https://github.com/arduino/arduino-ide) for its
Electron-based architecture. No comparative resource numbers are implied.

## Quick install

| Platform | Command |
|---|---|
| macOS / Linux | `curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh \| sh` |
| Windows PowerShell | `irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 \| iex` |

Installers put the CLI, configuration, themes, tools and sketches under
`<Developer>/lowlvl-cli/`. For package managers, archive verification, driver
setup and choosing a Developer folder, follow the
[installation guide](https://manuelrdev.github.io/lowlvl-cli/wiki/installation/install/).

## Keybindings

| Action | macOS | Windows / Linux |
|---|---|---|
| Switch windows 1–9 | `Cmd+1..9` | `Ctrl+1..9` |
| Close window / return Home | `Cmd+W` | `Ctrl+W` |
| Quit and stop child processes | `Cmd+Q` | `Ctrl+Q` |
| Verify / upload / format | `Cmd+R` / `Cmd+U` / `Cmd+T` | `Ctrl+R` / `Ctrl+U` / `Ctrl+T` |
| Save / open / preferences | `Cmd+S` / `Cmd+O` / `Cmd+,` | `Ctrl+S` / `Ctrl+O` / `Ctrl+,` |
| Command palette | `F1` | `F1` |

`Alt+1..9` and Control fallbacks remain available on macOS terminals that
intercept Command. On Linux TTYs, `Alt+1..9` is also available when Control
digit events are unavailable. See the full
[keybindings guide](https://manuelrdev.github.io/lowlvl-cli/wiki/using/keybindings/).

## Recent updates · v0.3.1

- The website and Wiki translate in place into 8 languages from bundles shipped
  with the site; code, commands and the playground editor are never translated.
- Bounded editor undo history, timer fixes in the browser studio, and new tests
  for serial-port release, tiny terminals and Doctor removal safety.
- Mistakenly committed install tools were purged from the repository history.

### v0.3.0

- Reworked Home into grouped Quick Actions, Environment Status, Recent Projects,
  and Embedded / PlatformIO tools panels.
- Added an interactive Doctor with keyboard navigation, consent-gated package
  installs, explicit privileged-command confirmation, and safe removal limited
  to files recorded in the install manifest.
- Unified macOS Command and Windows/Linux Control shortcuts; the TUI now redraws
  on events except for the visible 20 FPS Plotter.
- Added automatic restart after successful verified self-updates.
- Added a Wiki welcome page, translated-page navigation, shared header controls,
  and matching scalable brand graphics.

## License and disclaimer

`lowlvl-cli` is licensed under the [Apache License 2.0](LICENSE). The software
is provided “AS IS”, without warranty; users are responsible for selecting the
correct board, port, toolchain and firmware operations. See [NOTICE](NOTICE),
[third-party licenses](THIRD_PARTY_LICENSES.md), and the full
[legal disclaimer](docs/REFERENCE.md#legal-disclaimer).
