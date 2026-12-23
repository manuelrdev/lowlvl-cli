---
title: Where Files Live (Developer Folder)
description: The one folder that holds lowlvl-cli, its settings, board cores, tools and your sketches, and how to move or back it up.
---
## One folder for everything

The installer keeps lowlvl-cli and everything it needs in a single **Developer folder**. Nothing is scattered across hidden system folders, so it's easy to find your sketches, back them up, move to a new computer or remove it all.

```text title="Folder layout"
Developer/
└── lowlvl-cli/
    ├── bin/            lowlvl-cli, arduino-cli, arduino-fwuploader (and clang-format/-tidy if fetched)
    ├── config/         config.toml (your preferences), plus update-check state
    ├── themes/         themes you created or downloaded (*.toml)
    ├── arduino-data/   board cores, compilers for boards, download cache
    │   └── arduino-cli.yaml
    ├── sketches/       your sketches and C/C++ projects (the sketchbook)
    │   └── libraries/  Arduino libraries from the Library Manager
    ├── packages/       optional lowlvl-cli packages you installed
    ├── toolchains/     optional cross compilers
    ├── tools/          bigger optional tools (Windows C/C++ toolchain, OpenOCD, PlatformIO)
    ├── cache/          temporary downloads
    ├── benchmark/      reports of lowlvl-cli --bench
    └── logs/           crash reports and the background log
```

| Folder | What's in it | Back it up? |
|---|---|---|
| `sketches/` | your code | **yes** |
| `config/`, `themes/` | your settings and themes | yes, it's small |
| `arduino-data/` | board cores and their compilers; can be 1 GB or more | no, reinstall from the Boards Manager |
| `bin/`, `tools/` | programs | no, re-run the installer |
| `logs/` | logs | no |

Some folders appear only after their first use. For the source repository, see [Source Code Layout](wiki:reference/folder-structure).

## Where the folder is

| System | Default location |
|---|---|
| macOS | `~/Developer/lowlvl-cli` (in your home folder) |
| Windows | `C:\Developer\lowlvl-cli`, or `%USERPROFILE%\Developer\lowlvl-cli` if you chose that |
| Linux | `~/Developer/lowlvl-cli`, or `/Developer/lowlvl-cli` if you chose it |

If a `/Developer` (or `C:\Developer`) folder already exists and you can write to it, the installer uses it without asking.

> [!NOTE] Why not `/Developer` on a Mac?
> Since macOS Catalina the root of the startup disk is read-only (System Integrity Protection), so new top-level folders can't be created there. That's why the Mac default is in your home folder.

To see which folder a running lowlvl-cli uses, look at **Folder** on the Home screen, or run `lowlvl-cli --doctor`: the first line shows the config file's path.

## How lowlvl-cli finds it

When `lowlvl-cli` lives in `<folder>/bin/` next to a `<folder>/config/`, it uses that folder automatically. The installer also sets an environment variable, `LOWLVL_HOME`, pointing at it. While running from the folder:

- settings are read from `config/config.toml` and themes from `themes/`;
- arduino-cli keeps its cores and downloads in `arduino-data/` and uses `sketches/` as the sketchbook;
- programs in `bin/` and `tools/*/bin` are preferred over other copies on your PATH;
- new sketches are created in `sketches/`.

The Arduino IDE keeps its own cores elsewhere, so the two don't interfere. You can still open the same sketch folders in both.

## Moving the folder

1. Quit lowlvl-cli.
2. Move the whole `lowlvl-cli` folder to its new place.
3. Run the installer again with the new location (`--install-dir` on macOS/Linux, `-InstallDir` on Windows). It finds everything already in place and only updates your PATH and `LOWLVL_HOME`.

Or update `LOWLVL_HOME` and your PATH yourself.

## Coming from an older version

Versions before the Developer folder kept settings in the usual per-user place (`~/.config/lowlvl-cli/` on macOS and Linux, `%APPDATA%\lowlvl-cli\` on Windows). The first time the new layout runs, your settings and themes are **copied** into the Developer folder. The old copy is left alone, so you can delete it once you're happy.

## Inside each project

Each sketch or project gets a hidden `.lowlvl/` folder for build output, editor data and serial logs. It's safe to delete; it's rebuilt as needed. Add it to `.gitignore`.

```text title="A project"
Blink/
├── Blink.ino
├── lowlvl.toml        optional: boards and settings for this project
└── .lowlvl/
    ├── build/         compiled firmware (ELF, HEX, BIN)
    ├── clangd/        data for live errors and completion
    └── logs/          Serial Monitor logs you saved
```
