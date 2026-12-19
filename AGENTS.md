
## Playground and terminal captures

Every PR or push that modifies the Rust TUI (`crates/lowlvl-tui`), version (`Cargo.toml`), keybindings, views, or features MUST update the website's interactive CLI playground (`website/`) and regenerate screenshots in the same commit.

Update the model and all eight translations. Run `python3 scripts/check-playground-parity.py --write`,
`python3 scripts/capture-studio.py`, `python3 scripts/build-wiki.py`,
`python3 scripts/check-playground-parity.py` and `node scripts/test-website-browser.js`.
Commit both image sets, the generated manifest and the generated wiki with the implementation.
