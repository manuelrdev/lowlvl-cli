---
title: Source Code Layout
description: What each folder of the lowlvl-cli source repository holds, for contributors.
---
This is the repository you get when you [build from source](wiki:support/source). For the folder an installed lowlvl-cli uses, see [Where Files Live](wiki:installation/developer-folder).

```text
lowlvl-cli-src/
├── Cargo.toml + Cargo.lock  workspace and pinned dependencies
├── src/                     CLI entry point
├── crates/
│   ├── lowlvl-core/         configuration, lexer, keymap
│   ├── lowlvl-engine/       builds, serial, tool discovery
│   ├── lowlvl-tui/          Ratatui workspace and input
│   ├── lowlvl-desktop/      the same IDE in its own window
│   ├── lowlvl-sim-core/     circuit solver and processor cores
│   ├── lowlvl-sim/          circuit simulator window
│   └── lowlvl-learn/        exercise checker of the roadmap
├── learn/                   roadmap exercises and solutions
├── packages/                optional tool sources
├── docs/wiki/               Markdown articles
├── docs/assets/             terminal captures
├── scripts/                 capture, build and test tools
├── website/                 static site, translations and generated wiki
├── .github/workflows/       CI, Pages and release
└── target/                  disposable Cargo build artifacts
```
