---
title: Developer folder and source tree
nav: Developer folder and source tree
description: Keep sketches and configuration backed up. Some directories appear only after first use.
---
```text
LOWLVL_HOME = ~/Developer/lowlvl-cli  |  C:\Developer\lowlvl-cli
├── bin/                     lowlvl-cli, arduino-cli
├── config/config.toml       settings, recent projects
├── themes/                  custom TOML palettes
├── packages/
│   ├── installed.toml       managed IDs → SHA-256
│   └── <id>/                package.toml + tool.py
├── benchmark/               local measurement reports
├── sketches/                Arduino and native projects
│   └── libraries/           shared Arduino libraries
├── arduino-data/            Arduino CLI configuration, cores, indexes
├── toolchains/              optional cross compilers
├── tools/                   external utilities
├── cache/                   temporary downloads
├── logs/                    local diagnostics
└── installed-manifest.toml  installer file inventory

lowlvl-cli-src/
├── Cargo.toml + Cargo.lock  workspace and pinned dependencies
├── src/                     CLI entry point
├── crates/
│   ├── lowlvl-core/         configuration, lexer, keymap
│   ├── lowlvl-engine/       builds, serial, tool discovery
│   └── lowlvl-tui/          Ratatui workspace and input
├── packages/                optional tool sources
├── docs/wiki/               Markdown articles
├── docs/assets/             terminal captures
├── scripts/                 capture, build and test tools
├── website/                 static site, translations and generated wiki
├── .github/workflows/       CI, Pages and release
└── target/                  disposable Cargo build artifacts
```
