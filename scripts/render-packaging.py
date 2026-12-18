#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Render Homebrew / AUR / RPM packaging files from packaging/templates/.

    python3 scripts/render-packaging.py                       # placeholders only
    python3 scripts/render-packaging.py --version 0.3.0 \\
        --checksums dist/checksums.txt [--source-sha256 HEX] [--out DIR]

Without --out the rendered files replace the committed copies
(Formula/lowlvl-cli.rb, packaging/aur/PKGBUILD, packaging/aur-bin/PKGBUILD,
packaging/fedora/lowlvl-cli.spec). Standard library only.
"""
import argparse
import datetime
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUTPUTS = {
    "lowlvl-cli.rb.in": "Formula/lowlvl-cli.rb",
    "PKGBUILD.in": "packaging/aur/PKGBUILD",
    "PKGBUILD-bin.in": "packaging/aur-bin/PKGBUILD",
    "lowlvl-cli.spec.in": "packaging/fedora/lowlvl-cli.spec",
}
PENDING = "0" * 64  # replaced by the release workflow; brew/makepkg reject it


def cargo_field(name: str) -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(rf'^{name} = (.+)$', text, re.M)
    if not m:
        sys.exit(f"Cargo.toml has no {name}")
    return m.group(1).strip().strip("[]").strip('"')


def parse_checksums(path: pathlib.Path, version: str) -> dict:
    sums = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        parts = line.split()
        if len(parts) != 2 or not re.fullmatch(r"[0-9a-f]{64}", parts[0]):
            continue
        m = re.fullmatch(rf"lowlvl-cli-{re.escape(version)}-(.+)\.(?:tar\.gz|zip)", parts[1].lstrip("*"))
        if m:
            sums[m.group(1)] = parts[0]
    return sums


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--version", default=None)
    ap.add_argument("--checksums", type=pathlib.Path)
    ap.add_argument("--source-sha256", default=None)
    ap.add_argument("--out", type=pathlib.Path)
    args = ap.parse_args()

    version = (args.version or cargo_field("version")).lstrip("v")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.]+)?", version):
        sys.exit(f"invalid version {version!r}")
    repo = cargo_field("repository").removeprefix("https://github.com/")
    owner = repo.split("/")[0]
    name = cargo_field("authors")
    sums = parse_checksums(args.checksums, version) if args.checksums else {}
    source_sha = args.source_sha256 or PENDING
    if not re.fullmatch(r"[0-9a-f]{64}", source_sha):
        sys.exit("--source-sha256 must be 64 lowercase hex digits")

    def sha(match: re.Match) -> str:
        target = match.group(1)
        if args.checksums and target not in sums:
            sys.exit(f"checksums.txt has no archive for {target}")
        return sums.get(target, PENDING)

    for template, dest in OUTPUTS.items():
        text = (ROOT / "packaging/templates" / template).read_text(encoding="utf-8")
        text = re.sub(r"@SHA256:([a-z0-9_-]+)@", sha, text)
        text = (
            text.replace("@VERSION@", version)
            .replace("@REPO@", repo)
            .replace("@OWNER@", owner)
            .replace("@NAME@", name)
            .replace("@SOURCE_SHA256@", source_sha)
            .replace("@RPM_DATE@", datetime.date.today().strftime("%a %b %d %Y"))
        )
        leftover = re.findall(r"@[A-Z0-9_:-]+@", text)
        if leftover:
            sys.exit(f"{template}: unreplaced tokens {leftover}")
        out = (args.out / pathlib.Path(dest).name if args.out else ROOT / dest)
        if args.out and template == "PKGBUILD-bin.in":
            out = args.out / "PKGBUILD-bin"
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(text, encoding="utf-8")
        print(out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
