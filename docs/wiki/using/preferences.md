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
Environment & Packages → Environment Doctor / Packages
Application → Check Update / CPU + RAM / Shortcuts / About
```

![Workspace preferences](screenshots/preferences.png)

![Environment & Packages](screenshots/board-settings.png)

Choose Check for update to check the connected board now. Save your work before pressing Y. The CLI restarts after a successful update. N or Esc defers it.

![Board updates](screenshots/board-update.png)

On Apple Silicon, R accepts Apple’s license, installs Rosetta 2 and retries the failed step. Esc cancels. If the update fails, choose Open Log and review the summary before sharing it.

![Rosetta 2](screenshots/rosetta.png)

![Application and updates](screenshots/application.png)

![About this installation](screenshots/about.png)
