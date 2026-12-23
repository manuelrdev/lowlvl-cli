# Publishing and releasing (maintainers)

## 1. One-time setup

### Fill in your identity and release key

Install [minisign](https://jedisct1.github.io/minisign/) 2.0 or newer
(`brew install minisign`). Then create the release signing key **outside the
repository**. minisign 2 creates a post-quantum SLH-DSA key (public key starting
`U0`) by default. lowlvl-cli also accepts a classic Ed25519 key (`RW…`, made
with `-E`), which older minisign versions can verify by hand:

```sh
mkdir -p ~/.minisign
minisign -G -p ~/.minisign/lowlvl-cli.pub -s ~/.minisign/lowlvl-cli.key
```

Back up `lowlvl-cli.key` and its password somewhere safe. If they're lost,
existing installs can't verify future updates. Replace the placeholders in
every file:

```sh
scripts/set-identity.sh --github-user <you> --name "<Your Name or handle>" \
    --minisign-pub ~/.minisign/lowlvl-cli.pub
python3 scripts/render-packaging.py
cargo test --workspace
```

This puts your user name in URLs, `Cargo.toml`, `NOTICE`, the installers and
the website. It also pins the public key in
`crates/lowlvl-engine/src/updater.rs` and the installers, and writes
`minisign.pub`. The self-updater stays disabled in any build that still
contains placeholders.

### Create the GitHub repository

```sh
git init -b main            # skip if the folder is already a repository
git add -A
git commit -m "lowlvl-cli 0.1.0"
gh repo create <you>/lowlvl-cli --public --source=. --remote=origin --push \
    --description "Ultra-lightweight keyboard-driven terminal IDE for Arduino and C/C++" \
    --homepage "https://<you>.github.io/lowlvl-cli/"
gh repo edit <you>/lowlvl-cli --add-topic arduino,tui,rust,embedded,cpp,esp32,platformio,serial-monitor
```

### Secrets, Pages and security settings

```sh
gh secret set MINISIGN_SECRET_KEY < ~/.minisign/lowlvl-cli.key
gh secret set MINISIGN_PASSWORD          # paste the key's password when prompted
# Optional: Apple Developer ID signing and notarization of the macOS apps.
# Without these, scripts/sign-macos.sh seals the apps with an ad-hoc signature.
base64 -i DeveloperID.p12 | gh secret set APPLE_SIGNING_CERT_P12
gh secret set APPLE_SIGNING_CERT_PASSWORD
gh secret set APPLE_NOTARY_KEY < AuthKey_XXXX.p8
gh secret set APPLE_NOTARY_KEY_ID
gh secret set APPLE_NOTARY_ISSUER
gh api -X POST repos/<you>/lowlvl-cli/pages -f build_type=workflow
gh api -X PUT repos/<you>/lowlvl-cli/private-vulnerability-reporting
gh workflow run pages.yml
```

The site goes live at `https://<you>.github.io/lowlvl-cli/` and redeploys on
every push to `main` that touches `website/` or the install scripts.
Recommended: protect `main` and require the **CI** checks to pass
(*Settings → Branches*).

## 2. Cutting a release

1. Update `version` in the root `Cargo.toml` (`[workspace.package]` and the
   `lowlvl-*` path dependencies), then run `cargo check` to refresh
   `Cargo.lock`, and `python3 scripts/sync-release-meta.py` to update the
   version in the website and the README.
2. Move the `[Unreleased]` notes in `CHANGELOG.md` under a new `## [X.Y.Z]`
   heading and update the comparison links.
3. Dry run (builds, signs and packages everything without publishing):

   ```sh
   gh workflow run release.yml -f dry_run=true
   gh run watch
   gh run download --name release-dry-run
   ```

4. Commit, tag and push. The tag must equal `v` + the Cargo version:

   ```sh
   git commit -am "Release X.Y.Z"
   git tag -a vX.Y.Z -m "lowlvl-cli X.Y.Z"
   git push origin main vX.Y.Z
   gh run watch
   ```

The **Release** workflow:

- builds 7 targets (`x86_64-pc-windows-msvc`, `aarch64-apple-darwin`,
  `x86_64-apple-darwin`, `x86_64`/`aarch64-unknown-linux-gnu` on Ubuntu
  22.04 for glibc 2.35 compatibility, and static `x86_64`/`aarch64-unknown-linux-musl`);
- smoke-tests each binary, packages it with `scripts/package.sh`, and adds a
  GitHub build-provenance attestation;
- writes `checksums.txt`, signs it with minisign 2 (installed from Homebrew,
  since Ubuntu's minisign can't use SLH-DSA keys), and verifies the signature
  against the key pinned in `updater.rs`, so a mismatched key fails the
  release instead of breaking updates;
- renders the Homebrew formula, AUR PKGBUILDs and RPM spec with the real
  checksums, attaches them, and publishes the release with the matching
  CHANGELOG section as notes.

## 3. After the release

Refresh the archive sizes and checksums shown on the website. The Pages
workflow does this for the live site on every deploy; this updates the copy in
the repository:

```sh
python3 scripts/sync-benchmarks.py --release
python3 scripts/build-wiki.py
```

Update the committed packaging files with the new checksums:

```sh
gh release download vX.Y.Z -p checksums.txt -D /tmp/rel
src=$(curl -fsSL https://github.com/<you>/lowlvl-cli/archive/refs/tags/vX.Y.Z.tar.gz | sha256sum | cut -d' ' -f1)
python3 scripts/render-packaging.py --version X.Y.Z --checksums /tmp/rel/checksums.txt --source-sha256 "$src"
git commit -am "Packaging for X.Y.Z" && git push
```

Homebrew users get the update from `Formula/lowlvl-cli.rb` on the next
`brew update`.

**AUR** (needs an AUR account with your SSH key):

```sh
git clone ssh://aur@aur.archlinux.org/lowlvl-cli-bin.git /tmp/aur-bin
cp packaging/aur-bin/PKGBUILD /tmp/aur-bin/
cd /tmp/aur-bin && makepkg --printsrcinfo > .SRCINFO && makepkg -f   # test build
git add PKGBUILD .SRCINFO && git commit -m "Update to X.Y.Z" && git push
```

Repeat with `lowlvl-cli.git` and `packaging/aur/PKGBUILD` for the source
package.

**Fedora COPR:** create a project once (`copr-cli create lowlvl-cli --chroot
fedora-rawhide-x86_64 --chroot fedora-41-x86_64 --enable-net on`). Then, for
each release: `copr-cli buildscm lowlvl-cli --clone-url
https://github.com/<you>/lowlvl-cli --spec packaging/fedora/lowlvl-cli.spec
--commit vX.Y.Z`.

## 4. If the signing key is compromised

1. Create a new key pair and run `scripts/set-identity.sh --minisign-pub …`
   with the new public key. Update the secrets.
2. Release a new version **signed with the old key** if you still trust it, so
   existing installs can update to a binary that pins the new key.
3. If the old key can't be trusted, publish an advisory telling users to
   reinstall manually and verify against the new `minisign.pub`.

## Screenshots and demo

See [assets/README.md](assets/README.md).
