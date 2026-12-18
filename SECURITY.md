# Security policy

## Supported versions

Only the latest release gets security fixes. `lowlvl-cli --update` (or your
package manager) moves you to it.

## Reporting a vulnerability

Please **do not open a public issue**. Report privately through GitHub:
**Security → Report a vulnerability** on
https://github.com/manuelrdev/lowlvl-cli/security/advisories/new

Include the version (`lowlvl-cli --version`), your OS and terminal, and steps
to reproduce. You should get a reply within 7 days. Fixes are released as soon
as they're ready, and credited in the advisory unless you prefer otherwise.

## In scope

- Code execution or shell injection through project files (`lowlvl.toml`,
  `platformio.ini`, sketches), themes, serial data, LSP or arduino-cli output.
- Bypassing the updater's signature or checksum verification, or making it write
  outside its own executable.
- Theme downloads escaping the themes folder or the size limit.
- Terminal escape injection from serial devices that survives sanitizing.
- Anything that makes lowlvl-cli need, or obtain, elevated privileges.

Bugs in arduino-cli, clangd, compilers or board cores should go to those
projects. lowlvl-cli only runs them.

## Design

The security model is described in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (*Security checklist*). Key points:
`#![forbid(unsafe_code)]` everywhere; subprocesses only with argument arrays;
HTTPS-only rustls networking; data-only themes capped at 64 KiB; and release
checksums signed with minisign 2 using a post-quantum (SLH-DSA) key, with the
public key compiled into the binary and published in `minisign.pub`. Release archives also carry GitHub build provenance
attestations (`gh attestation verify`).
