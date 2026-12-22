@AGENTS.md

## Mandatory Post-Push Disk Cleanup Policy (Keep Local Storage Minimal)

Local disk space on this machine is strictly guarded. **After EVERY `git push` to GitHub** (and after copying any needed `--release` binaries to `~/Developer/lowlvl-cli/bin/`):

1. **Verify Remote Sync First:**
   - Confirm `git status` is clean and all intended commits/tags are pushed to `origin/main` (or, for unfinished work-in-progress, pushed to the source-only backup branch `origin/lowlvl-cli-src` — NEVER push `target/`, `node_modules/`, or packaged release archives to Git).
2. **Automatically Purge All Regenerable Build Artifacts:**
   - Run `cargo clean` to remove `target/` (and remove any `target-*` directories).
   - Remove temporary packaging/staging artifacts inside the repo (`dist/`, `release-artifacts/`, `*.tar.gz`, `*.zip`, stray `.app` bundles, temp logs).
   - Remove repo-local `node_modules/` if installed solely for E2E checks (re-install on demand with `npm ci` when needed).
   - Run `git gc --prune=now` if `.git` grew noticeably during the session.
   - Clean Arduino staging archives (`arduino-cli cache clean`) if board packages were downloaded during testing.
3. **Never Leave > 500 MB of Build Cache Behind:**
   - At the end of every push/release turn, run `du -sh ~/Developer/lowlvl-cli-src` and include the final folder size in the summary message so the user can confirm their disk stays clean.
4. **Never Delete User Data:**
   - NEVER delete `~/Developer/lowlvl-cli/bin/`, user sketches/projects, `config.toml`, `my-boards.toml`, or any uncommitted/unpushed source files.
