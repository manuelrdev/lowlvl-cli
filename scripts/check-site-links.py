#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check every local link and asset in website/: the target file exists, any
#fragment names an element on that page, and nothing is root-absolute (the site
is served from /lowlvl-cli/ on GitHub Pages, so "/x" would leave it)."""

from __future__ import annotations

import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parent.parent / "website"


class Page(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.ids: set[str] = set()
        self.refs: list[tuple[int, str]] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        for name, value in attrs:
            if value is None:
                continue
            if name in ("id", "name"):
                self.ids.add(value)
            elif name in ("href", "src") or (tag == "use" and name == "xlink:href"):
                self.refs.append((self.getpos()[0], value))


def parse(path: Path) -> Page:
    page = Page()
    page.feed(path.read_text(encoding="utf-8"))
    return page


def target_file(page: Path, path: str) -> Path:
    resolved = (page.parent / unquote(path)).resolve()
    return resolved / "index.html" if path.endswith("/") or resolved.is_dir() else resolved


def main() -> int:
    pages = {p.resolve(): parse(p) for p in ROOT.rglob("*.html")}
    errors: list[str] = []
    checked = 0
    for path, page in sorted(pages.items()):
        rel = path.relative_to(ROOT)
        for line, ref in page.refs:
            url = urlsplit(ref)
            if url.scheme or ref.startswith("//") or ref.startswith(("mailto:", "data:")):
                continue
            checked += 1
            where = f"{rel}:{line}: {ref}"
            if url.path.startswith("/"):
                errors.append(f"{where}: root-absolute (breaks under /lowlvl-cli/)")
                continue
            target = target_file(path, url.path) if url.path else path
            if not target.is_relative_to(ROOT):
                errors.append(f"{where}: leaves website/")
                continue
            if not target.is_file():
                errors.append(f"{where}: {target.relative_to(ROOT)} does not exist")
                continue
            if url.fragment and target.suffix == ".html":
                ids = pages[target].ids if target in pages else parse(target).ids
                if unquote(url.fragment) not in ids:
                    errors.append(f"{where}: no #{url.fragment} on {target.relative_to(ROOT)}")
    readme = ROOT.parent / "README.md"
    body = readme.read_text(encoding="utf-8")
    for ref in [ref for _,ref in parse(readme).refs] + re.findall(r"\]\(([^)]+)\)", body):
        url = urlsplit(ref)
        if url.scheme or not url.path:
            continue
        checked += 1
        target = readme.parent / unquote(url.path)
        if not target.is_file():
            errors.append(f"README.md missing {ref}")
        elif url.fragment and target.suffix == ".md":
            headings = re.findall(r"^#+ (.+)$", target.read_text(encoding="utf-8"), re.M)
            if url.fragment not in [re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings]:
                errors.append(f"README.md missing anchor {ref}")
    for e in errors:
        print(e, file=sys.stderr)
    print(f"{checked} local links in README and {len(pages)} pages, {len(errors)} broken")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
