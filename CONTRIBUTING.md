# Contributing to lowlvl-cli

Thanks for helping. Bug reports, board-map entries, themes, docs and code are
all welcome.

## Ground rules

- **Clean-room only.** Never copy code from GPL/AGPL projects (arduino-cli,
  arduino-language-server, Arduino IDE, PlatformIO's GPL parts, GCC, ...),
  including "just a regex" or a parsing table. Work from public documentation
  and observed behavior. External tools are run as processes, never linked.
- **No `unsafe`.** Every crate has `#![forbid(unsafe_code)]`.
- **No shells.** Start processes with `Command::new` and argument arrays only.
- **Keep it light.** New dependencies need a reason: compare binary size,
  startup time and idle memory before and after. Licenses must pass
  `cargo deny`.
- Every Rust file starts with `// SPDX-License-Identifier: Apache-2.0`.
- By contributing, you agree your contribution is licensed under Apache-2.0
  (section 5 of the license).

## Setup

```sh
git clone https://github.com/manuelrdev/lowlvl-cli
cd lowlvl-cli
cargo run -- --doctor
cargo run                          # the TUI
```

Rust 1.89+ is required (`rustup update`).

## Before opening a pull request

The same gates run in CI on Linux, macOS and Windows:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check                   # cargo install --locked cargo-deny
cargo audit                        # cargo install --locked cargo-audit
sh scripts/check-forbid-unsafe.sh
sh scripts/check-license-hygiene.sh
```

If you change dependencies, regenerate the license list:
`python3 scripts/third-party-licenses.py > THIRD_PARTY_LICENSES.md`.

If you change default keys or themes, regenerate the generated files:
`LOWLVL_BLESS=1 cargo test -p lowlvl-core --test registry`, then commit
`docs/KEYBINDINGS.md` and `website/assets/themes.json`.

## Where things go

| Change | Place |
|---|---|
| Parsers, manifests, themes, keymap (pure logic, unit-testable) | `crates/lowlvl-core` |
| Processes, serial, LSP, network, filesystem | `crates/lowlvl-engine` |
| UI, windows, key handling | `crates/lowlvl-tui` |
| PlatformIO board id → FQBN | `crates/lowlvl-core/src/manifest/boardmap.toml` (keep sorted) |
| Learning Roadmap exercises | `learn/` (see [learn/CONTRIBUTING.md](learn/CONTRIBUTING.md)) |
| Community themes | `themes/` (see [themes/README.md](themes/README.md)) |

Parsers get unit tests with real tool output, and property tests where input
is untrusted (serial data, LSP, `platformio.ini`). UI changes should keep the
TestBackend render tests passing; add one for new views.

## Reporting bugs

Describe how to reproduce the problem and give your platform, app version and
board model. Keep raw logs and Doctor output private. If you want to include
diagnostics, run `lowlvl-cli --bug-report`, review the file and share only the
parts you consent to publish. Security issues: see [SECURITY.md](SECURITY.md).

## Playground and terminal captures

Every PR or push that modifies the Rust TUI (`crates/lowlvl-tui`), version (`Cargo.toml`), keybindings, views, or features MUST update the website's interactive CLI playground (`website/`) and regenerate screenshots in the same commit.

Update the model and all eight translations. Run `python3 scripts/check-playground-parity.py --write`,
`python3 scripts/capture-studio.py`, `python3 scripts/build-wiki.py`,
`python3 scripts/check-playground-parity.py` and `node scripts/test-website-browser.js`.
Commit both image sets, the generated manifest and the generated wiki with the implementation.
