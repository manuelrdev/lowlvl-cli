---
title: Workspace preferences
nav: Workspace preferences
description: Preferences opens on the left. Use ↑ and ↓ to browse, → to enter settings and ← to return. Press Enter or Space, or click to change a value. Press / to search.
---
```text
Ctrl+, / Cmd+,    ↑ ↓    →    Enter / Space
Text Editor → syntax, indentation, format, clangd, errors, split
Appearance → Live Theme Picker → ↑ ↓ preview → Enter apply / Esc revert
Braille Plotter → Minimal / Advanced, Baud rate match (Auto / Manual), Plotter baud rate
Embedded & Probes → serial baud, USB, SWD / JTAG, SVD, optimization
Environment & Packages → Environment Doctor / Library & Package Manager
Application → Check Update / Show update changelog on restart / Mouse clicks / Storage & Cleanup / Create Desktop Icon
              CPU + RAM / Shortcuts / About
```

![Workspace preferences](screenshots/preferences.png)

![Environment & Packages](screenshots/board-settings.png)

Choose Check for update to check the connected board now. Save your work before pressing Y. Board update complete. The IDE stays open. N or Esc defers it.

![Board updates](screenshots/board-update.png)

On Apple Silicon, R accepts Apple’s license, installs Rosetta 2 and retries the failed step. Esc cancels. If the update fails, choose Open Log and review the summary before sharing it.

![Rosetta 2](screenshots/rosetta.png)

![Application and updates](screenshots/application.png)

![About this installation](screenshots/about.png)

## What's New after an update

**Mouse clicks** switches mouse capture on or off. When it is off, your terminal selects text instead. **Storage & Cleanup** shows what board packages use on disk and removes what you select; see [My Boards & Storage Cleanup](wiki:features/storage-cleanup).

The first time you start a new version, a **What's New** window lists what changed in that version. It appears once per version and never on a first install. Close it with [[Enter]] or [[Esc]], or press [[D]] to stop showing it. To turn it back on, use **Preferences → Application → Show update changelog on restart**.

![What's New summary shown once after an update](screenshots/changelog.png)

```toml
[updates]
show_update_changelog = true          # false: never show What's New
last_seen_changelog_version = "1.2.0" # written for you
```
