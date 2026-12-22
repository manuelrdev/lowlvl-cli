#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Index local textbooks: titles, contents, chapters and keyword -> pages.

Stores headings and page numbers only, never book text.
Usage: python3 scripts/index-books.py BOOK_DIR OUT_JSON   (needs pymupdf)
Pages: "pdf" is the 1-based page in the file, "print" the printed number.
"""
import collections, concurrent.futures as cf, json, re, sys, unicodedata
from pathlib import Path
import pymupdf

# concept -> regex alternatives (English | Portuguese)
KEYWORDS = {
 "ohms_law": r"ohm['’]s law", "power": r"\bwatt'?s law|power (?:dissipat|rating)", "series_parallel": r"series[- ]parallel",
 "voltage_divider": r"voltage[- ]divider", "pull_up": r"pull[- ]?up", "led": r"light[- ]emitting diode|\bLEDs?\b",
 "rc_time_constant": r"time constant|\bRC (?:circuit|network)", "capacitor": r"\bcapacitors?\b", "inductor": r"\binductors?\b",
 "kirchhoff": r"kirchhoff", "multimeter": r"multimeter|\bDMMs?\b|\bVOM\b", "continuity": r"continuity",
 "breadboard": r"breadboard", "oscilloscope": r"oscilloscope", "probe_scope": r"probe compensation|10[x×] probe|attenuat\w+ probe",
 "trigger": r"trigger (?:level|slope|source)|triggering", "duty_cycle": r"duty cycle", "rise_time": r"rise time",
 "schematic": r"schematic", "net_label": r"net label|off-page|interconnect", "decoupling": r"decoupling|bypass capacitor",
 "active_low": r"active[- ]low", "datasheet": r"data ?sheet", "abs_max": r"(?:absolute )?maximum ratings", "timing_diagram": r"timing diagram",
 "twos_complement": r"two['’]?s[- ]complement|2['’]?s[- ]complement|complemento (?:de|a) dois", "hexadecimal": r"hexadecimal",
 "logic_gate": r"logic gates?", "truth_table": r"truth tables?|tabela[- ]verdade", "flip_flop": r"flip[- ]flop",
 "setup_hold": r"setup time|hold time", "state_machine": r"state machine|finite[- ]state",
 "c_control_flow": r"instruç(?:ão|ões) de repetição|\bwhile loop|\bfor loop", "c_functions": r"protótipos? de função|function prototype",
 "c_arrays": r"\barrays?\b", "c_structs": r"\bstruct\b", "c_enum": r"\benum\b", "c_pointers": r"\bponteiros?\b|\bpointers?\b",
 "c_bitwise": r"bit a bit|bitwise", "c_bitfields": r"campos? de bits?|bit[- ]fields?", "c_const_static": r"\bstatic\b|\bextern\b",
 "c_volatile": r"\bvolatile\b", "c_dynamic_memory": r"\bmalloc\b", "cpp_templates": r"templates? de função|\btemplate\b", 
 "arduino": r"\barduino\b", "adc": r"analog[- ]to[- ]digital|\bADCs?\b", "pwm": r"\bPWM\b|pulse[- ]width modulat", "debounce": r"debounc",
 "mmio": r"memory[- ]mapped", "timer": r"\bprescaler|timer/counter|\btimers?\b", "interrupt": r"\binterrupts?\b",
 "uart": r"\bUART\b|baud rate", "spi": r"\bSPI\b", "i2c": r"\bI2C\b|\bI²C\b|\bTWI\b",
 "fetch_decode": r"fetch", "alu": r"\bALU\b", "register_file": r"register file", "program_counter": r"program counter",
 "pipelining": r"pipelin", "cache": r"\bcaches?\b", "exceptions": r"\bexceptions?\b", "riscv": r"RISC-V", "calling_convention": r"calling convention|stack frame|callee|preserved register",
 "linker": r"\blinker\b|\bloader\b", "stack": r"\bstack pointer|the stack\b", "rtos": r"\bRTOS\b|real[- ]time operating", "watchdog": r"watchdog",
 "semaphore_mutex": r"semaphore|mutex",
}
RX = {k: re.compile(v, re.I) for k, v in KEYWORDS.items() if k != "led"}
RX["led"] = re.compile(r"[Ll]ight[- ]emitting diode|\bLEDs?\b")

def clean(s): return re.sub(r"\s+", " ", unicodedata.normalize("NFKC", s)).strip()

def index(path):
    d = pymupdf.open(path)
    n = len(d)
    hits = collections.defaultdict(dict); offs = collections.Counter(); chars = 0
    heads = []
    toc = d.get_toc()
    labels = [d[i].get_label() for i in range(n)] if d.get_page_labels() else [""] * n
    for i in range(n):
        page = d[i]; t = page.get_text(); chars += len(t)
        for k, r in RX.items():
            c = len(r.findall(t))
            if c: hits[k][i + 1] = c
        ls = [x.strip() for x in t.splitlines() if x.strip()]
        for x in ls[:3] + ls[-3:]:
            m = re.fullmatch(r"(\d{1,4})", x) or re.match(r"^(\d{1,4})\s{1,}\D", x) or re.search(r"\D\s(\d{1,4})$", x)
            if m: offs[i + 1 - int(m[1])] += 1
        if not toc:
            for b in page.get_text("dict")["blocks"]:
                for l in b.get("lines", []):
                    s = clean("".join(p["text"] for p in l["spans"]))
                    if s and 3 < len(s) < 110: heads.append((round(max(p["size"] for p in l["spans"]), 1), i + 1, s))
    off, votes = offs.most_common(1)[0] if offs else (0, 0)
    def pr(p):
        if labels[p - 1]: return labels[p - 1]
        return str(p - off) if votes > n * .3 and p > off else None
    contents = [{"level": l, "title": clean(t), "pdf": p, "print": pr(p) if p > 0 else None} for l, t, p in toc]
    src = "bookmarks"
    # Bookmarks can be wrong or partial: also list numbered headings found in the text.
    seen, sections = set(), []
    for i in range(n):
        for m in re.finditer(r"(?m)^\s*((?:\d{1,2}|[A-C])\.\d{1,2}(?:\.\d{1,2})?)\s+([A-Z][A-Za-z][^\n.]{2,70})\s*$", d[i].get_text()):
            t = clean(m[1] + " " + m[2])
            sections.append({"title": t, "pdf": i + 1, "print": pr(i + 1)})
    if not toc:
        src = "headings"
        for sz, p, s in heads:
            m = re.match(r"^(\d{1,2})\.(\d{1,2})\s+[A-ZÀ-Ú]", s)
            if m: contents.append({"level": 2, "title": s, "pdf": p, "print": pr(p), "size": sz})
    top = {k: [{"pdf": p, "print": pr(p), "n": c} for p, c in sorted(v.items(), key=lambda x: (-x[1], x[0]))[:25]] for k, v in sorted(hits.items())}
    return {"file": path.name, "title": clean(d.metadata.get("title") or path.stem), "pages": n, "chars": chars,
            "printed_offset": off, "offset_votes": votes, "has_labels": bool(d.get_page_labels()),
            "contents_from": src, "contents": contents, "text_sections": sections, "keyword_pages": {k: len(v) for k, v in hits.items()}, "keywords": top}

if __name__ == "__main__":
    books = sorted(p for p in Path(sys.argv[1]).iterdir() if p.suffix.lower() == ".pdf")
    with cf.ProcessPoolExecutor(4) as ex: out = list(ex.map(index, books))
    Path(sys.argv[2]).write_text(json.dumps({"format": 1, "books": out}, ensure_ascii=False, indent=1), "utf8")
    for b in out: print(b["file"][:45], "|", b["pages"], "p | contents", len(b["contents"]), b["contents_from"], "| offset", b["printed_offset"], "votes", b["offset_votes"], "labels", b["has_labels"])
