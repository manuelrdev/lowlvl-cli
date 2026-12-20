---
title: Auto Updates & Board Firmware
nav: Auto Updates & Board Firmware
description: How lowlvl-cli updates itself safely, and how it offers core and firmware updates for the boards you plug in.
---
![Board updates, installs and uploads show live output. The bar moves until the tool reports a percentage. Use Page Up to review the log and End to follow it.](screenshots/progress.png)

## Updating lowlvl-cli

### The update banner

Choose Check / Install Update to contact GitHub.

```output title="Home"
⬆ Update available: lowlvl-cli v0.4.0 (current v0.3.5) — [U] Update Now  [S] Skip Version  [Esc] Later
```

| Key | Does |
|---|---|
| [[U]] | downloads, verifies and installs the update, then restarts automatically |
| [[S]] | skips this version; you're told again only when a newer one comes out |
| [[Esc]] | later; the `⬆` badge stays as a reminder |

Choose Home → **Check / Install Update** or run the following command in a terminal.

```sh
lowlvl-cli --update
```

### What makes it safe

Every update is checked before anything is replaced:

1. The list of file fingerprints for the release (`checksums.txt`) must carry a valid **signature** from the project's release key. The public key is built into lowlvl-cli itself, so a tampered download can't bring its own.
2. The downloaded archive's **SHA-256** must match the signed list.
3. Downloads come over HTTPS from GitHub's servers only, with a size limit.
4. Only the `lowlvl-cli` program is taken from the archive, and it's swapped in all at once. If anything fails along the way, your current version stays untouched.

On Windows, the running `lowlvl-cli.exe` is renamed aside so it can be replaced while it runs; the leftover is cleaned up on the next start.

> [!CAUTION] "SIGNATURE CHECK FAILED"
> This means the download wasn't signed by the release key, and nothing was changed. Don't try to work around it. Download the release manually from GitHub, check it as described in [Security, Checksums & Minisign](wiki:reference/security), and please report it.

> [!NOTE]
> If you installed with Homebrew, the AUR or an RPM, update with that package manager instead (`brew upgrade`, `paru`, `dnf upgrade`).

## Board core and firmware updates

When you plug in a board, lowlvl-cli can check whether there's a newer **core** for it (the compiler and libraries that arduino-cli installs per board family) and, for boards with a Wi-Fi/Bluetooth module, newer **module firmware**. If there is, it asks:

```output title="Board update prompt"
╭─ Board Update Available ─────────────────────────────────╮
│ Board            Arduino UNO R4 WiFi                     │
│ Port             /dev/ttyACM0                            │
│ Board Core SDK   1.2.0 → 1.3.2                           │
│ Board Firmware   unknown → 0.5.2                         │
│                                                          │
│ ⚠ Do not unplug USB while updating.                      │
│                                                          │
│ [Y] Yes  [N] No   Update now?                            │
╰──────────────────────────────────────────────────────────╯
```

| Choice | Key | Does |
|---|---|---|
| **Yes** | [[Y]] | Watch progress in the popup. After success, lowlvl-cli restarts. |
| **No** | [[N]] / [[Esc]] | Keep the update available without restarting. |

You can see this prompt in the [browser studio](site:#playground): Serial Monitor tab → **Board update prompt**.

> [!WARNING]
> Keep the board plugged in while firmware is being written. Unplugging in the middle can leave the Wi-Fi module unusable until it's flashed again.

### Why the firmware version can say "unknown"

A firmware probe would overwrite your sketch. The CLI shows the last version it flashed or unknown.

### Which boards get firmware updates

Boards whose Wi-Fi/Bluetooth module can be updated with arduino-fwuploader, such as the **UNO R4 WiFi**, **Nano 33 IoT**, **Nano RP2040 Connect**, **MKR WiFi 1010** and **MKR 1000**. Other boards get core updates only.

## Turning checks off

In Preferences → Environment & Packages, enable Board update to check at startup and on connection. This setting is saved.

Choose Check for update to check now, even when automatic checks are off.

In **Preferences** ([[Ctrl+,]]):

| Setting | Default |
|---|---|
| *Check for lowlvl-cli updates* | off |
| *Board update* | off |
| *Board update check every* | 12 h |

Or start with `lowlvl-cli --offline` to skip all checks for that session.

## What the checks send

Nothing about you or your code. The lowlvl-cli check asks GitHub for the latest release's version number. The board check is done by arduino-cli and arduino-fwuploader, which download their public package lists. There's no telemetry, account or tracking. Failures are written to the log in `logs/`.

## After a successful update

The CLI closes serial readers, stops child jobs and restores the terminal before relaunching. On macOS, Linux over SSH and headless Linux it replaces the running process. Local Linux desktops try a new terminal first. Windows tries Windows Terminal inside a WT session and falls back to a new console. The parent shell remains available.

ESP32 checks share a short per-core cooldown in `cache/update-checks.toml`. Esc cancels a core download. Keep the cable connected during a firmware flash. Check for update in Preferences runs a manual check.
