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
  [text](wiki:group/page#frag)  link to another wiki page
  [text](site:#playground)      link to the main website

Usage:
  python3 scripts/build-wiki.py           write website/wiki/
  python3 scripts/build-wiki.py --check   exit 1 if website/wiki/ is out of date
"""
from __future__ import annotations

import html
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "docs" / "wiki"
OUT = ROOT / "website" / "wiki"
REPO = "manuelrdev/lowlvl-cli"

NAV = [
    ("getting-started", "Getting Started", ["navigation-guide", "why", "quick-start"]),
    ("installation", "Installation", ["install", "developer-folder", "components"]),
    ("using", "Using lowlvl-cli", ["home-screen", "keybindings", "sdk-errors", "serial", "themes"]),
    ("hardware", "Hardware & Updates", ["boards-drivers", "updates", "platformio"]),
    ("reference", "Reference", ["doctor", "security"]),
]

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
        self.meta, self.body = front_matter(text, self.src)
        self.title = self.meta["title"]
        self.nav_title = self.meta.get("nav", self.title)
        self.description = self.meta.get("description", "")
        self.path = f"{group}/{slug}/"  # relative to the wiki root


def front_matter(text: str, path: Path) -> tuple[dict, str]:
    if not text.startswith("---\n"):
        sys.exit(f"{path}: missing front matter")
    end = text.index("\n---\n", 4)
    meta = {}
    for line in text[4:end].splitlines():
        if line.strip():
            k, v = line.split(":", 1)
            meta[k.strip()] = v.strip().strip('"')
    if "title" not in meta:
        sys.exit(f"{path}: front matter needs a title")
    return meta, text[end + 5 :]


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
        codes.append(f"<code>{html.escape(m.group(1), quote=False)}</code>")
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
            href = rel(page_path, "../") + url[5:]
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
                f'<a class="anchor" href="#{hid}" aria-label="Link to this section">#</a></h{level}>')

    def code(self, lang: str, title: str | None, body: str) -> str:
        esc = html.escape(body, quote=False)
        if lang == "output":
            label = html.escape(title or "Output")
            return (f'<div class="code out"><div class="code-head"><span>{label}</span></div>'
                    f"<pre><code>{esc}</code></pre></div>")
        names = {"sh": "Shell", "bash": "Shell", "powershell": "PowerShell", "toml": "TOML",
                 "ini": "INI", "text": "Text", "cpp": "C++", "lua": "Lua", "json": "JSON"}
        label = html.escape(title or names.get(lang, lang))
        return (f'<div class="code" data-lang="{lang}"><div class="code-head"><span>{label}</span>'
                f'<button type="button" class="copy" aria-label="Copy code">Copy</button></div>'
                f"<pre><code>{esc}</code></pre></div>")

    def callout(self, body: list[str]) -> str:
        first = body[0].strip()
        m = re.match(r"^\[!(NOTE|TIP|WARNING|CAUTION)\]\s*(.*)$", first)
        kind, label, icon = CALLOUTS["NOTE"]
        if m:
            kind, label, icon = CALLOUTS[m.group(1)]
            if m.group(2):
                label = m.group(2)
            body = body[1:]
        inner = self.blocks(body)
        return (f'<aside class="callout {kind}"><p class="callout-title">'
                f'<span class="ic" aria-hidden="true">{icon}</span>{self.il(label)}</p>{inner}</aside>')

    def table(self, rows: list[str]) -> str:
        def cells(r: str) -> list[str]:
            r = r.strip()[1:-1]
            parts, cur, in_code = [], "", False
            for ch in r:
                if ch == "`":
                    in_code = not in_code
                if ch == "|" and not in_code:
                    parts.append(cur.strip())
                    cur = ""
                else:
                    cur += ch
            parts.append(cur.strip())
            return parts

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
def sidebar(pages: list[Page], current: Page | None, here: str) -> str:
    out = ['<nav class="sidebar" id="sidebar" aria-label="Wiki pages">']
    out.append(f'<a class="side-home{" active" if current is None else ""}" href="{rel(here, "") or "./"}">Wiki home</a>')
    for gslug, gtitle, _ in NAV:
        gp = [p for p in pages if p.group == gslug]
        is_open = current is not None and current.group == gslug
        out.append(f'<details class="group" data-group="{gslug}"{" open" if is_open else ""}>'
                   f"<summary>{html.escape(gtitle)}</summary><ul>")
        for p in gp:
            act = current is not None and p.path == current.path
            cur = ' aria-current="page" class="active"' if act else ""
            out.append(f'<li><a href="{rel(here, p.path)}"{cur}>{html.escape(p.nav_title)}</a></li>')
        out.append("</ul></details>")
    out.append("</nav>")
    return "\n".join(out)


def layout(*, title: str, description: str, here: str, pages: list[Page], current: Page | None,
           article: str, toc: list[tuple[int, str, str]]) -> str:
    root = rel(here, "") or "./"
    site = rel(here, "../")
    toc_html = ""
    if toc:
        items = "".join(f'<li class="l{lv}"><a href="#{hid}">{txt}</a></li>' for lv, hid, txt in toc)
        toc_html = (f'<aside class="toc" aria-label="On this page"><p class="toc-title">On this page</p>'
                    f"<ul>{items}</ul></aside>")
    full_title = f"{title} · lowlvl-cli Wiki" if current else "lowlvl-cli Wiki"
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
<link rel="icon" href="{site}assets/favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="{root}assets/wiki.css">
<script src="{root}assets/theme.js"></script>
<script src="{root}assets/wiki.js" defer></script>
</head>
<body>
<a class="skip" href="#content">Skip to content</a>
<header class="w-top">
  <button class="side-toggle" type="button" aria-controls="sidebar" aria-expanded="false" aria-label="Pages">☰</button>
  <a class="w-brand" href="{root}"><span class="prompt" aria-hidden="true">&gt;</span>lowlvl-cli <span class="w-tag">wiki</span></a>
  <button class="search-btn" type="button" id="search-open" aria-haspopup="dialog">
    <span class="ic" aria-hidden="true">⌕</span><span class="lbl">Search the wiki</span><kbd class="k" id="search-key">Ctrl K</kbd>
  </button>
  <nav class="w-links" aria-label="Site">
    <a href="{site}">Website</a>
    <a href="https://github.com/{REPO}" rel="noopener">GitHub</a>
    <button type="button" class="theme-btn" id="theme-btn" aria-label="Color theme: auto">◐</button>
  </nav>
</header>
<div class="w-shell">
{sidebar(pages, current, here)}
<main id="content" class="w-main">
{article}
</main>
{toc_html}
</div>
<div class="search-modal" id="search-modal" hidden>
  <div class="search-box" role="dialog" aria-modal="true" aria-label="Search the wiki">
    <div class="search-input"><span class="ic" aria-hidden="true">⌕</span>
      <input id="search-q" type="search" placeholder="Search pages, commands, errors…" autocomplete="off" spellcheck="false" aria-controls="search-results">
      <kbd>Esc</kbd></div>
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
        pn.append(f'<a class="prev" href="{rel(here, prev.path)}"><span>← Previous</span><b>{html.escape(prev.nav_title)}</b></a>')
    else:
        pn.append("<span></span>")
    if nxt:
        pn.append(f'<a class="next" href="{rel(here, nxt.path)}"><span>Next →</span><b>{html.escape(nxt.nav_title)}</b></a>')
    pn.append("</nav>")
    edit = f"https://github.com/{REPO}/edit/main/docs/wiki/{page.group}/{page.slug}.md"
    lead = f'<p class="lead">{inline(page.description, here, set())}</p>' if page.description else ""
    return (f'<article class="doc">\n<p class="crumb">{html.escape(page.group_title)}</p>\n'
            f"<h1>{html.escape(page.title)}</h1>\n{lead}\n{body}\n"
            f'<p class="edit"><a href="{edit}" rel="noopener">✎ Edit this page on GitHub</a></p>\n'
            f'{"".join(pn)}\n</article>')


def home(pages: list[Page], known: set[str]) -> tuple[str, list]:
    meta, body = front_matter((SRC / "index.md").read_text(encoding="utf-8"), SRC / "index.md")
    fake = Page.__new__(Page)
    fake.group, fake.group_title, fake.slug, fake.src, fake.path = "", "", "index", SRC / "index.md", ""
    r = Renderer(fake, known)
    intro = r.render(body)
    cards = ['<div class="cards">']
    for gslug, gtitle, _ in NAV:
        gp = [p for p in pages if p.group == gslug]
        lis = "".join(f'<li><a href="{p.path}">{html.escape(p.nav_title)}</a>'
                      f'<span>{html.escape(plain(p.description))}</span></li>' for p in gp)
        cards.append(f'<section class="card"><h2>{html.escape(gtitle)}</h2><ul>{lis}</ul></section>')
    cards.append("</div>")
    art = (f'<article class="doc home">\n<h1>{html.escape(meta["title"])}</h1>\n'
           f'<p class="lead">{inline(meta.get("description", ""), "", known)}</p>\n'
           f'<button type="button" class="home-search" data-open-search><span class="ic" aria-hidden="true">⌕</span>'
           f'Search the wiki<kbd class="k">Ctrl K</kbd></button>\n{intro}\n{"".join(cards)}\n</article>')
    return layout(title=meta["title"], description=meta.get("description", ""), here="", pages=pages,
                  current=None, article=art, toc=[]), r.sections


# --------------------------------------------------------------------------- build
def build() -> dict[Path, str]:
    pages = [Page(g, gt, s) for g, gt, slugs in NAV for s in slugs]
    known = {p.path for p in pages}
    files: dict[Path, str] = {}
    index = []
    for k, p in enumerate(pages):
        r = Renderer(p, known)
        body = r.render(p.body)
        prev = pages[k - 1] if k > 0 else None
        nxt = pages[k + 1] if k + 1 < len(pages) else None
        files[OUT / p.group / p.slug / "index.html"] = layout(
            title=p.title, description=plain(p.description), here=p.path, pages=pages, current=p,
            article=article(p, body, prev, nxt), toc=r.toc)
        for s in r.sections:
            text = " ".join(s["x"])
            text = re.sub(r"\s+", " ", text).strip()
            index.append({"p": p.title, "g": p.group_title, "s": s["s"], "u": p.path + (f"#{s['id']}" if s["id"] else ""),
                          "x": text[:700]})
        index.append({"p": p.title, "g": p.group_title, "s": "", "u": p.path, "x": plain(p.description)})
    files[OUT / "index.html"], _ = home(pages, known)
    check_fragments(files)
    files[OUT / "search-index.json"] = json.dumps(index, ensure_ascii=False, separators=(",", ":")) + "\n"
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
    for html_file in OUT.rglob("index.html"):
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
    print(f"wrote {len(stale)} of {len(files)} files to {OUT.relative_to(ROOT)}/")
    return 0


if __name__ == "__main__":
    sys.exit(main())
