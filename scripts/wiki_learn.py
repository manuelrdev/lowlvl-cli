# SPDX-License-Identifier: Apache-2.0
"""The Guided Learning course of the wiki: docs/wiki/learn/*.md.

build-wiki.py uses this module. A lesson has structured front matter (see
LESSON_KEYS) and five parts, each a "## " heading: Predict, Run, Investigate,
Modify, Make. Between them it may use these blocks, which cannot be nested:

  :::predict            a question, then a line "---", then the answer
  :::lab                launch buttons for the lesson's modes, plus a task
  :::mode playground    (sim, hardware) one tab; neighbors form one tab set
  :::check Question?    a quiz:  "( ) wrong :: why"  and  "(x) right :: why"
  :::check              a checklist:  "- [ ] what you should see"
  :::hint 1             (2, 3) hints that open one at a time
  :::deep-dive          links to reference pages for the curious

Every block ends with a line ":::". The prose stays in English, like the
roadmap's lessons; labels and titles are translated.
"""
from __future__ import annotations

import html
import json
import re
import sys

STEPS = ["Predict", "Run", "Investigate", "Modify", "Make"]
MODES = {"playground": "Browser", "sim": "Simulator", "hardware": "Board", "cli": "Terminal"}
ONLY_EN = ' lang="en" translate="no"'
# What a learner can show at the end of each module.
PROOFS = [
    "A Doctor report with 0 failures, or your first run in the playground.",
    "An SOS signal that starts when you press a button on pin 2, without a circuit fault.",
    "A knob sweep in the Braille Plotter, with its peak-to-peak value measured.",
    "One project that builds for two boards, and a crash traced to its source line.",
    "A PWM signal measured in the simulator, and a sketch that needs less RAM.",
    "A variable inspected at a breakpoint, and an RTOS project from a template.",
]
OPTIONAL = {5}
LESSON_KEYS = {"id": str, "title": str, "track": str, "module": int, "module_title": str, "step": int,
               "duration_min": int, "difficulty": str, "modes": list, "prereqs": list, "objectives": list}
# How `lowlvl-cli` can check a lesson in the terminal: kind, then its argument.
VERIFY = {"doctor": None, "compile": None, "envs": "min", "ram": "max_bytes"}


def plain(md: str) -> str:
    """Lesson text for a terminal: no links or bold, code blocks indented."""
    out, code = [], False
    for line in md.strip().split("\n"):
        if line.strip().startswith("```"):
            code = not code
            continue
        if code:
            out.append(f"    {line}".rstrip())
            continue
        line = re.sub(r"\[\[(.+?)\]\]", r"\1", line)
        line = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", line)
        out.append(line.replace("**", ""))
    return re.sub(r"\n{3,}", "\n\n", "\n".join(out)).strip("\n")


def starters(folder, lessons: list[dict]) -> dict[str, dict[str, str]]:
    """The files `lowlvl-cli learn start` writes: the lesson's own sketch (its
    first code block with a file name), learn/starters/<id>.ino, or the sketch
    of the lesson named in `starter`. A sketch is called like its folder."""
    own: dict[str, dict[str, str]] = {}
    for m in lessons:
        extra = folder.parents[2] / "learn/starters" / f"{m['id']}.ino"
        md = (folder / f"{m['id']}.md").read_text(encoding="utf-8")
        named = re.search(r'```\w+ title="([\w.-]+\.(?:ino|ini|cpp))"\n(.*?)```', md, re.S)
        if m.get("starter"):
            name, code = next(iter(own[m["starter"]].items()))
        elif extra.is_file():
            name, code = "x.ino", extra.read_text(encoding="utf-8")
        elif named:
            name, code = named[1], named[2]
        else:
            own[m["id"]] = {}
            continue
        own[m["id"]] = {f"{m['id']}.ino" if name.endswith(".ino") else name: code}
    return own


def load(folder, front_matter) -> list[dict]:
    """The front matter of every lesson, in course order, checked."""
    lessons = []
    for file in folder.glob("*.md"):
        meta, _ = front_matter(file.read_text(encoding="utf-8"), file)
        for key, kind in LESSON_KEYS.items():
            if kind is int and str(meta.get(key, "")).isdigit():
                meta[key] = int(meta[key])
            if not isinstance(meta.get(key), kind):
                sys.exit(f"{file}: front matter needs {key} ({kind.__name__})")
        unknown = set(meta) - set(LESSON_KEYS) - {"playground_example", "sim_project", "verify", "starter", "board"}
        number = f"{meta['module']}.{meta['step']}"
        prefix = f"Lesson {number}: "
        if unknown:
            sys.exit(f"{file}: unknown front matter: {', '.join(sorted(unknown))}")
        if meta["id"] != file.stem or not file.stem.startswith(number.replace(".", "-") + "-"):
            sys.exit(f"{file}: id, module and step must match the file name")
        if meta["track"] != "guided-learning" or not meta["title"].startswith(prefix):
            sys.exit(f"{file}: needs track guided-learning and a title that starts with {prefix!r}")
        if not meta["modes"] or set(meta["modes"]) - set(MODES):
            sys.exit(f"{file}: modes are {', '.join(MODES)}")
        if ("playground" in meta["modes"]) != ("playground_example" in meta):
            sys.exit(f"{file}: playground_example and the mode playground belong together")
        if "sim_project" in meta and not (folder.parents[2] / "learn/circuits" / meta["sim_project"]).is_file():
            sys.exit(f"{file}: learn/circuits/{meta['sim_project']} does not exist")
        if "verify" in meta:
            kind, _, value = meta["verify"].partition(":")
            if kind not in VERIFY or bool(VERIFY[kind]) != value.isdigit():
                sys.exit(f"{file}: unknown verify {meta['verify']!r}")
        meta["number"], meta["name"] = number, meta["title"].removeprefix(prefix)
        lessons.append(meta)
    lessons.sort(key=lambda m: (m["module"], m["step"]))
    seen: dict[str, int] = {}
    for m in lessons:
        for p in m["prereqs"]:
            if p not in seen:
                sys.exit(f"{m['id']}: prerequisite {p} must be an earlier lesson")
        seen[m["id"]] = m["module"]
    groups = modules(lessons)
    if [g["module"] for g in groups] != list(range(len(PROOFS))):
        sys.exit("learn: there must be one PROOFS entry for each module")
    for g in groups:
        if [m["step"] for m in g["lessons"]] != list(range(1, len(g["lessons"]) + 1)):
            sys.exit(f"learn: module {g['module']} misses a step")
        if {m["module_title"] for m in g["lessons"]} != {g["title"]}:
            sys.exit(f"learn: module {g['module']} has more than one module_title")
    return lessons


def modules(lessons: list[dict]) -> list[dict]:
    out: list[dict] = []
    for m in lessons:
        if not out or out[-1]["module"] != m["module"]:
            out.append({"module": m["module"], "title": m["module_title"], "lessons": []})
        out[-1]["lessons"].append(m)
    for g in out:
        needs = {int(p.split("-")[0]) for m in g["lessons"] for p in m["prereqs"]} - {g["module"]}
        g["needs"] = max(needs) if needs else None
        g["minutes"] = sum(m["duration_min"] for m in g["lessons"])
        g["modes"] = [k for k in MODES if any(k in m["modes"] for m in g["lessons"])]
    return out


def split(md: str, src) -> list[tuple[str, str, list[str]]]:
    """(kind, argument, lines) for each heading, block and stretch of prose."""
    out: list[tuple[str, str, list[str]]] = []
    prose: list[str] = []
    lines, i, fence, tabs = md.split("\n"), 0, False, False

    def flush():
        if any(x.strip() for x in prose):
            out.append(("prose", "", prose[:]))
        prose.clear()

    while i < len(lines):
        line = lines[i]
        if line.strip().startswith("```"):
            fence = not fence
        elif line.startswith("::: "):
            tabs = True
        elif tabs and line.strip() == ":::":
            tabs = False
        elif line == "<!-- mode-picker -->":
            flush()
            out.append(("mode-picker", "", []))
            i += 1
            continue
        elif not fence and not tabs and line.startswith("## "):
            flush()
            out.append(("step", line[3:].strip(), []))
            i += 1
            continue
        elif not fence and not tabs and (m := re.fullmatch(r":::([a-z-]+)\s*(.*)", line.rstrip())):
            flush()
            body, code, depth = [], False, 0  # OS tabs ("::: tabs") may sit in a block
            i += 1
            while i < len(lines) and (code or depth or lines[i].rstrip() != ":::"):
                code ^= lines[i].strip().startswith("```")
                depth += not code and lines[i].startswith("::: ")
                depth -= not code and lines[i].rstrip() == ":::"
                body.append(lines[i])
                i += 1
            if i == len(lines):
                sys.exit(f"{src}: :::{m[1]} is not closed")
            out.append((m[1], m[2], body))
            i += 1
            continue
        prose.append(line)
        i += 1
    flush()
    return out


def lesson_renderer(base):
    """build-wiki.py's Renderer with the lesson blocks added."""

    class LessonRenderer(base):
        def __init__(self, page, known):
            super().__init__(page, known)
            self.quizzes = self.checks = 0
            self.hints: list[str] = []
            self.checklist: list[str] = []

        def en(self, lines: list[str], cls: str = "") -> str:
            cls = f' class="{cls}"' if cls else ""
            return f"<div{cls}{ONLY_EN}>\n{self.blocks(lines)}\n</div>"

        def en_inline(self, text: str) -> str:
            self.add_text(text)
            return f"<span{ONLY_EN}>{self.il(text)}</span>"

        def render(self, md: str) -> str:
            src, meta = self.page.src, self.page.meta
            parts = split(md, src)
            steps = [arg for kind, arg, _ in parts if kind == "step"]
            if steps != STEPS:
                sys.exit(f"{src}: the ## headings must be {', '.join(STEPS)}")
            kinds = [kind for kind, _, _ in parts]
            for need in ("predict", "lab", "check"):
                if need not in kinds:
                    sys.exit(f"{src}: needs a :::{need} block")
            if [a for k, a, _ in parts if k == "hint"] != ["1", "2", "3"]:
                sys.exit(f"{src}: needs :::hint 1, 2 and 3")
            out, i = [], 0
            while i < len(parts):
                kind, arg, body = parts[i]
                run = [parts[i]]
                if kind in ("mode", "hint"):
                    while i + len(run) < len(parts) and parts[i + len(run)][0] == kind:
                        run.append(parts[i + len(run)])
                i += len(run)
                if kind == "prose":
                    out.append(self.en(body, "lesson"))
                elif kind == "step":
                    hid = arg.lower()
                    self.ids.add(hid)
                    self.toc.append((2, hid, arg))
                    out.append(f'<h2 id="{hid}">{arg}</h2>')
                elif kind == "mode-picker":
                    out.append(mode_picker())
                elif kind == "mode":
                    out.append(self.modes(run))
                elif kind == "hint":
                    out.append(self.hint_list(run))
                elif kind in ("predict", "lab", "check"):
                    out.append(getattr(self, kind)(arg, body))
                elif kind == "deep-dive":
                    out.append(f'<aside class="deep-dive"><p class="card-label">Deep Dive</p>{self.en(body)}</aside>')
                else:
                    sys.exit(f"{src}: unknown block :::{kind}")
            shown = {a for k, a, _ in parts if k == "mode"}
            if shown and set(meta["modes"]) - {"cli"} - shown:
                sys.exit(f"{src}: a :::mode tab is missing for {set(meta['modes']) - shown}")
            return "\n".join(out)

        def heading(self, level, text):
            """Sub-headings are English prose, also under "On this page"."""
            count = len(self.toc)
            out = super().heading(level, text)
            self.toc[count:] = [(lv, hid, f"<span{ONLY_EN}>{t}</span>") for lv, hid, t in self.toc[count:]]
            return out

        def predict(self, arg, body):
            if arg or body.count("---") != 1:
                sys.exit(f"{self.page.src}: :::predict needs one line --- before the answer")
            at = body.index("---")
            return (f'<div class="predict">{self.en(body[:at])}<details><summary>Check your prediction</summary>'
                    f"{self.en(body[at + 1:])}</details></div>")

        def lab(self, arg, body):
            meta, cards = self.page.meta, []
            root = "../" * self.page.path.count("/")
            if "playground" in meta["modes"]:
                url = (f"{root}../?example={meta['playground_example']}&lesson={meta['id']}"
                       f"&return=wiki/{self.page.path}#playground")
                cards.append(("playground", f'<a class="welcome-cta" href="{html.escape(url)}">Try in Browser Playground</a>'
                              "<small>Nothing to install. The page notices when you reach the goal.</small>"))
            if "sim" in meta["modes"] and "sim_project" in meta:
                name = meta["sim_project"]
                cards.append(("sim", f'<a class="welcome-cta secondary" href="{root}learn/circuits/{name}" download>'
                              "Download the circuit</a>"
                              f"{self.code('sh', None, f'lowlvl-sim {name}')}"
                              "<small>Then press <kbd>Ctrl+U</kbd> in lowlvl-cli to flash your sketch into it.</small>"))
            if "hardware" in meta["modes"]:
                cards.append(("hardware", '<b class="lab-name">Run on a physical board</b>'
                              f"{self.code('sh', None, 'lowlvl-cli')}"
                              "<small>Press <kbd>Alt+P</kbd> to choose the board and <kbd>Ctrl+U</kbd> to upload.</small>"))
            elif "cli" in meta["modes"]:
                cards.append(("cli", '<b class="lab-name">Run in your terminal</b>'
                              f"{self.code('sh', None, 'lowlvl-cli')}"))
            task = self.en(body) if any(x.strip() for x in body) else ""
            return (f'<div class="lab">{task}<div class="lab-cards">'
                    + "".join(f'<div class="lab-card" data-lab="{k}">{c}</div>' for k, c in cards) + "</div></div>")

        def modes(self, run):
            self.tab_group += 1
            buttons, panels = [], []
            for k, (_, mode, body) in enumerate(run):
                if mode not in MODES or mode == "cli":
                    sys.exit(f"{self.page.src}: unknown :::mode {mode}")
                tid = f"t{self.tab_group}-{mode}"
                buttons.append(f'<button type="button" role="tab" id="{tid}" data-tab="{mode}" '
                               f'aria-selected="{"false" if k else "true"}" aria-controls="{tid}-p">{MODES[mode]}</button>')
                panels.append(f'<div class="tab-panel" role="tabpanel" id="{tid}-p" aria-labelledby="{tid}" '
                              f'data-tab="{mode}"{" hidden" if k else ""}>{self.en(body)}</div>')
            return (f'<div class="tabs" data-store="lowlvl_learn_mode"><div class="tab-list" role="tablist">'
                    f'{"".join(buttons)}</div>{"".join(panels)}</div>')

        def check(self, arg, body):
            rows = [x.strip() for x in body if x.strip()]
            if arg:
                self.quizzes += 1
                out, right = [], 0
                for row in rows:
                    m = re.fullmatch(r"\((x| )\) (.+?) :: (.+)", row)
                    if not m:
                        sys.exit(f"{self.page.src}: a quiz line is '( ) answer :: why', not {row!r}")
                    good = m[1] == "x"
                    right += good
                    out.append(f'<label><input type="radio" name="quiz-{self.quizzes}">{self.en_inline(m[2])}</label>'
                               f'<p class="why {"right" if good else "wrong"}" hidden>'
                               f'<b>{"✔ Correct" if good else "✕ Not quite"}</b> {self.en_inline(m[3])}</p>')
                if right != 1 or len(rows) < 2:
                    sys.exit(f"{self.page.src}: a quiz needs one right answer")
                return (f'<fieldset class="quiz"><legend><span class="card-label">Check yourself</span> '
                        f'{self.en_inline(arg)}</legend><div role="status">{"".join(out)}</div></fieldset>')
            out = []
            for row in rows:
                if not row.startswith("- [ ] "):
                    sys.exit(f"{self.page.src}: a checklist line is '- [ ] result', not {row!r}")
                out.append(f'<label><input type="checkbox" data-check="{self.checks}">{self.en_inline(row[6:])}</label>')
                self.checks += 1
                self.checklist.append(plain(row[6:]))
            return (f'<fieldset class="checklist"><legend class="card-label">Verify your work</legend>'
                    f'{"".join(out)}</fieldset>')

        def hint_list(self, run):
            names = ["Hint 1: a nudge", "Hint 2: where to look", "Hint 3: the solution"]
            self.hints = [plain("\n".join(body)) for _, _, body in run]
            return '<div class="hints">' + "".join(
                f"<details><summary>{names[k]}</summary>{self.en(body)}</details>"
                for k, (_, _, body) in enumerate(run)) + "</div>"

    return LessonRenderer


def pills(modes: list[str]) -> str:
    return '<span class="mode-pills">' + "".join(f'<span class="mode-pill">{MODES[m]}</span>' for m in modes) + "</span>"


def minutes(n: int) -> str:
    return f'<span class="mins">⏱ <span translate="no">{n}</span> min</span>'


def lesson_article(meta: dict, body: str, lessons: list[dict], inline) -> str:
    at = lessons.index(meta)
    before = lessons[at - 1] if at else None
    after = lessons[at + 1] if at + 1 < len(lessons) else None
    number = {m["id"]: m["number"] for m in lessons}
    names = {m["id"]: m["title"] for m in lessons}
    first = '<p class="lesson-needs">First: ' + " ".join(
        f'<a href="../{p}/" title="{html.escape(names[p])}">Lesson <span translate="no">{number[p]}</span></a>'
        for p in meta["prereqs"]) + "</p>" if meta["prereqs"] else ""
    goals = "".join(f"<li>{inline(x)}</li>" for x in meta["objectives"])
    if after:
        target = f'../{after["id"]}/'
        label = f'Lesson <span translate="no">{after["number"]}</span> →'
        mark, go = f"Mark Lesson Complete &amp; Continue to {label}", f"Continue to {label}"
    else:
        target, mark, go = "../", "Mark Lesson Complete &amp; Return to the Learning Hub →", "Return to the Learning Hub →"
    back = (f'<a class="lesson-prev" href="../{before["id"]}/">← Previous Lesson</a>' if before
            else '<a class="lesson-prev" href="../">← Learning Hub</a>')
    return f"""<article class="doc" data-lesson-page="{meta['id']}">
<p class="crumb">{html.escape(meta['module_title'])}</p>
<h1>{html.escape(meta['title'])}</h1>
<div class="lesson-meta"><span>Module <span translate="no">{meta['module']}</span> · Step <span translate="no">{meta['step']}</span></span>{minutes(meta['duration_min'])}{pills(meta['modes'])}</div>
{first}
<p class="english-only">This lesson is available in English only.</p>
<section class="objectives"><p class="card-label">In this lesson you will</p><ul{ONLY_EN}>{goals}</ul></section>
{body}
<nav class="lesson-foot" aria-label="Lesson navigation">
{back}
<div><button type="button" class="lesson-undo" hidden>✔ Completed · Undo</button>
<a class="welcome-cta lesson-done" href="{target}">{mark}</a>
<a class="welcome-cta lesson-next" href="{target}" hidden>{go}</a></div>
</nav>
</article>"""


def hub(lessons: list[dict]) -> tuple[str, list[tuple[int, str, str]]]:
    groups, cards, toc = modules(lessons), [], []
    for g in groups:
        n, count = g["module"], len(g["lessons"])
        toc.append((2, f"module-{n}", html.escape(g["title"])))
        rows = "".join(
            f'<li><a href="{m["id"]}/" data-lesson="{m["id"]}"><span class="num" translate="no">{m["number"]}</span> '
            f'{html.escape(m["name"])} <span class="tick" hidden>✔</span></a>{minutes(m["duration_min"])}</li>'
            for m in g["lessons"])
        notes = ['<span class="opt">Optional</span>'] if n in OPTIONAL else []
        if g["needs"] is not None:
            notes.append(f'<span>After Module <span translate="no">{g["needs"]}</span></span>')
        cards.append(
            f'<section class="module-card" data-module="{n}"><p class="card-label">Module <span translate="no">{n}</span></p>'
            f'<h2 id="module-{n}">{html.escape(g["title"])}</h2>'
            f'<p class="module-facts"><span><span translate="no">{count}</span> lessons</span>{minutes(g["minutes"])}'
            f'{"".join(notes)}{pills(g["modes"])}</p>'
            f'<progress max="{count}" value="0" aria-label="Module progress"></progress>'
            f'<p class="module-done"><span translate="no" data-done>0</span> of <span translate="no">{count}</span> completed</p>'
            f"<ol>{rows}</ol>"
            f'<p class="proof"><b>You finish with</b> <span>{html.escape(PROOFS[n])}</span></p></section>')
    start = lessons[0]["id"]
    art = f"""<article class="doc learn-hub">
<p class="crumb">Guided Learning</p>
<h1>Learn embedded programming, one short lesson at a time</h1>
<p class="lead">Predict what a sketch does, run it, look closer, change it and build your own. You can start in the browser, without a board.</p>
<section class="resume" aria-label="Your progress">
<p class="resume-count"><span translate="no" data-done>0</span> of <span translate="no">{len(lessons)}</span> lessons completed</p>
<progress max="{len(lessons)}" value="0" aria-label="Course progress"></progress>
<div class="welcome-actions"><a class="welcome-cta" id="learn-start" href="{start}/">Start Module <span translate="no">0</span> →</a>
<a class="welcome-cta" id="learn-resume" href="{start}/" hidden>Resume Lesson <span translate="no">0.1</span> →</a>
<a class="welcome-cta" id="learn-finished" href="../roadmap/start/" hidden>Course complete. Continue with the Learning Roadmap →</a></div>
</section>
{mode_picker()}
{"".join(cards)}
<section class="progress-tools"><h2 id="your-progress">Your progress</h2>
<p>Progress is saved only in this browser. There are no accounts, and nothing is sent anywhere. Export it to move to another computer.</p>
<p>In a terminal, <code>lowlvl-cli learn</code> lists the lessons, creates the starter files and checks your work. It keeps its own progress in <code>learn-progress.json</code>, in the settings folder. You can import that file here.</p>
<div><button type="button" id="learn-export">Export Progress (JSON)</button>
<button type="button" id="learn-import">Import Progress</button><input type="file" id="learn-file" accept="application/json,.json" aria-label="Progress file" hidden>
<button type="button" id="learn-reset">Reset Progress</button></div>
<div id="learn-confirm" hidden><p>Delete all lesson, checklist and lab progress in this browser?</p>
<button type="button" id="learn-reset-yes">Delete progress</button> <button type="button" id="learn-reset-no">Keep it</button></div>
<p id="learn-status" role="status"><span hidden data-say="imported">Progress imported.</span><span hidden data-say="bad">This file holds no lesson progress. Nothing was changed.</span><span hidden data-say="reset">Progress deleted.</span></p>
</section>
</article>"""
    toc.append((2, "your-progress", "Your progress"))
    return art, toc


def mode_picker() -> str:
    options = [("playground", "No Hardware (Browser)"), ("sim", "Circuit Simulator"), ("hardware", "Physical Board")]
    return ('<fieldset class="mode-picker"><legend>How do you want to work?</legend>' + "".join(
        f'<label><input type="radio" name="learn-mode" value="{k}"><span>{label}</span></label>' for k, label in options)
        + "<p>Lessons open with this choice. You can switch at any time.</p></fieldset>")


def manifest(lessons: list[dict], texts: dict[str, dict], files: dict[str, dict[str, str]], version: str) -> str:
    def verify(m):
        kind, _, value = m["verify"].partition(":")
        return {"kind": kind, **({VERIFY[kind]: int(value)} if value else {})}

    return json.dumps({
        "format": 1, "track": "guided-learning", "version": version,
        "modules": [{
            "module": g["module"], "title": g["title"], "optional": g["module"] in OPTIONAL,
            "duration_min": g["minutes"], "proof": PROOFS[g["module"]],
            "lessons": [{
                "id": m["id"], "slug": f"learn/{m['id']}/", "number": m["number"], "title": m["name"],
                **{k: m[k] for k in ("step", "duration_min", "difficulty", "modes", "prereqs", "objectives")},
                "playground_example": m.get("playground_example"), "sim_project": m.get("sim_project"),
                "verify": verify(m) if "verify" in m else None, "board": m.get("board"), "files": files[m["id"]], **texts[m["id"]],
            } for m in g["lessons"]],
        } for g in modules(lessons)],
    }, ensure_ascii=False, indent=1) + "\n"
