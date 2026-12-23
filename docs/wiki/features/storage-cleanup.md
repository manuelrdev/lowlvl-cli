---
title: My Boards & Storage Cleanup
description: Keep a list of the boards you own, and remove board packages, old versions and caches that none of them need.
---
Board packages are large. An ESP32 core alone can install compilers and SDKs for a dozen chips, and every update keeps the old version. lowlvl-cli can show what uses the space and remove what you don't need.

## My Boards

The Boards Manager opens on **My Boards**: the boards you own, whether they are connected and whether their core is installed. The list is saved in `<LOWLVL_HOME>/config/my-boards.toml`.

| Key | Action |
|---|---|
| `Enter` | Select the board, or install its core |
| `A` | Browse all platform boards |
| `/` | Search any board |
| `M` | Add the selected board to My Boards (while browsing) |
| `D` | Remove the board; if no other board needs its core, offers to uninstall it |
| `C` | Open Storage & Cleanup |

When you plug in a board that isn't installed yet, lowlvl-cli asks before doing anything:

```text
Detected XIAO-ESP32-C6. Install required core (esp32:esp32, ~520 MB) and auto-clean installer cache? [Y] Yes / [N] No
```

![My Boards](screenshots/my-boards.png)

Only that core is installed. Afterwards it offers to remove the SDKs for ESP32 chips you don't own.

## Storage & Cleanup

Open it from Preferences → Application → Storage & Cleanup, from the Boards Manager with `C`, or from the command line:

```sh
lowlvl-cli clean --dry-run                 # report only, delete nothing
lowlvl-cli clean                           # pick categories, then confirm with y
lowlvl-cli clean --all --arduino-ide       # include the Arduino IDE's own folder
lowlvl-cli clean --only staging,caches -y  # scripted, no prompt
```

![Storage & Cleanup](screenshots/storage.png)

| Category | What it removes | Selected by default |
|---|---|---|
| Installer archives | Downloaded `.zip` and `.tar` files in `staging/` | Yes |
| Older versions | Core and tool versions replaced by a newer one | Yes |
| Unused platforms | Cores that none of My Boards use | No |
| ESP32 chip SDKs | Chip SDKs and compilers for chips you don't own | Yes |
| Caches | Build caches, temporary builds and old logs | Yes |

Nothing is deleted before you confirm. The Arduino IDE folder (`~/Library/Arduino15`, `%LOCALAPPDATA%\Arduino15` or `~/.arduino15`) is shared with the Arduino IDE, so only its installer archives are offered unless you pass `--arduino-ide` or tick the option. Rust `target/` folders are reported but never deleted.

ESP32 chip SDKs you remove are remembered. If you later plug in that chip, lowlvl-cli offers to restore them.

After every core, library or package install, lowlvl-cli runs `arduino-cli cache clean` so downloaded archives don't pile up.

## Example

Before its first cleanup, with v1.2.0, one Mac had 31.4 GB of Arduino data (11.1 GB for lowlvl-cli and 20.3 GB for the Arduino IDE). There, `lowlvl-cli clean --all --arduino-ide --dry-run` found 18.6 GB to reclaim: 6.5 GB of installer archives, 6.4 GB of older versions, 0.9 GB of unused platforms and 4.8 GB of ESP32 chip SDKs.
