---
title: macOS Guide
description: Use /opt/homebrew/bin on Apple Silicon or /usr/local/bin on Intel. Try Cmd shortcuts in a compatible terminal. For a missing USB port, check System Information and use the chip vendor’s signed driver.
---

```text
ls /dev/cu.*
```

## lowlvl-desktop and lowlvl-sim

```sh
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --with-desktop --with-sim
```

The installer checks each app's SHA-256 and signature, then puts it in `/Applications`, or in `~/Applications` if that folder isn't writable.

**Downloaded with a browser?** The apps are signed but not notarized by Apple yet, so macOS blocks them the first time. Unpack the archive, then run this in the same folder:

```sh
xattr -cr lowlvl-sim.app lowlvl-desktop.app
```
