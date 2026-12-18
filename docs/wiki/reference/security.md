---
title: Security, Checksums & Minisign
nav: Security & Checksums
description: How lowlvl-cli protects your computer and your boards, and how to check that a download is genuine.
---
## How lowlvl-cli keeps you safe

| Area | What it does |
|---|---|
| **Memory safety** | written in Rust with `unsafe` code forbidden throughout, which rules out whole classes of crashes and exploits |
| **Running tools** | compilers, arduino-cli and uploaders are started directly with a fixed list of arguments, never through a shell, so a file or board name can't sneak in a command |
| **Cleaning up** | everything lowlvl-cli starts is stopped when its window closes or when you quit, including if the terminal window is closed or the system asks it to stop, so nothing keeps running in the background |
| **Network** | HTTPS only, with modern TLS (rustls), for update checks and downloads you ask for. No telemetry, no accounts |
| **Updates** | signed; the signature is checked before anything is replaced ([details](wiki:hardware/updates#what-makes-it-safe)) |
| **Themes** | color data only, max 64 KB, checked before saving; a theme can't run anything |
| **Your terminal** | control codes a board sends (cursor moves, window titles) are removed from the Serial Monitor, so a board can't take over your terminal |
| **Your rights** | nothing needs administrator access. On Linux, `sudo` is used only in the installer, only for the step it shows you, and only after you agree |

## Checking a download

Every release comes with two extra files:

| File | What it is |
|---|---|
| `checksums.txt` | the SHA-256 fingerprint of every archive in the release |
| `checksums.txt.minisig` | a signature over `checksums.txt`, made with the project's private release key |

The install script and the built-in updater do both checks for you. To check a manual download:

### 1. The fingerprint (SHA-256)

A SHA-256 is a 64-character fingerprint of a file. If even one byte changes, it's completely different. The website's download card shows the fingerprint for each archive, and you can click it to copy it.

::: tabs
@@ macOS
```sh
shasum -a 256 -c checksums.txt --ignore-missing
```

```output
lowlvl-cli-0.3.0-aarch64-apple-darwin.tar.gz: OK
```
@@ Windows
```powershell
Get-FileHash .\lowlvl-cli-0.3.0-x86_64-pc-windows-msvc.zip
```

```output
Algorithm  Hash
---------  ----
SHA256     4B9F2C0E…  (64 characters)
```

Compare the hash with the archive's line in `checksums.txt` (upper or lower case doesn't matter).
@@ Linux
```sh
sha256sum -c checksums.txt --ignore-missing
```

```output
lowlvl-cli-0.3.0-x86_64-unknown-linux-musl.tar.gz: OK
```
:::

A matching fingerprint proves the file is the one listed in `checksums.txt`. The next step proves `checksums.txt` itself came from the project.

### 2. The signature (minisign)

[minisign](https://jedisct1.github.io/minisign/) is a small, simple tool for signing files. lowlvl-cli's release key is a **post-quantum** key (SLH-DSA), so you need **minisign 2.0 or newer**. Older versions, such as Ubuntu's 0.11 package, can't read it.

Install it with `brew install minisign` on macOS, or from the [minisign releases page](https://github.com/jedisct1/minisign/releases) on Windows and Linux. Then, in the folder with the downloads:

```sh
minisign -Vm checksums.txt -x checksums.txt.minisig -P U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens
```

```output
Signature and comment signature verified
```

The release public key is:

```text title="minisign.pub"
untrusted comment: minisign2 public key BC7D25F6995A7279
U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens
```

It's also in `minisign.pub` at the root of the repository and in every release's notes. Getting the same key from two places is a good habit.

> [!CAUTION]
> If either check fails, **don't run the file**. Download it again from the [releases page](https://github.com/manuelrdev/lowlvl-cli/releases), and if it still fails, please report it.

### 3. Optional: built by this repository

Releases also carry GitHub build attestations. With the GitHub CLI you can confirm an archive was built by this repository's own CI:

```sh
gh attestation verify lowlvl-cli-*.tar.gz --repo manuelrdev/lowlvl-cli
```

## Safety with real hardware

> [!WARNING]
> lowlvl-cli uses the same upload tools as the Arduino IDE, through arduino-cli. As with any tool, **burning a bootloader, changing fuses or flashing the wrong board** can make a chip unusable until it's recovered with a programmer. Double-check the board and programmer before using *Burn Bootloader*. lowlvl-cli is provided "as is", without warranty; see the license and disclaimer in the repository.

## Reporting a security problem

Please don't open a public issue for security problems. Use GitHub's **private vulnerability reporting** on the repository (*Security → Report a vulnerability*), and include steps to reproduce.

## License

lowlvl-cli is licensed under **Apache-2.0**. It runs arduino-cli (GPL-3.0) and arduino-fwuploader (AGPL-3.0) as separate programs and never includes or links their code. The full list of the libraries built into lowlvl-cli, with their licenses, is in `THIRD_PARTY_LICENSES.md` in every release archive.
