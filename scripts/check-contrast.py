#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check WCAG 2.1 AA contrast of the site, the wiki and the built-in themes.

Normal text needs 4.5:1. Line numbers and the focused border need 3:1. Plain
dividers are decoration and have no minimum.

The website, the wiki and the themes in ENFORCED must pass. The other built-in
themes follow palettes published elsewhere, so their misses are only reported.

Usage:
  python3 scripts/check-contrast.py            exit 1 if a required pair fails
  python3 scripts/check-contrast.py --verbose  print every pair, not only misses
"""
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
ENFORCED = {"Lowlvl Dark", "High Contrast Mono"}
TEXT, UI = 4.5, 3.0


def parse(text):
    """`#rgb`, `#rrggbb` or `rgba(r, g, b, a)` as (r, g, b, alpha)."""
    text = text.strip()
    if m := re.fullmatch(r"#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})", text):
        h = m[1] if len(m[1]) == 6 else "".join(c * 2 for c in m[1])
        return (*bytes.fromhex(h), 1.0)
    if m := re.fullmatch(r"rgba?\((\d+), *(\d+), *(\d+)(?:, *([\d.]+))?\)", text):
        return int(m[1]), int(m[2]), int(m[3]), float(m[4] or 1)
    raise ValueError(f"not a color: {text}")


def mix(a, b, share):
    """`share` of color a over color b."""
    return (*(x * share + y * (1 - share) for x, y in zip(a[:3], b[:3])), 1.0)


def luminance(color):
    def channel(v):
        v /= 255
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = map(channel, color[:3])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def ratio(a, b):
    low, high = sorted((luminance(a), luminance(b)))
    return (high + 0.05) / (low + 0.05)


# ------------------------------------------------------------------ website, wiki
def variables(css, selector):
    block = re.search(re.escape(selector) + r"\s*\{([^}]*)\}", css)
    if not block:
        sys.exit(f"check-contrast: no {selector} block")
    return dict(re.findall(r"(--[\w-]+):\s*([^;]+);", block[1]))


def css_modes(path):
    css = path.read_text(encoding="utf8")
    dark = variables(css, ":root")
    light_media = css[css.index("@media (prefers-color-scheme: light)"):]
    if ':root[data-theme="light"]' not in css:
        return {"dark": dark, "light": dark | variables(light_media, ":root")}
    light = variables(css, ':root[data-theme="light"]')
    if light != variables(light_media, ':root[data-theme="auto"]'):
        sys.exit(f"check-contrast: {path.name}: the light and auto palettes differ")
    return {"dark": dark, "light": dark | light}


def css_pairs(v, mode):
    c = {name[2:]: parse(value) for name, value in v.items()
         if value.startswith(("#", "rgba("))}
    pages = ("bg", "bg2", "panel")
    pairs = [(f"{fg} on {bg}", c[fg], c[bg], TEXT)
             for fg in ("fg", "fg2", "muted", "accent", "accent2", "amber", "green", "red",
                        "note", "tip", "warn", "caution") if fg in c for bg in pages]
    pairs += [(f"on-accent on {bg}", c["on-accent"], c[bg], TEXT) for bg in ("accent", "accent2")]
    if "pill" in c:
        pairs += [(f"pill-fg on pill over {bg}", c["pill-fg"], mix(c["pill"], c[bg], c["pill"][3]), TEXT)
                  for bg in pages]
        for name in ("note", "tip", "warn", "caution"):
            pairs += [(f"{name} on its callout", c[name], mix(c[name], c["panel"], .07), TEXT),
                      (f"bg on {name} icon", c["bg"], c[name], TEXT)]
    return pairs


def bench_pairs(css, v, mode):
    """The per-system highlight of the download comparison."""
    out = []
    for system, value in re.findall(r'\.bench\[data-os="(\w+)"\] \{ --bar: (#\w+)', css):
        bar, bg = parse(value), parse(v["--bg"])
        text = bar if mode == "dark" else mix(bar, (0, 0, 0), .48)
        out += [(f"{system} highlight on bg", text, bg, TEXT),
                (f"{system} highlight on its button", text, mix(bar, bg, .10), TEXT)]
    if len(out) != 6:
        sys.exit("check-contrast: expected three download highlights")
    return out


# ------------------------------------------------------------------------- themes
def theme_pairs(theme):
    def get(key):
        section, name = key.split(".")
        value = theme.get(section, {}).get(name)
        value = value.get("color") if isinstance(value, dict) else value
        # Terminal Native uses the terminal's own colors: nothing to measure.
        return parse(value) if isinstance(value, str) and value.startswith("#") else None

    wanted = []
    pages = ["ui.bg", "ui.bg_alt", "ui.bg_elev", "ui.cursor_line_bg"]
    for fg in ("ui.fg", "ui.muted", "ui.accent", "ui.accent2", "ui.ok"):
        wanted += [(fg, bg, TEXT) for bg in pages]
    code = [f"syntax.{k}" for k in theme.get("syntax", {})]
    code += [f"diagnostics.{k}" for k in ("error", "warning", "info", "inline_text")]
    wanted += [(fg, bg, TEXT) for fg in code for bg in ("ui.bg", "ui.cursor_line_bg")]
    wanted += [("ui.tab_active_fg", "ui.tab_active_bg", TEXT), ("ui.tab_inactive_fg", "ui.bg_alt", TEXT),
               ("ui.status_fg", "ui.status_bg", TEXT), ("ui.fg", "ui.selection_bg", TEXT),
               ("ui.line_number_active", "ui.cursor_line_bg", TEXT),
               ("diagnostics.banner_error_fg", "diagnostics.banner_error_bg", TEXT),
               ("diagnostics.banner_warning_fg", "diagnostics.banner_warning_bg", TEXT),
               ("ui.line_number", "ui.bg", UI), ("ui.border_focused", "ui.bg", UI)]
    return [(f"{fg} on {bg}", get(fg), get(bg), least) for fg, bg, least in wanted if get(fg) and get(bg)]


def main():
    verbose = "--verbose" in sys.argv[1:]
    groups = []
    for path in (ROOT / "website/assets/style.css", ROOT / "website/wiki/assets/wiki.css"):
        css = path.read_text(encoding="utf8")
        for mode, v in css_modes(path).items():
            pairs = css_pairs(v, mode)
            if path.name == "style.css":
                pairs += bench_pairs(css, v, mode)
            groups.append((f"{path.name} {mode}", True, pairs))
    themes = sorted((ROOT / "crates/lowlvl-core/themes").glob("*.toml"))
    names = set()
    for path in themes:
        theme = tomllib.loads(path.read_text(encoding="utf8"))
        names.add(theme["name"])
        groups.append((theme["name"], theme["name"] in ENFORCED, theme_pairs(theme)))
    if not ENFORCED <= names:
        sys.exit("check-contrast: an enforced theme is missing")

    failed = False
    print(f"{'Palette':24}{'Pairs':>6}{'Low':>5}  {'Lowest':>7}  Result")
    for name, required, pairs in groups:
        rows = sorted((ratio(fg, bg), least, label) for label, fg, bg, least in pairs)
        low = [row for row in rows if row[0] < row[1]]
        failed |= required and bool(low)
        result = ("FAIL" if required else "report only") if low else "pass" if rows else "terminal colors"
        lowest = f"{rows[0][0]:.2f}" if rows else "-"
        print(f"{name:24}{len(rows):>6}{len(low):>5}  {lowest:>7}  {result}")
        for value, least, label in rows if verbose else low if required else []:
            print(f"    {'low ' if value < least else 'ok  '}{value:5.2f} (needs {least})  {label}")
    if failed:
        print("Raise the colors marked low.", file=sys.stderr)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
