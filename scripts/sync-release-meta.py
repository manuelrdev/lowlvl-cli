#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Keep the version shown in public pages equal to the one in Cargo.toml.

Rewrites the download links and headings in website/index.html and README.md.
Benchmark results are never restamped: each keeps the version it was measured
on. Archive sizes and checksums exist only after a release, so older ones are
reported here and refreshed by `sync-benchmarks.py --release`.

Usage:
  python3 scripts/sync-release-meta.py           update the pages
  python3 scripts/sync-release-meta.py --check   exit 1 if a page is out of date
"""
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
NUMBER = r"\d+\.\d+\.\d+"
# (file, text before the version, text after it)
STAMPS = [
    ("website/index.html", r"/releases/download/v", r"/"),
    ("website/index.html", r"/lowlvl-(?:cli|desktop|sim)-", r"-(?:aarch64|x86_64)-"),
    ("website/index.html", r"Inside lowlvl-cli v", r"</h2>"),
    ("README.md", r"## Public test \(v", r"\)"),
]


def order(version):
    return tuple(map(int, version.split(".")))


def main():
    check = "--check" in sys.argv[1:]
    cargo = (ROOT / "Cargo.toml").read_text(encoding="utf8")
    version = re.search(rf'^version = "({NUMBER})"', cargo, re.M)[1]
    problems = [f"Cargo.toml: {name} depends on {found}, not {version}"
                for name, found in re.findall(rf'^(lowlvl-[\w-]+) = \{{.*version = "({NUMBER})"', cargo, re.M)
                if found != version]
    if "Cargo.toml" not in (ROOT / "scripts/build-wiki.py").read_text(encoding="utf8"):
        problems.append("scripts/build-wiki.py no longer reads the version from Cargo.toml")

    for name in dict.fromkeys(stamp[0] for stamp in STAMPS):
        path = ROOT / name
        old = text = path.read_text(encoding="utf8")
        for _, before, after in (stamp for stamp in STAMPS if stamp[0] == name):
            text, count = re.subn(rf"({before}){NUMBER}(?={after})", rf"\g<1>{version}", text)
            if not count:
                problems.append(f"{name}: nothing matches {before!r}")
        if text != old:
            if check:
                problems.append(f"{name}: shows another version than {version}")
            else:
                path.write_text(text, encoding="utf8")
                print(f"updated {name}")

    sizes = json.loads((ROOT / "scripts/release-sizes.json").read_text(encoding="utf8"))
    released = {asset["version"] for asset in sizes.values()}
    if len(released) != 1:
        problems.append(f"release-sizes.json mixes versions: {', '.join(sorted(released, key=order))}")
    elif order(*released) > order(version):
        problems.append(f"release-sizes.json is for {released.pop()}, newer than {version}")
    elif released != {version}:
        print(f"note: archive sizes are for {released.pop()}; after publishing {version}, "
              "run sync-benchmarks.py --release")
    for key, record in json.loads((ROOT / "website/assets/benchmarks.json").read_text(encoding="utf8"))["measurements"].items():
        if record["lowlvl_version"] != version:
            print(f"note: {key} was measured on {record['lowlvl_version']}")

    if problems:
        print("\n".join(problems), file=sys.stderr)
        print("run: python3 scripts/sync-release-meta.py", file=sys.stderr)
        return 1
    print(f"release version {version} is consistent")
    return 0


if __name__ == "__main__":
    sys.exit(main())
