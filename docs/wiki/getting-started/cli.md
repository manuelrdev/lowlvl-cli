---
title: CLI Installer
description: Inspect the official installer before running it. On Unix, --yes accepts required components and --no-profile leaves shell startup files alone.
---

```text
curl -fsSL https://manuelrdev.github.io/lowlvl-cli/install.sh | sh -s -- --yes --no-profile

irm https://manuelrdev.github.io/lowlvl-cli/install.ps1 | iex

cargo install --locked --git https://github.com/manuelrdev/lowlvl-cli lowlvl-cli
```
