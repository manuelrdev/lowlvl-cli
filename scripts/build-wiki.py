#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Build the lowlvl-cli wiki (website/wiki/) from docs/wiki/**/*.md.

Standard library only. The Markdown dialect is small on purpose:

  ## / ### headings      paragraphs, `code`, **bold**, *em*, [[Ctrl+K]] keys
  - / 1. lists           | pipe | tables |
  ```lang  copyable code (optional: ```sh title="install.sh")
  ```output              output only (no Copy button)
  > [!NOTE] / [!TIP] / [!WARNING] / [!CAUTION]  callouts (optional title after)
  ::: tabs  /  @@ Label  /  :::                   tabbed panels (OS pickers)
  :::predict, lab …      blocks for docs/wiki/learn/, see scripts/wiki_learn.py
  ![text](schematics/id.svg)    a drawing from docs/wiki/assets/schematics/
  [text](wiki:group/page#frag)  link to another wiki page
  [text](site:#playground)      link to the main website
  {{bench:cli-rss}}             a number from website/assets/benchmarks.json

Usage:
  python3 scripts/build-wiki.py           write website/wiki/, and the benchmark numbers
                                          in website/index.html and README.md
  python3 scripts/build-wiki.py --check   exit 1 if website/wiki/ is out of date
"""
from __future__ import annotations

import html
import json
import re
import sys
from pathlib import Path

import bench_values
import wiki_learn

ROOT = Path(__file__).resolve().parent.parent
VERSION = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(encoding="utf8"), re.M)[1]
SRC = ROOT / "docs" / "wiki"
SCHEMATICS = SRC / "assets" / "schematics"
OUT = ROOT / "website" / "wiki"
REPO = "manuelrdev/lowlvl-cli"
LAST_UPDATED = "2026-12-23"

# The sidebar. A page's address is its path here, whatever section shows it, so
# pages can move between sections without breaking links.
NAV = [
    ("start-here", "Start Here", [
        "getting-started/quick-start", "getting-started/why",
        ("Installation", [
            "installation/requirements", "installation/install",
            "installation/macos", "installation/windows", "installation/linux",
            "getting-started/interactive", "getting-started/cli", "installation/offline",
            "reference/security", "support/source", "installation/components"]),
        "getting-started/faq", "getting-started/navigation-guide"]),
    ("roadmap", "Learning Roadmap", [
        "roadmap/start", "roadmap/engineering-playbook", "guides/circuit-simulator",
        ("Electronics Foundations & Bench Mastery", ["roadmap/level-1", "roadmap/level-2"]),
        ("Digital Logic & Embedded C/C++", ["roadmap/level-3", "roadmap/level-4"]),
        ("Microcontrollers & Arduino", ["roadmap/level-5", "roadmap/level-6"]),
        ("Interfacing & Protocols", ["roadmap/level-7"]),
        ("Processors & RISC-V", ["roadmap/level-8"]),
        ("Firmware Architecture & Capstone", ["roadmap/level-9", "roadmap/level-10"]),
        ("Reference & Extra Labs", [
            "reference/language-reference", "guides/stm32-arm-programming", "guides/braille-plotter",
            "guides/programming-start", "guides/embedded-examples"])]),
    ("using", "Using lowlvl-cli", [
        ("Editions & Interface", [
            "guides/introduction", "features/editions", "using/home-screen", "using/keybindings",
            "using/themes", "using/preferences", "using/sdk-errors"]),
        ("Boards & Hardware", [
            "hardware/boards-drivers", "guides/board-hardware-essentials", "using/serial",
            "hardware/updates", "hardware/platformio"]),
        ("Packages & Storage", [
            "packages/modules", "packages/creating-packages", "features/storage-cleanup"]),
        ("Diagnostics & Benchmarks", [
            "reference/doctor", "features/updater-benchmarks",
            "installation/developer-folder", "reference/folder-structure"])]),
    ("cpp-rtos", "C/C++ & RTOS", [
        "guides/cpp-ide-guide", "guides/rtos-overview", "guides/rtos-board-catalog",
        "guides/rtos-freertos", "guides/rtos-zephyr", "guides/rtos-qnx", "guides/rtos-vxworks"]),
    ("support", "Support", ["support/report", "guides/updates-and-feedback"]),
    ("policy", "Policy", ["policy/privacy", "policy/terms", "policy/repository",
                          "policy/trademark", "policy/community"]),
]

# Older pages whose topics the roadmap or the language reference covers better.
# They keep their address and stay searchable, and point to the newer page.
UNLISTED = ["guides/programming-guide", "guides/learn-electronics", "reference/arduino-language"]


# Lessons are written in English only (front matter "translate: no"). Their
# title and everything around them is translated like any other page.
ENGLISH_ONLY = re.compile(r"roadmap/(level-\d+|engineering-playbook)/")


def category(page) -> str:
    """What a page is for, shown in the search results."""
    if page.lesson or ENGLISH_ONLY.fullmatch(page.path):
        return "lesson"
    if page.group in ("support", "policy") or page.slug == "faq":
        return "support"
    if page.group == "reference" or page.slug in ("keybindings", "editions", "updater-benchmarks", "rtos-board-catalog"):
        return "reference"
    return "howto"


def paths(items):
    for item in items:
        if isinstance(item, tuple):
            yield from paths(item[1])
        else:
            yield item


BENCH = bench_values.load()


def front_matter(text: str, path: Path) -> tuple[dict, str]:
    """`key: value` lines. A value may be a ["list"], or a list of `  - "…"` lines."""
    if not text.startswith("---\n"):
        sys.exit(f"{path}: missing front matter")
    end = text.index("\n---\n", 4)
    meta, key = {}, ""
    for line in text[4:end].splitlines():
        if line.startswith("  - "):
            if not isinstance(meta.get(key), list):
                sys.exit(f"{path}: a list item needs a `key:` line above it")
            meta[key].append(line[4:].strip().strip('"'))
        elif line.strip():
            key, v = (x.strip() for x in line.split(":", 1))
            meta[key] = json.loads(v) if v.startswith("[") else v.strip('"') if v else []
    if "title" not in meta:
        sys.exit(f"{path}: front matter needs a title")
    return meta, text[end + 5 :]


LESSONS = wiki_learn.load(SRC / "learn", front_matter)
NAV.insert(1, ("learn", "Guided Learning", [
    (g["title"], [f"learn/{m['id']}" for m in g["lessons"]]) for g in wiki_learn.modules(LESSONS)]))

CALLOUTS = {
    "NOTE": ("note", "Note", "i"),
    "TIP": ("tip", "Tip", "✓"),
    "WARNING": ("warning", "Warning", "!"),
    "CAUTION": ("caution", "Caution", "✕"),
}


# --------------------------------------------------------------------------- pages
class Page:
    def __init__(self, group: str, group_title: str, slug: str):
        self.group, self.group_title, self.slug = group, group_title, slug
        self.src = SRC / group / f"{slug}.md"
        text = self.src.read_text(encoding="utf-8")
        self.meta, body = front_matter(text, self.src)
        self.body = bench_values.expand(body, BENCH)
        # one title for the sidebar, the heading, the pager and the search
        self.title = self.meta["title"]
        if "nav" in self.meta:
            sys.exit(f"{self.src}: use only title, so that the sidebar and the heading agree")
        self.description = self.meta.get("description", "")
        self.lesson = next((m for m in LESSONS if group == "learn" and m["id"] == slug), None)
        if self.lesson:
            self.meta, self.description = self.lesson, "; ".join(self.lesson["objectives"]) + "."
        self.path = f"{group}/{slug}/"  # relative to the wiki root
        self.translate = self.meta.get("translate", "yes") != "no"
        if not self.translate and not ENGLISH_ONLY.fullmatch(self.path):
            sys.exit(f"{self.src}: only roadmap lessons may set translate: no")


def slugify(s: str) -> str:
    s = re.sub(r"<[^>]+>", "", s)
    s = re.sub(r"[`*\[\]]", "", s).lower()
    s = re.sub(r"[^a-z0-9]+", "-", s).strip("-")
    return s or "section"


# --------------------------------------------------------------------------- inline
def rel(from_path: str, to_path: str) -> str:
    depth = from_path.count("/")
    return "../" * depth + to_path


def inline(text: str, page_path: str, known: set[str]) -> str:
    codes: list[str] = []

    def keep_code(m: re.Match) -> str:
        codes.append(f'<code translate="no">{html.escape(m.group(1), quote=False)}</code>')
        return f"\x00{len(codes) - 1}\x00"

    text = re.sub(r"`([^`]+)`", keep_code, text)
    text = html.escape(text, quote=False)

    def kbd(m: re.Match) -> str:
        parts = m.group(1).split("+")
        if not all(parts):  # the key itself is "+"
            return f"<kbd>{m.group(1)}</kbd>"
        return "+".join(f"<kbd>{p}</kbd>" for p in parts)

    text = re.sub(r"\[\[([^\]]+)\]\]", kbd, text)

    def link(m: re.Match) -> str:
        label, url = m.group(1), m.group(2)
        ext = False
        if url.startswith("wiki:"):
            target = url[5:]
            frag = ""
            if "#" in target:
                target, frag = target.split("#", 1)
                frag = "#" + frag
            target = target.strip("/")
            if target and target + "/" not in known:
                sys.exit(f"{page_path}: broken wiki link {url}")
            href = rel(page_path, (target + "/" if target else "")) + frag
            if href == "":
                href = "./"
        elif url.startswith("site:"):
            href = rel(page_path, "../") + html.unescape(url[5:])  # escaped again below
        elif url.startswith("https://"):
            href, ext = url, True
        elif url.startswith("#"):
            href = url
        else:
            sys.exit(f"{page_path}: unsupported link {url}")
        attrs = ' rel="noopener" class="ext"' if ext else ""
        return f'<a href="{html.escape(href)}"{attrs}>{label}</a>'

    text = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", link, text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"(?<![\w*])\*([^*\s][^*]*)\*(?![\w*])", r"<em>\1</em>", text)
    return re.sub(r"\x00(\d+)\x00", lambda m: codes[int(m.group(1))], text)


def plain(text: str) -> str:
    text = re.sub(r"\[\[([^\]]+)\]\]", r"\1", text)
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    return re.sub(r"[`*]", "", text)


# --------------------------------------------------------------------------- blocks
class Renderer:
    def __init__(self, page: Page, known: set[str]):
        self.page = page
        self.known = known
        self.toc: list[tuple[int, str, str]] = []
        self.sections: list[dict] = []  # for search
        self.ids: set[str] = set()
        self.tab_group = 0

    def il(self, s: str) -> str:
        return inline(s, self.page.path, self.known)

    def add_text(self, s: str) -> None:
        if not self.sections:
            self.sections.append({"s": "", "id": "", "x": []})
        self.sections[-1]["x"].append(plain(s))

    def render(self, md: str) -> str:
        return self.blocks(md.split("\n"))

    def blocks(self, lines: list[str]) -> str:
        out: list[str] = []
        i = 0
        n = len(lines)
        while i < n:
            line = lines[i]
            st = line.strip()
            if not st:
                i += 1
                continue
            if st == "<!-- board-cards -->":
                site = (ROOT / "website/index.html").read_text(encoding="utf8")
                out.append(site.split("<!-- boards:start -->")[1].split("<!-- boards:end -->")[0])
                i += 1
                continue
            image = re.fullmatch(r"!\[([^]]+)\]\((screenshots|sim)/([a-z-]+)\.png\)", st)
            if image:
                caption, folder, name = image.groups()
                src = rel(self.page.path, f"../assets/{folder}/{name}.png")
                label = html.escape(caption)
                # the size keeps the space free while the picture loads
                png = (ROOT / f"website/assets/{folder}/{name}.png").read_bytes()
                width, height = (int.from_bytes(png[i:i + 4], "big") for i in (16, 20))
                out.append(f'<figure class="screen"><img src="{src}" alt="{label}" width="{width}" height="{height}"><figcaption>{label}</figcaption></figure>')
                i += 1
                continue
            schematic = re.fullmatch(r"!\[([^]]+)\]\(schematics/([a-z0-9-]+)\.svg\)", st)
            if schematic:
                # inline, so that the lines take the colour of the theme
                svg = (SCHEMATICS / f"{schematic[2]}.svg").read_text(encoding="utf8").strip()
                href = rel(self.page.path, f"assets/schematics/{schematic[2]}.svg")
                out.append(f'<figure class="schematic">{svg}<figcaption>{html.escape(schematic[1])}. '
                           f'<a href="{href}">Open the drawing alone</a></figcaption></figure>')
                i += 1
                continue
            # fenced code
            m = re.match(r"^```(\w*)\s*(?:title=\"([^\"]*)\")?\s*$", st)
            if m:
                lang, title = m.group(1) or "text", m.group(2)
                j = i + 1
                body = []
                while j < n and lines[j].strip() != "```":
                    body.append(lines[j])
                    j += 1
                if j >= n:
                    sys.exit(f"{self.page.src}: unclosed code fence")
                out.append(self.code(lang, title, "\n".join(body)))
                i = j + 1
                continue
            # tabs
            if st == "::: tabs":
                j = i + 1
                panels: list[tuple[str, list[str]]] = []
                while j < n and lines[j].strip() != ":::":
                    if lines[j].startswith("@@ "):
                        panels.append((lines[j][3:].strip(), []))
                    elif panels:
                        panels[-1][1].append(lines[j])
                    j += 1
                out.append(self.tabs(panels))
                i = j + 1
                continue
            # headings
            m = re.match(r"^(#{2,4})\s+(.*)$", st)
            if m:
                level = len(m.group(1))
                out.append(self.heading(level, m.group(2)))
                i += 1
                continue
            # callout
            if st.startswith(">"):
                j = i
                body = []
                while j < n and lines[j].strip().startswith(">"):
                    body.append(re.sub(r"^\s*> ?", "", lines[j]))
                    j += 1
                out.append(self.callout(body))
                i = j
                continue
            # table
            if st.startswith("|") and i + 1 < n and re.match(r"^\|[\s:|-]+\|$", lines[i + 1].strip()):
                j = i
                rows = []
                while j < n and lines[j].strip().startswith("|"):
                    rows.append(lines[j].strip())
                    j += 1
                out.append(self.table(rows))
                i = j
                continue
            # list
            if re.match(r"^(- |\d+\. )", st):
                ordered = bool(re.match(r"^\d+\. ", st))
                items: list[list[str]] = []
                indent = 2
                j = i
                while j < n:
                    l2 = lines[j]
                    if re.match(r"^(- |\d+\. )", l2.strip()) and not l2.startswith("  "):
                        indent = len(re.match(r"^(- |\d+\. )", l2.strip()).group(1))
                        items.append([re.sub(r"^(- |\d+\. )", "", l2.strip())])
                    elif l2.startswith("  ") and l2.strip() and items:
                        items[-1].append(re.sub(r"^ {1,%d}" % indent, "", l2))
                    elif not l2.strip():
                        # blank line: the list continues only if the next line is an item
                        k = j + 1
                        if k < n and re.match(r"^(- |\d+\. )", lines[k].strip()) and not lines[k].startswith("  "):
                            j += 1
                            continue
                        if k < n and lines[k].startswith("  ") and items:
                            items[-1].append("")
                            j += 1
                            continue
                        break
                    else:
                        break
                    j += 1
                tag = "ol" if ordered else "ul"
                lis = []
                for it in items:
                    if any(re.match(r"^(```|- |\d+\. )", x.strip()) for x in it[1:]) or "" in it:
                        lis.append(f"<li>{self.blocks(it)}</li>")
                    else:
                        t = " ".join(x.strip() for x in it)
                        self.add_text(t)
                        lis.append(f"<li>{self.il(t)}</li>")
                first = re.match(r"^(\d+)\. ", st)
                start = f' start="{first.group(1)}"' if first and first.group(1) != "1" else ""
                out.append(f"<{tag}{start}>\n" + "\n".join(lis) + f"\n</{tag}>")
                i = j
                continue
            # definition list: a line, then lines starting with ": "
            if i + 1 < n and lines[i + 1].startswith(": "):
                j = i
                pairs = []
                while j + 1 < n and lines[j].strip() and lines[j + 1].startswith(": "):
                    term = lines[j].strip()
                    k = j + 1
                    d = [lines[k][2:].strip()]
                    k += 1
                    while k < n and lines[k].startswith("  ") and lines[k].strip():
                        d.append(lines[k].strip())
                        k += 1
                    pairs.append((term, " ".join(d)))
                    while k < n and not lines[k].strip():
                        k += 1
                    j = k
                    if not (j + 1 < n and lines[j + 1].startswith(": ")):
                        break
                for t, d in pairs:
                    self.add_text(t + " " + d)
                out.append("<dl>" + "".join(f"<dt>{self.il(t)}</dt><dd>{self.il(d)}</dd>" for t, d in pairs) + "</dl>")
                i = j
                continue
            # paragraph
            j = i
            para = []
            while j < n and lines[j].strip() and not re.match(r"^(```|#{2,4} |> |\||- |\d+\. |::: )", lines[j].strip()):
                para.append(lines[j].strip())
                j += 1
            if not para:
                sys.exit(f"{self.page.src}: can't parse line {i + 1}: {line!r}")
            t = " ".join(para)
            self.add_text(t)
            out.append(f"<p>{self.il(t)}</p>")
            i = j
        return "\n".join(out)

    def heading(self, level: int, text: str) -> str:
        base = slugify(text)
        hid, k = base, 2
        while hid in self.ids:
            hid, k = f"{base}-{k}", k + 1
        self.ids.add(hid)
        if level <= 3:
            self.toc.append((level, hid, self.il(text)))
            self.sections.append({"s": plain(text), "id": hid, "x": []})
        return (f'<h{level} id="{hid}">{self.il(text)}'
                f'<a class="anchor" href="#{hid}" aria-label="Link to this section" translate="no">#</a></h{level}>')

    def code(self, lang: str, title: str | None, body: str) -> str:
        esc = html.escape(body, quote=False)
        if lang == "output":
            label = html.escape(title or "Output")
            return (f'<div class="code out"><div class="code-head"><span>{label}</span></div>'
                    f'<pre translate="no"><code translate="no">{esc}</code></pre></div>')
        names = {"sh": "Shell", "bash": "Shell", "powershell": "PowerShell", "toml": "TOML",
                 "ini": "INI", "text": "Text", "cpp": "C++", "lua": "Lua", "json": "JSON"}
        label = html.escape(title or names.get(lang, lang))
        return (f'<div class="code" data-lang="{lang}"><div class="code-head"><span>{label}</span>'
                f'<button type="button" class="copy" aria-label="Copy code">Copy</button></div>'
                f'<pre translate="no"><code translate="no">{esc}</code></pre></div>')

    def callout(self, body: list[str]) -> str:
        first = body[0].strip()
        m = re.match(r"^\[!(NOTE|TIP|WARNING|CAUTION)\]\s*(.*)$", first)
        kind, label, icon = CALLOUTS["NOTE"]
        if m:
            kind, label, icon = CALLOUTS[m.group(1)]
            if m.group(2):
                label = m.group(2)
            body = body[1:]
        elif first.startswith("[!"):
            raise SystemExit(f"unknown callout: {first} (use {', '.join(CALLOUTS)})")
        inner = self.blocks(body)
        return (f'<aside class="callout {kind}"><p class="callout-title">'
                f'<span class="ic" aria-hidden="true">{icon}</span>{self.il(label)}</p>{inner}</aside>')

    def table(self, rows: list[str]) -> str:
        def cells(r: str) -> list[str]:
            r = r.strip()[1:-1]
            parts, cur, in_code = [], "", False
            for ch in r.replace("\\|", "\0"):  # \| is a | inside a cell
                if ch == "`":
                    in_code = not in_code
                if ch == "|" and not in_code:
                    parts.append(cur.strip())
                    cur = ""
                else:
                    cur += ch
            parts.append(cur.strip())
            return [p.replace("\0", "|") for p in parts]

        head = cells(rows[0])
        out = ['<div class="table"><table><thead><tr>']
        out += [f"<th>{self.il(h)}</th>" for h in head]
        out.append("</tr></thead><tbody>")
        for r in rows[2:]:
            cs = cells(r)
            self.add_text(" ".join(cs))
            out.append("<tr>" + "".join(f"<td>{self.il(c)}</td>" for c in cs) + "</tr>")
        out.append("</tbody></table></div>")
        return "".join(out)

    def tabs(self, panels: list[tuple[str, list[str]]]) -> str:
        self.tab_group += 1
        g = self.tab_group
        btns, bodies = [], []
        for k, (label, body) in enumerate(panels):
            key = slugify(label)
            tid = f"t{g}-{key}"
            sel = "true" if k == 0 else "false"
            btns.append(f'<button type="button" role="tab" id="{tid}" data-tab="{key}" aria-selected="{sel}" '
                        f'aria-controls="{tid}-p">{html.escape(label)}</button>')
            hidden = "" if k == 0 else " hidden"
            bodies.append(f'<div class="tab-panel" role="tabpanel" id="{tid}-p" aria-labelledby="{tid}" '
                          f'data-tab="{key}"{hidden}>{self.blocks(body)}</div>')
        return (f'<div class="tabs"><div class="tab-list" role="tablist">{"".join(btns)}</div>'
                f'{"".join(bodies)}</div>')


# --------------------------------------------------------------------------- layout
ONLY_EN = ' lang="en" translate="no"'


def sidebar(pages: list[Page], current: Page | None, here: str) -> str:
    out = ['<nav class="sidebar" id="sidebar" aria-label="Wiki pages">']
    out.append(f'<a class="side-home{"" if here else " active"}" href="{rel(here, "") or "./"}">Wiki home</a>')
    by_path = {p.path.rstrip("/"): p for p in pages}

    def group(slug, title, items):
        opened = " open" if current and current.path.rstrip("/") in paths(items) or here == slug + "/" else ""
        out.append(f'<details class="group" data-group="{slug}"{opened}>'
                   f"<summary>{html.escape(title)}</summary><ul>")
        if slug == "learn":
            count = len(LESSONS)
            on = ' aria-current="page" class="active"' if here == "learn/" else ""
            out.append(f'<li class="side-progress"><progress max="{count}" value="0" aria-label="Course progress"></progress>'
                       f'<span translate="no"><span data-done>0</span>/{count}</span></li>'
                       f'<li><a href="{rel(here, "learn/")}"{on}>Learning Hub</a></li>')
        for item in items:
            if isinstance(item, tuple):
                out.append("<li>")
                group(item[0].lower(), *item)
                out.append("</li>")
                continue
            p = by_path[item]
            cur = ' aria-current="page" class="active"' if p is current else ""
            label = html.escape(p.title)
            if p.lesson:
                cur += f' data-lesson="{p.slug}"'
                label = (f'<span class="num" translate="no">{p.lesson["number"]}</span> {html.escape(p.lesson["name"])} '
                         '<span class="tick" hidden>✔</span>')
            out.append(f'<li><a href="{rel(here, p.path)}"{cur}>{label}</a></li>')
        out.append("</ul></details>")

    for entry in NAV:
        group(*entry)
    out.append("</nav>")
    return "\n".join(out)


def layout(*, title: str, description: str, here: str, pages: list[Page], current: Page | None,
           article: str, toc: list[tuple[int, str, str]]) -> str:
    root = rel(here, "") or "./"
    site = rel(here, "../")
    edit_path = ("scripts/wiki_learn.py" if here == "learn/" else "docs/wiki/index.md" if current is None
                 else f"docs/wiki/{current.group}/{current.slug}.md")
    edit_url = f"https://github.com/{REPO}/edit/main/{edit_path}"
    toc_html = ""
    if toc:
        items = "".join(f'<li class="l{lv}"><a href="#{hid}">{txt}</a></li>' for lv, hid, txt in toc)
        toc_html = (f'<aside class="toc" aria-label="On this page"><p class="toc-title">On this page</p>'
                    f"<ul{ONLY_EN if current and not current.translate else ''}>{items}</ul></aside>")
    full_title = f"{title} · lowlvl-cli Wiki" if here else "lowlvl-cli Wiki"
    return f"""<!DOCTYPE html>
<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Generated by scripts/build-wiki.py from docs/wiki/. Edit those files, not this one. -->
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(full_title)}</title>
<meta name="description" content="{html.escape(description)}">
<meta name="color-scheme" content="dark light">
<meta http-equiv="Content-Security-Policy" content="default-src 'self'; connect-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; base-uri 'none'; form-action 'none'">
<meta name="wiki-root" content="{root}">
<link rel="icon" href="{site}assets/lowlvl-logo.svg" type="image/svg+xml">
<link rel="stylesheet" href="{root}assets/wiki.css">
<link rel="stylesheet" href="{site}assets/boards.css">
<script src="{root}assets/theme.js"></script>
<script src="{root}assets/wiki.js" defer></script>
<script src="{root}assets/learn.js" defer></script>
<script src="{site}assets/i18n.js" defer></script>
</head>
<body>
<a class="skip" href="#content">Skip to content</a>
<header class="w-top">
  <button class="side-toggle" type="button" aria-controls="sidebar" aria-expanded="false" aria-label="Pages">☰</button>
  <a class="w-brand" href="{root}" translate="no"><span class="prompt" aria-hidden="true">&gt;</span>lowlvl-cli <span class="w-tag">v{VERSION}</span></a>
  <button class="search-btn" type="button" id="search-open" aria-haspopup="dialog">
    <span class="ic" aria-hidden="true">⌕</span><span class="lbl">Search the wiki</span><kbd class="k" id="search-key">Ctrl K</kbd>
  </button>
  <nav class="w-links" aria-label="Site">
    <a href="https://github.com/{REPO}" rel="noopener"><svg class="nav-icon" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 .7a7.3 7.3 0 0 0-2.3 14.2c.36.07.5-.16.5-.35v-1.3c-2 .44-2.43-.85-2.43-.85-.33-.84-.8-1.07-.8-1.07-.65-.45.05-.44.05-.44.72.05 1.1.74 1.1.74.64 1.1 1.68.78 2.1.6.06-.47.25-.78.46-.96-1.6-.18-3.28-.8-3.28-3.57 0-.79.28-1.43.74-1.94-.08-.18-.32-.92.07-1.91 0 0 .6-.19 2 .74a6.9 6.9 0 0 1 3.64 0c1.39-.93 1.99-.74 1.99-.74.4.99.15 1.73.08 1.91.46.51.74 1.15.74 1.94 0 2.78-1.69 3.39-3.3 3.57.26.22.49.66.49 1.33v1.96c0 .2.13.42.5.35A7.3 7.3 0 0 0 8 .7Z"/></svg>GitHub</a>
    <a href="https://github.com/{REPO}/releases" rel="noopener"><svg class="nav-icon" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 1.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5ZM8 5a1 1 0 1 1 0-2 1 1 0 0 1 0 2Zm5 3.5a5 5 0 1 1-10 0 .75.75 0 0 1 1.5 0 3.5 3.5 0 1 0 7 0 .75.75 0 0 1 1.5 0Z"/></svg>Releases</a>
    <a href="{site}"><svg class="nav-icon" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 .75a7.25 7.25 0 1 0 0 14.5A7.25 7.25 0 0 0 8 .75Zm5.7 6.5h-2.1a11.5 11.5 0 0 0-1.03-4.1 5.77 5.77 0 0 1 3.13 4.1ZM8 2.25c.7 0 1.65 1.8 2.05 5H5.95c.4-3.2 1.35-5 2.05-5ZM5.43 3.15A11.5 11.5 0 0 0 4.4 7.25H2.3a5.77 5.77 0 0 1 3.13-4.1ZM2.3 8.75h2.1c.1 1.5.47 2.94 1.03 4.1a5.77 5.77 0 0 1-3.13-4.1ZM8 13.75c-.7 0-1.65-1.8-2.05-5h4.1c-.4 3.2-1.35 5-2.05 5Zm2.57-.9a11.5 11.5 0 0 0 1.03-4.1h2.1a5.77 5.77 0 0 1-3.13 4.1Z"/></svg>Website</a>
    <a href="{root}"><svg class="nav-icon" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M2 2.25A1.25 1.25 0 0 1 3.25 1h9.5A1.25 1.25 0 0 1 14 2.25v11.5A1.25 1.25 0 0 1 12.75 15h-9.5A1.25 1.25 0 0 1 2 13.75Zm1.5.25v10.5h4V2.5Zm5.5 0V13h3.5V2.5Z"/></svg>Docs</a>
    <span class="nav-divider" aria-hidden="true"></span>
    <label class="theme-select-wrap" aria-label="Color theme">
      <span aria-hidden="true">◐</span>
      <select id="theme-select" aria-label="Color theme" translate="no">
        <option value="auto">Auto</option><option value="dark">Dark</option><option value="light">Light</option>
      </select>
    </label>
    <div class="translate-wrap">
      <button type="button" id="translate-btn" aria-expanded="false" aria-controls="translate-menu">文A <span id="translate-label">English</span> v</button>
      <div class="translate-menu" id="translate-menu" hidden>
        <p>Translate this page</p>
        <button type="button" data-translate="en">English</button>
        <button type="button" data-translate="es">Español</button>
        <button type="button" data-translate="pt">Português</button>
        <button type="button" data-translate="fr">Français</button>
        <button type="button" data-translate="de">Deutsch</button>
        <button type="button" data-translate="ja">日本語</button>
        <button type="button" data-translate="zh">中文</button>
        <button type="button" data-translate="ko">한국어</button>
        <p class="translate-hint">Translations are stored locally and work offline.</p>
      </div>
    </div>
  </nav>
</header>
<div class="w-shell">
{sidebar(pages, current, here)}
<main id="content" class="w-main" lang="en" translate="yes">
{article}
</main>
{toc_html}
</div>
<footer class="w-footer" lang="en" translate="yes">
  <a href="{edit_url}" rel="noopener">Edit page on GitHub</a>
  <span>Last updated <time datetime="{LAST_UPDATED}">{LAST_UPDATED}</time></span>
</footer>
<div class="search-modal" id="search-modal" hidden>
  <div class="search-box" role="dialog" aria-modal="true" aria-label="Search the wiki">
    <div class="search-input"><span class="ic" aria-hidden="true">⌕</span>
      <input id="search-q" type="search" placeholder="Search pages, commands, errors…" autocomplete="off" spellcheck="false" aria-controls="search-results">
      <kbd>Esc</kbd></div>
    <div class="search-kinds" role="group" aria-label="Filter results">
      <button type="button" data-kind="" aria-pressed="true">All</button><button type="button" data-kind="lesson" aria-pressed="false">Lessons</button><button type="button" data-kind="reference" aria-pressed="false">Reference</button><button type="button" data-kind="howto" aria-pressed="false">Guides</button>
      <span hidden id="kind-names"><span data-name="lesson">Lesson</span><span data-name="howto">How-To</span><span data-name="reference">Reference</span><span data-name="support">Support</span></span>
    </div>
    <ul id="search-results" role="listbox" aria-label="Results"></ul>
    <p class="search-foot"><kbd>↑</kbd><kbd>↓</kbd> choose · <kbd>Enter</kbd> open · <kbd>Esc</kbd> close</p>
  </div>
</div>
</body>
</html>
"""


def article(page: Page, body: str, prev: Page | None, nxt: Page | None) -> str:
    here = page.path
    pn = ['<nav class="pager" aria-label="Previous and next page">']
    if prev:
        pn.append(f'<a class="prev" href="{rel(here, prev.path)}"><span>← Previous</span><b>{html.escape(prev.title)}</b></a>')
    else:
        pn.append("<span></span>")
    if nxt:
        pn.append(f'<a class="next" href="{rel(here, nxt.path)}"><span>Next →</span><b>{html.escape(nxt.title)}</b></a>')
    pn.append("</nav>")
    lead = f'<p class="lead">{inline(page.description, here, set())}</p>' if page.description else ""
    if not page.translate:
        body = (f'<p class="english-only">This lesson is available in English only.</p>\n'
                f'<div class="lesson"{ONLY_EN}>\n{lead}\n{body}\n</div>')
        lead = ""
    return (f'<article class="doc">\n<p class="crumb">{html.escape(page.group_title)}</p>\n'
            f"<h1>{html.escape(page.title)}</h1>\n{lead}\n{body}\n"
            f'{"".join(pn)}\n</article>')


def home(pages: list[Page], known: set[str]) -> tuple[str, list]:
    meta, body = front_matter((SRC / "index.md").read_text(encoding="utf-8"), SRC / "index.md")
    fake = Page.__new__(Page)
    fake.group, fake.group_title, fake.slug, fake.src, fake.path = "", "", "index", SRC / "index.md", ""
    r = Renderer(fake, known)
    intro = r.render(body)
    cards = [
        ("Installation & Developer Folder Guide", "installation/developer-folder/", "Install safely and see where tools, settings, and projects live."),
        ("Interactive Environment Doctor & Dependencies", "reference/doctor/", "Check requirements and troubleshoot your development setup."),
        ("Keybindings (macOS Cmd / Windows & Linux Ctrl)", "using/keybindings/", "Navigate the terminal workspace with platform-aware shortcuts."),
        ("FAQ, Performance & Troubleshooting", "getting-started/faq/", "Learn what lowlvl-cli does and find help for common issues."),
    ]
    cards_html = "".join(
        f'<a class="welcome-card" href="{href}"><span>{html.escape(label)}</span>'
        f'<span class="welcome-card-arrow" aria-hidden="true">→</span>'
        f'<small>{html.escape(description)}</small></a>'
        for label, href, description in cards
    )
    art = (
        '<article class="doc home welcome">'
        '<section id="overview" class="welcome-hero">'
        '<div><p class="crumb">Documentation</p>'
        '<h1>Welcome to the lowlvl-cli Wiki</h1>'
        '<p class="lead">Fast, lightweight Arduino &amp; C/C++ development in your terminal.</p>'
        '<div class="welcome-actions">'
        '<a class="welcome-cta" href="learn/">Start Guided Learning <span aria-hidden="true">→</span></a>'
        '<a class="welcome-cta secondary" href="getting-started/quick-start/">Quick Start</a>'
        '<a class="welcome-cta secondary" href="using/keybindings/">Quick Reference</a>'
        '<a class="welcome-cta secondary" href="reference/doctor/">Install &amp; Doctor</a>'
        '</div></div>'
        '<img src="../assets/lowlvl-logo.svg" alt="LOWLVL-CLI wordmark" class="welcome-logo">'
        '</section>'
        '<h2 id="start-here">Start Here</h2>'
        f'<div class="welcome-grid">{cards_html}</div>'
        f'<div class="welcome-intro">{intro}</div>'
        '<button type="button" class="home-search" data-open-search><span class="ic" aria-hidden="true">⌕</span>'
        'Search the wiki<kbd class="k">Ctrl K</kbd></button>'
        '</article>'
    )
    return layout(title=meta["title"], description=meta.get("description", ""), here="", pages=pages,
                  current=None, article=art, toc=[
                      (2, "overview", "Documentation"), (2, "start-here", "Start Here"), *r.toc
                  ]), r.sections


# --------------------------------------------------------------------------- build
def build() -> dict[Path, str]:
    pages = [Page(path.split("/")[0], gt, path.split("/")[1]) for _, gt, items in NAV for path in paths(items)]
    listed = len(pages)
    pages += [Page(path.split("/")[0], "Learning Roadmap", path.split("/")[1]) for path in UNLISTED]
    known = {p.path for p in pages}
    if len(known) != len(pages):
        sys.exit("a page is in the navigation twice")
    known.add("learn/")  # the hub, which has no Markdown file
    sources = {f"{f.parent.name}/{f.stem}/" for f in SRC.glob("*/*.md")}
    if sources | {"learn/"} != known:
        sys.exit(f"not in the navigation: {', '.join(sorted(sources - known))}")
    files: dict[Path, str] = {}
    index = []
    texts = {}
    lesson_renderer = wiki_learn.lesson_renderer(Renderer)
    for k, p in enumerate(pages):
        kind = category(p)
        if p.lesson:
            r = lesson_renderer(p, known)
            art = wiki_learn.lesson_article(p.lesson, r.render(p.body), LESSONS, r.il)
            texts[p.slug] = {"hints": r.hints, "checklist": r.checklist}
            files[OUT / p.group / p.slug / "index.html"] = layout(
                title=p.title, description=plain(p.description), here=p.path, pages=pages, current=p,
                article=art, toc=r.toc)
            text = " ".join([plain(p.description), *(x for s in r.sections for x in s["x"])])
            index.append({"p": p.title, "g": p.group_title, "t": kind, "s": "", "u": p.path,
                          "x": re.sub(r"\s+", " ", text)})
            continue
        r = Renderer(p, known)
        body = r.render(p.body)
        prev = pages[k - 1] if 0 < k < listed else None
        nxt = pages[k + 1] if k + 1 < listed else None
        files[OUT / p.group / p.slug / "index.html"] = layout(
            title=p.title, description=plain(p.description), here=p.path, pages=pages, current=p,
            article=article(p, body, prev, nxt), toc=r.toc)
        for s in r.sections:
            text = " ".join(s["x"])
            text = re.sub(r"\s+", " ", text).strip()
            index.append({"p": p.title, "g": p.group_title, "t": kind, "s": s["s"], "u": p.path + (f"#{s['id']}" if s["id"] else ""),
                          "x": text[:700]})
        index.append({"p": p.title, "g": p.group_title, "t": kind, "s": "", "u": p.path, "x": plain(p.description)})
    art, toc = wiki_learn.hub(LESSONS)
    files[OUT / "learn/index.html"] = layout(
        title="Guided Learning", description="Short lessons on embedded programming, from the first blink to an RTOS. "
        "Start in the browser, in the simulator or on a board.", here="learn/", pages=pages, current=None, article=art, toc=toc)
    files[OUT / "learn/manifest.json"] = wiki_learn.manifest(
        LESSONS, texts, wiki_learn.starters(SRC / "learn", LESSONS), VERSION)
    for name in sorted({m["sim_project"] for m in LESSONS if "sim_project" in m}):
        files[OUT / "learn/circuits" / name] = (ROOT / "learn/circuits" / name).read_text(encoding="utf-8")
    for f in sorted(SCHEMATICS.glob("*.svg")):
        files[OUT / "assets/schematics" / f.name] = f.read_text(encoding="utf-8")
    files[OUT / "index.html"], _ = home(pages, known)
    check_fragments(files)
    files[OUT / "search-index.json"] = json.dumps(index, ensure_ascii=False, separators=(",", ":")) + "\n"
    files = {p: content.replace("https://manuelrdev.github.io/lowlvl-cli/", "$SITE/") for p, content in files.items()}
    for path in (ROOT / "website/index.html", ROOT / "README.md"):
        files[path] = bench_values.fill(path.read_text(encoding="utf-8"), BENCH)
    return files


def check_fragments(files: dict[Path, str]) -> None:
    """Every href="...#frag" that points into the wiki must name a real id."""
    ids = {p: set(re.findall(r' id="([^"]+)"', c)) for p, c in files.items() if p.suffix == ".html"}
    bad = []
    for p, c in files.items():
        if p.suffix != ".html":
            continue
        for href in re.findall(r'href="([^"#:]*)#([^"]+)"', c):
            target = (p.parent / href[0] / "index.html").resolve() if href[0] else p
            if target in ids and href[1] not in ids[target]:
                bad.append(f"{p.relative_to(ROOT)}: #{href[1]} not found in {target.relative_to(ROOT)}")
    if bad:
        sys.exit("\n".join(bad))


def main() -> int:
    check = "--check" in sys.argv[1:]
    files = build()
    stale = []
    for path, content in files.items():
        old = path.read_text(encoding="utf-8") if path.exists() else None
        if old != content:
            stale.append(path)
            if not check:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content, encoding="utf-8")
    # generated pages that no longer have a source
    for html_file in [*OUT.rglob("index.html"), *OUT.rglob("*.lsim"), *OUT.glob("assets/schematics/*.svg")]:
        if html_file not in files:
            stale.append(html_file)
            if not check:
                html_file.unlink()
    if check:
        if stale:
            for s in stale:
                print(f"out of date: {s.relative_to(ROOT)}")
            print("run: python3 scripts/build-wiki.py")
            return 1
        print(f"wiki up to date ({len(files)} files)")
        return 0
    print(f"wrote {len(stale)} of {len(files)} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
