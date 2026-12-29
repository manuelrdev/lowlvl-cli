/* SPDX-License-Identifier: Apache-2.0 */
/* Interactive CLI model. Arduino runs in the local interpreter. Host builds and devices are simulated. */
"use strict";

(function () {
  const $ = (id) => document.getElementById(id);
  const root = $("studio");
  if (!root) return;
  const E = window.lowlvlPlayground;
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

  /* ======================= examples ======================= */
  const BLINK_R4 = `// Blink.ino: Arduino UNO R4 WiFi
// The built-in LED blinks; the plotter shows its state.
const int LED = LED_BUILTIN;
int state = LOW;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
  Serial.println("UNO R4 WiFi ready");
}

void loop() {
  state = !state;
  digitalWrite(LED, state);
  Serial.print("led:");
  Serial.println(state);
  delay(500);
}
`;
  const XIAO = `// xiao_esp32s3_temp.ino: Seeed XIAO ESP32S3
// A 10k NTC thermistor on A0 (turn the A0 knob up to warm it).
// Above LIMIT the built-in LED turns on.
// Prints label:value pairs, so the Serial Plotter draws them.
const int SENSOR = A0;
const float BETA = 3950.0;
const float LIMIT = 30.0;
float smooth = 0;

float readCelsius() {
  int raw = analogRead(SENSOR);
  float ohms = 10000.0 * (1024 - raw) / (raw + 1);
  float kelvin = 1.0 / (1.0 / 298.15 + log(ohms / 10000.0) / BETA);
  return kelvin - 273.15;
}

void setup() {
  Serial.begin(115200);
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.println("XIAO ESP32S3 temperature logger");
}

void loop() {
  float c = readCelsius() + 0.4 * sin(millis() / 700.0);
  smooth = smooth == 0 ? c : smooth * 0.85 + c * 0.15;
  Serial.print("temp:");
  Serial.print(smooth, 2);
  Serial.print(",raw:");
  Serial.print(c, 2);
  Serial.print(",limit:");
  Serial.println(LIMIT, 1);
  digitalWrite(LED_BUILTIN, smooth > LIMIT ? HIGH : LOW);
  delay(120);
}
`;
  const FFT = `// fft_filter.cpp: C++20, runs on this computer (kind = "host")
// Smooths a noisy signal with a moving average and reports its strongest
// frequency with a small DFT.
#include <cmath>
#include <complex>
#include <cstdio>
#include <numbers>
#include <span>
#include <vector>

constexpr int N = 64;

std::vector<double> moving_average(std::span<const double> in, int width) {
  std::vector<double> out(in.size());
  double sum = 0;
  for (std::size_t i = 0; i < in.size(); ++i) {
    sum += in[i];
    if (i >= static_cast<std::size_t>(width)) sum -= in[i - width];
    out[i] = sum / std::min<std::size_t>(i + 1, width);
  }
  return out;
}

int strongest_bin(std::span<const double> x) {
  int best = 1;
  double best_mag = 0;
  for (int k = 1; k < N / 2; ++k) {
    std::complex<double> acc{0, 0};
    for (int n = 0; n < N; ++n)
      acc += x[n] * std::polar(1.0, -2 * std::numbers::pi * k * n / N);
    if (std::abs(acc) > best_mag) { best_mag = std::abs(acc); best = k; }
  }
  return best;
}

int main() {
  std::vector<double> signal(N);
  for (int n = 0; n < N; ++n)
    signal[n] = std::sin(2 * std::numbers::pi * 4 * n / N) + 0.35 * std::sin(n * 2.7);
  auto smooth = moving_average(signal, 4);
  for (int n = 0; n < N; ++n)
    std::printf("in:%.3f,filtered:%.3f\\n", signal[n], smooth[n]);
  std::printf("strongest bin: %d of %d\\n", strongest_bin(smooth), N / 2);
  return 0;
}
`;
  const R4 = { board: "Arduino UNO R4 WiFi", fqbn: "arduino:renesas_uno:unor4wifi", port: "COM4", flash: 262144, ram: 32768, base: [38552, 4120] };
  const XIAO_B = { board: "XIAO-ESP32-S3", fqbn: "esp32:esp32:XIAO_ESP32S3", port: "/dev/cu.usbmodem1101", flash: 3342336, ram: 327680, base: [289341, 20872] };
  const HOST = { board: "C++20 · this computer", fqbn: "host (clang++ -std=c++20)", port: "native", flash: 0, ram: 0, base: [0, 0] };
  const RGB = `// UNO R4 WiFi · RGB on pins 9, 10 and 11
void setup() {
  pinMode(LED_RED, OUTPUT);
  pinMode(LED_GREEN, OUTPUT);
  pinMode(LED_BLUE, OUTPUT);
  Serial.begin(115200);
}
void loop() {
  digitalWrite(9, HIGH);
  digitalWrite(LED_GREEN, LOW);
  digitalWrite(LED_BLUE, HIGH);
  Serial.println("red:1 green:0 blue:1");
  delay(600);
  digitalWrite(LED_RED, LOW);
  digitalWrite(LED_GREEN, HIGH);
  digitalWrite(11, LOW);
  Serial.println("red:0 green:1 blue:0");
  delay(600);
}`;
  const EXAMPLES = [
    {id:"header", file:"sensor.hpp",label:"sensor.hpp [C++20]",kind:"cpp",...HOST,code:`#pragma once
#include <cstdint>
namespace adc {
  constexpr float vref = 3.3f;
  constexpr uint32_t mask = 0xFFF;
  constexpr float volts(uint32_t raw) {
    return vref * (raw & mask) / mask;
  }
}
`},
    {id:"sensor",file:"sensor.cpp",label:"sensor.cpp [C++20]",kind:"cpp",...HOST,code:`#include "sensor.hpp"
#include <cassert>

int main() {
  assert(adc::volts(0) == 0);
  assert(adc::volts(0xFFF) == adc::vref);
  return 0;
}
`},
    { id: "blink", file: "Blink.ino", label: "Blink.ino [Uno R4 WiFi]", kind: "ino", code: BLINK_R4, ...R4 },
    { id:"rgb", file:"rgb_demo.ino", label:"rgb_demo.ino [Uno R4 WiFi]", kind:"ino", code:RGB, ...R4 },
    { id: "xiao", file: "xiao_esp32s3_temp.ino", label: "xiao_esp32s3_temp.ino [Seeed XIAO]", kind: "ino", code: XIAO, ...XIAO_B },
    { id: "fft", file: "fft_filter.cpp", label: "fft_filter.cpp [C++20]", kind: "cpp", code: FFT, ...HOST },
  ];
  for (const [key, ex] of Object.entries(E.EXAMPLES)) {
    if (key === "blink") continue;
    const id = key === "sensor" ? "potentiometer" : key; // "sensor" is sensor.cpp above
    const file = ex.title.replace(/\s*\(.*\)/, "").split(/[^A-Za-z0-9]+/).filter(Boolean)
      .map((w) => w[0].toUpperCase() + w.slice(1)).join("") + ".ino";
    EXAMPLES.push({ id, file, label: `${file} [Uno R4 WiFi]`, kind: "ino", code: ex.code, hint: ex.hint, more: true, ...R4 });
  }

  /* ======================= state ======================= */
  const S = {
    ex: EXAMPLES[0], win: 1, diags: [], live: [], style: "banner", running: false, gen: null,
    vt: 0, wall0: 0, speed: 1, pins: new Map(), button: false, pot: 600,
    serial: [], partial: "", plot: new Map(), plotOrder: [], verified: false, modal: null, raf: 0, lastDraw: 0,
  };

  /* ======================= themes ======================= */
  const ANSI = ["#1d1f24", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#c8ccd4",
    "#5c6370", "#ff7b86", "#b5e890", "#ffd68a", "#7cc4ff", "#de95f0", "#7fd8e2", "#ffffff"];
  const DEF = { fg: "#d0d4dc", bg: "#14171c" };
  const col = (v, fb) => !v || v === "reset" ? fb : v.startsWith("ansi:") ? ANSI[Number(v.slice(5)) & 15] : /^#[0-9a-f]{6}$/i.test(v) ? v : fb;
  const VARS = {
    "--alt":["ui.bg_alt","status"], "--elev":["ui.bg_elev","sel"], "--ok":["ui.ok"], "--acc2":["ui.accent2"], "--t-accent2":["ui.accent2"],
    "--t-bg": ["ui.bg", "bg"], "--t-fg": ["ui.fg", "fg"], "--t-accent": ["ui.accent"], "--t-muted": ["ui.muted"], "--t-border": ["ui.border"],
    "--t-sel": ["ui.selection_bg", "sel"], "--t-cur": ["ui.cursor_line_bg", "bg"], "--t-ln": ["ui.line_number"], "--t-ln-a": ["ui.line_number_active", "fg"],
    "--t-status-bg": ["ui.status_bg", "status"], "--t-status-fg": ["ui.status_fg", "fg"], "--t-tab-bg": ["ui.tab_active_bg", "status"],
    "--t-tab-fg": ["ui.tab_active_fg", "fg"], "--t-tab-in": ["ui.tab_inactive_fg"], "--t-err": ["diagnostics.error"], "--t-warn": ["diagnostics.warning"],
    "--t-info": ["diagnostics.info"], "--t-berr-bg": ["diagnostics.banner_error_bg"], "--t-berr-fg": ["diagnostics.banner_error_fg", "fg"],
    "--t-inline": ["diagnostics.inline_text"], "--kw": ["syntax.keyword"], "--ty": ["syntax.type"], "--fn": ["syntax.function"], "--str": ["syntax.string"],
    "--num": ["syntax.number"], "--cm": ["syntax.comment"], "--pp": ["syntax.preprocessor"], "--bi": ["syntax.arduino_builtin"], "--op": ["syntax.operator", "fg"],
    "--pu": ["syntax.punctuation", "fg"],
  };
  let THEMES = [];
  function applyTheme(t) {
    S.theme = t?.name || "Terminal Native";
    const term = $("st-term");
    const s = (t && t.slots) || {};
    const bg = col((s["ui.bg"] || {}).c, DEF.bg);
    const fg = col((s["ui.fg"] || {}).c, DEF.fg);
    const rgb=bg.slice(1).match(/../g).map(v=>parseInt(v,16));
    term.classList.toggle("scope-light",3*rgb[0]+6*rgb[1]+rgb[2]>1450);
    const fb = { bg, fg, sel: "#2a3340", status: "#1f242c" };
    for (const [v, [key, f]] of Object.entries(VARS)) {
      const c = col((s[key] || {}).c, fb[f || "fg"] || fg);
      term.style.setProperty(v, c);
    }
    const series = (t && t.series) || [];
    series.slice(0, 4).forEach((c, i) => term.style.setProperty(`--s${i}`, col(c, "#2ec4b6")));
    renderAll();
  }
  async function loadThemes() {
    const sel = $("st-theme");
    try { THEMES = await (await fetch("assets/themes.json")).json(); } catch (_) { THEMES = []; }
    for (const [src, label] of [["built-in", "Built-in"], ["community", "Theme gallery (download in-app)"]]) {
      const og = document.createElement("optgroup");
      og.label = label;
      THEMES.forEach((t, i) => {
        if ((t.source || "built-in") !== src) return;
        const o = document.createElement("option");
        o.value = String(i);
        o.textContent = t.name;
        og.append(o);
      });
      if (og.children.length) sel.append(og);
    }
    let name = "Lowlvl Dark";
    try { name = localStorage.getItem("lowlvl_theme") || name; } catch {}
    const start = Math.max(0, THEMES.findIndex(theme => theme.name === name));
    sel.value = String(start);
    applyTheme(THEMES[start]);
    sel.addEventListener("change", () => applyTheme(THEMES[Number(sel.value)]));
  }

  /* ======================= syntax highlighting ======================= */
  const KW = new Set("if else for while do return break continue switch case default static const constexpr void struct class public private protected new delete true false nullptr sizeof auto template typename using namespace inline volatile unsigned signed".split(" "));
  const TY = new Set("int float double char bool long short uint8_t uint16_t uint32_t int8_t int16_t int32_t int64_t uint64_t size_t TaskHandle_t String byte word boolean".split(" "));
  const BI = new Set("pinMode digitalWrite digitalRead analogRead analogWrite delay delayMicroseconds millis micros Serial HIGH LOW INPUT OUTPUT INPUT_PULLUP LED_BUILTIN A0 A1 A2 A3 map constrain tone noTone random Wire SPI std".split(" "));
  const TOK = /(\/\/.*|\/\*[\s\S]*?\*\/)|("(?:\\.|[^"\\])*"?|'(?:\\.|[^'\\])*'?)|(^\s*#\s*\w+[^\n]*)|(\b0b[01]+\b|\b0x[0-9a-fA-F]+\b|\b\d+(?:\.\d+)?(?:[eE][-+]?\d+)?[fFuUlL]*\b)|([A-Za-z_]\w*)(?=\s*\()|([A-Za-z_]\w*)|([{}()[\];,])/gm;
  function highlight(src) {
    let out = "";
    let last = 0;
    src.replace(TOK, (m, cm, str, pp, num, fn, id, pu, off) => {
      out += esc(src.slice(last, off));
      last = off + m.length;
      let cls = "";
      if (cm) cls = "cm"; else if (str) cls = "str"; else if (pp) cls = "pp"; else if (num) cls = "num";
      else if (fn) cls = KW.has(fn) ? "kw" : BI.has(fn) ? "bi" : TY.has(fn) ? "ty" : "fn";
      else if (id) cls = KW.has(id) ? "kw" : TY.has(id) ? "ty" : BI.has(id) ? "bi" : "";
      else if (pu) cls = "pu";
      out += cls ? `<span class="${cls}">${esc(m)}</span>` : esc(m);
      return m;
    });
    return out + esc(src.slice(last));
  }

  /* ======================= linter ======================= */
  // Strip comments and string/char contents, keeping positions (for the scanners).
  function blank(src) {
    let out = "";
    let i = 0;
    while (i < src.length) {
      const c = src[i], n = src[i + 1];
      if (c === "/" && n === "/") { while (i < src.length && src[i] !== "\n") { out += " "; i++; } continue; }
      if (c === "/" && n === "*") {
        const end = src.indexOf("*/", i + 2);
        const stop = end < 0 ? src.length : end + 2;
        while (i < stop) { out += src[i] === "\n" ? "\n" : " "; i++; }
        continue;
      }
      if (c === '"' || c === "'") {
        out += c; i++;
        while (i < src.length && src[i] !== c && src[i] !== "\n") { if (src[i] === "\\") { out += " "; i++; } out += " "; i++; }
        if (src[i] === c) { out += c; i++; }
        continue;
      }
      out += c; i++;
    }
    return out;
  }
  const posOf = (src, idx) => { const before = src.slice(0, idx); const line = before.split("\n").length; return { line, col: idx - before.lastIndexOf("\n") }; };

  function brackets(clean) {
    const stack = [];
    const pair = { ")": "(", "]": "[", "}": "{" };
    const lines = clean.split("\n");
    let idx = 0;
    for (const line of lines) {
      if (/^\s*#/.test(line)) { idx += line.length + 1; continue; }
      for (let k = 0; k < line.length; k++) {
        const c = line[k];
        if (c === "(" || c === "[" || c === "{") stack.push({ c, i: idx + k });
        else if (c in pair) {
          const top = stack[stack.length - 1];
          if (!top) return { i: idx + k, msg: `expected declaration before '${c}' token` };
          if (top.c !== pair[c]) {
            const want = { "(": ")", "[": "]", "{": "}" }[top.c];
            return { i: idx + k, msg: `expected '${want}' before '${c}' token` };
          }
          stack.pop();
        }
      }
      idx += line.length + 1;
    }
    if (stack.length) {
      const top = stack[stack.length - 1];
      const want = { "(": ")", "[": "]", "{": "}" }[top.c];
      return { i: clean.trimEnd().length, msg: `expected '${want}' at end of input`, note: top.i };
    }
    return null;
  }

  const NO_SEMI_START = /^(if|for|while|switch|else|do|case|default|template|namespace|class|struct|enum|union|public|private|protected|extern|#)\b/;
  function semicolons(src, clean) {
    const lines = clean.split("\n");
    const raw = src.split("\n");
    const out = [];
    let depthParen = 0;
    for (let i = 0; i < lines.length; i++) {
      const t = lines[i].trim();
      const before = depthParen;
      for (const ch of lines[i]) { if (ch === "(") depthParen++; else if (ch === ")") depthParen--; }
      if (!t || before > 0 || depthParen > 0) continue;
      if (/^#/.test(t) || NO_SEMI_START.test(t)) continue;
      if (/[;{}:,([\\]$/.test(t) || /(&&|\|\||[-+*/%=<>?&|^!~.])$/.test(t)) continue;
      let j = i + 1;
      while (j < lines.length && !lines[j].trim()) j++;
      const next = j < lines.length ? lines[j].trim() : "";
      if (/^[{.?:)&|+\-*/<>=]/.test(next) || /^<</.test(next)) continue; // continued or a block follows
      if (/\)\s*(const)?$/.test(t) && /^\{/.test(next)) continue;
      out.push({ sev: "error", line: i + 1, col: raw[i].replace(/\s+$/, "").length + 1, msg: "expected ';' after expression" });
      if (out.length >= 3) break;
    }
    return out;
  }

  function lint(src, kind, file) {
    const clean = blank(src);
    const b = brackets(clean);
    if (b) {
      const p = posOf(src, b.i);
      return [{ sev: "error", ...p, msg: b.msg, file }];
    }
    if (kind === "ino") {
      try {
        const prog = E.parse(E.lex(src));
        const miss = ["setup", "loop"].filter((f) => !prog.funcs.has(f));
        if (miss.length) return miss.map((f) => ({ sev: "error", line: 1, col: 1, msg: `undefined reference to '${f}()': every sketch needs setup() and loop()`, file }));
        return [];
      } catch (e) {
        if (e instanceof E.CompileError) return [{ sev: "error", line: e.line, col: e.col, msg: e.message, file }];
        return [{ sev: "error", line: 1, col: 1, msg: String(e.message || e), file }];
      }
    }
    const d = semicolons(src, clean).map((x) => ({ ...x, file }));
    if (!file.endsWith(".hpp") && !/\bint\s+main\s*\(/.test(clean)) d.push({ sev: "error", line: 1, col: 1, msg: "undefined reference to 'main': a C++ program needs int main()", file });
    return d;
  }

  /* ======================= editor ======================= */
  const code = $("st-code"), hl = $("st-hl"), gutter = $("st-gutter");
  function lineInfo() {
    const v = code.value;
    const p = code.selectionStart;
    const before = v.slice(0, p);
    return { line: before.split("\n").length, col: p - before.lastIndexOf("\n") };
  }
  function renderEditor() {
    const src = code.value;
    const lines = src.split("\n");
    const shown = S.diags.length ? S.diags : S.live;
    const byLine = new Map();
    for (const d of shown) if (!byLine.has(d.line)) byLine.set(d.line, d);
    const cur = document.activeElement === code ? lineInfo().line : -1;
    gutter.innerHTML = lines.map((_, i) => {
      const n = i + 1;
      if (byLine.has(n)) return `<span class="e">✖${String(n).padStart(3)}</span>`;
      return n === cur ? `<span class="a">${String(n).padStart(4)}</span>` : String(n).padStart(4);
    }).join("\n") + "\n\n";
    const inline = S.style === "inline" || !S.diags.length;
    hl.innerHTML = lines.map((l, i) => {
      const d = byLine.get(i + 1);
      if (!d) return syntax ? highlight(l) : esc(l);
      const c = Math.max(0, Math.min(l.length, d.col - 1));
      const a = l.slice(0, c), bpart = l.slice(c, c + Math.max(1, (l.slice(c).match(/^\w+/) || [" "])[0].length)), rest = l.slice(c + bpart.length);
      const ghost = inline && (S.style === "inline" || S.live.length) ? `<span class="ghost">  ✖ ${esc(d.msg)}</span>` : "";
      return `<span class="eline">${highlight(a)}<span class="squig">${esc(bpart || " ")}</span>${highlight(rest)}${ghost}</span>`;
    }).join("\n") + "\n\n\n";
    syncScroll();
  }
  function syncScroll() {
    hl.scrollTop = code.scrollTop;
    hl.scrollLeft = code.scrollLeft;
    gutter.scrollTop = code.scrollTop;
  }
  function jumpTo(d) {
    setWin(2);
    const lines = code.value.split("\n");
    let idx = 0;
    for (let i = 0; i < d.line - 1 && i < lines.length; i++) idx += lines[i].length + 1;
    idx += Math.max(0, d.col - 1);
    code.focus();
    code.setSelectionRange(idx, idx);
    const lh = parseFloat(getComputedStyle(code).lineHeight) || 19;
    code.scrollTop = Math.max(0, (d.line - 1) * lh - code.clientHeight / 2);
    syncScroll();
    renderEditor();
    renderStatus();
  }

  /* ======================= diagnostics display ======================= */
  function renderDiags(okMsg) {
    const banner = $("st-banner"), toast = $("st-toast"), drawer = $("st-drawer");
    banner.hidden = toast.hidden = drawer.hidden = true;
    banner.classList.remove("ok");
    toast.classList.remove("ok");
    const d = S.diags;
    const fmt = (x) => `${x.file || S.ex.file}:${x.line}:${x.col}`;
    if (!d.length) {
      if (okMsg) {
        if (S.style === "toast") { toast.hidden = false; toast.classList.add("ok"); toast.innerHTML = `<b>✓</b> ${esc(okMsg)}`; clearTimeout(toast._t); toast._t = setTimeout(() => { toast.hidden = true; }, 3500); }
        else if (S.style === "drawer") { drawer.hidden = false; drawer.innerHTML = `<div class="head">Problems (0) · ${esc(okMsg)}</div>`; }
        else if (S.style === "banner") { banner.hidden = false; banner.classList.add("ok"); banner.textContent = ` ✓ ${okMsg}`; }
      }
      renderEditor();
      return;
    }
    const first = d[0];
    const more = d.length > 1 ? ` (+${d.length - 1} more)` : "";
    if (S.style === "banner") {
      banner.hidden = false;
      banner.textContent = ` ✖ ERROR ${fmt(first)} ${first.msg}${more} · click to jump · F8 next`;
    } else if (S.style === "toast") {
      toast.hidden = false;
      toast.innerHTML = `<b>✖ ${d.length} error${d.length > 1 ? "s" : ""}</b><br>${esc(fmt(first))}<br>${esc(first.msg)}<br><span class="c-mut">click to jump · F7 expand</span>`;
    } else if (S.style === "drawer") {
      drawer.hidden = false;
      drawer.innerHTML = `<div class="head">Problems (${d.length}) · click to jump · F8 next</div>` +
        d.map((x, i) => `<button type="button" data-i="${i}"><span class="sev">✖</span> ${esc(fmt(x))}  ${esc(x.msg)}</button>`).join("");
    }
    renderEditor();
  }
  $("st-banner").addEventListener("click", () => { if (S.diags[0]) jumpTo(S.diags[0]); });
  $("st-toast").addEventListener("click", () => { if (S.diags[0]) jumpTo(S.diags[0]); else $("st-toast").hidden = true; });
  $("st-drawer").addEventListener("click", (e) => { const b = e.target.closest("button[data-i]"); if (b) jumpTo(S.diags[Number(b.dataset.i)]); });

  function verify(quiet) {
    const d = lint(code.value, S.ex.kind, S.ex.file);
    $("console").textContent=t("Browser simulation")+" · "+S.ex.file+"\n"+(d.length?d.map(v=>v.line+":"+v.col+" "+v.msg).join("\n"):"✓ "+t("Verify"));
    S.diags = d;
    S.live = [];
    S.verified = !d.length;
    window.lowlvlLab.event({ type: "verify", ok: S.verified });
    if (!quiet) {
      setWin(2);
      renderDiags(d.length ? "" : S.ex.kind === "cpp" ? `${S.ex.file}: no errors (browser check; the IDE runs clang++)` : `Verify: ${S.ex.file} compiles (browser check)`);
      setStep(d.length ? `✖ ${d.length} error${d.length > 1 ? "s" : ""}: fix and Verify again` : "✓ Verified", d.length ? 0 : undefined);
    }
    renderStatus();
    renderHome();
    return !d.length;
  }
  let liveT = 0;
  code.addEventListener("input", () => {
    buffers.set(S.ex.id,code.value);fileTabs();
    if (S.diags.length) { S.diags = []; renderDiags(""); }
    renderEditor();
    clearTimeout(liveT);
    liveT = setTimeout(() => { S.live = lint(code.value, S.ex.kind, S.ex.file); renderEditor(); renderStatus(); }, 650);
  });
  code.addEventListener("scroll", syncScroll);
  for (const ev of ["keyup", "click", "focus", "blur"]) code.addEventListener(ev, () => { renderStatus(); if (ev !== "keyup") renderEditor(); });
  code.addEventListener("keydown", (e) => {
    if (e.key === "Tab" && !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      const { selectionStart: a, selectionEnd: b } = code;
      code.setRangeText("  ", a, b, "end");
      code.dispatchEvent(new Event("input"));
    } else if (e.key === "Enter" && !e.shiftKey && S.diags.length && S.style === "banner" && !$("st-banner").hidden && e.ctrlKey) {
      e.preventDefault();
      jumpTo(S.diags[0]);
    }
  });

  function injectBug() {
    stop();
    setWin(2);
    const lines = code.value.split("\n");
    // the last statement ending in ';' inside a function body loses its ';'
    let target = -1;
    for (let i = lines.length - 1; i >= 0; i--) {
      if (/^\s{2,}\S.*;\s*$/.test(lines[i]) && !/^\s*(for|return)\b/.test(lines[i])) { target = i; break; }
    }
    if (target < 0) { for (let i = lines.length - 1; i >= 0; i--) if (lines[i].trim() === "}") { target = i; lines[i] = ""; break; } }
    else lines[target] = lines[target].replace(/;\s*$/, "");
    code.value = lines.join("\n");
    verify(false);
    if (S.diags[0]) jumpTo(S.diags[0]);
  }

  /* ======================= windows & status ======================= */
  const tabs = [...document.querySelectorAll("#st-tabs [data-win]")];
  function focusCategory() {
    $("panel-6").querySelector(`[data-do="group-${category}"]`)?.focus({preventScroll:true});
  }
  // The real IDE dims Serial, Plotter and Run without a board and explains why.
  let plugged=true;
  // Project mode badge (Arduino | C/C++ | RTOS), like Code Studio's [Mode: …].
  const MODES=[["arduino","Arduino"],["cpp","C / C++"],["freertos","RTOS · FreeRTOS"],["zephyr","RTOS · Zephyr"],["qnx","RTOS · QNX"],["vxworks","RTOS · VxWorks"],["auto","Auto-detect from files"]];
  let modeOverride="auto";
  const modeOf=()=>modeOverride!=="auto"?modeOverride:S.ex.kind==="cpp"?"cpp":"arduino";
  const modeBadge=()=>{const m=modeOf();return "Mode: "+(m==="arduino"?"Arduino":m==="cpp"?"C++17 · CMake":m==="freertos"?"FreeRTOS · posix":m==="zephyr"?"Zephyr · native_sim":m==="qnx"?"QNX · qemu_x86_64":"VxWorks · qemu_x86_64");};
  // Native programs and simulator/QEMU targets never need a board.
  const plotReady=()=>plugged||modeOf()!=="arduino";
  const runReady=()=>plugged||modeOf()!=="arduino";
  function markBoardTools(){
    for(const b of tabs)b.classList.toggle("unavailable",(b.dataset.win==="3"&&!plugged)||(b.dataset.win==="4"&&!plotReady()));
  }
  function noBoard(then){
    const form=localDialog("No Board Connected",`<p>${tr("Plug in a USB board with a data cable, or link lowlvl-sim, then press Ctrl+U. Verify works without a board.")}</p><p class="nb-note" hidden>${tr("Still no board. Try another cable or USB port.")}</p><div class="nb-actions"><button type="button" id="nb-rescan">[R] ${tr("Rescan Ports")}</button><button type="button" id="nb-boards">[B] ${tr("Boards Manager")}</button></div>`);
    form.querySelector("#local-close").textContent="[Esc] "+t("Close");
    const rescan=()=>{if(plugged){$("local-close").click();then();}else form.querySelector(".nb-note").hidden=false;};
    const boards=()=>{$("local-close").click();setWin(1);activate(7);};
    $("nb-rescan").onclick=rescan;$("nb-boards").onclick=boards;
    form.addEventListener("keydown",e=>{const k=e.key.toLowerCase();if(k==="r"){e.preventDefault();rescan();}else if(k==="b"){e.preventDefault();boards();}});
    $("nb-rescan").focus();
  }
  function setWin(n, remember = true) {
    $("cancel-board")?.click();
    $("back-home")?.click();
    if (n>6&&!installed.has(n-7)){setStep(t("{name} is optional. Open window 5, press 2 for Packages and install it.").replace("{name}",["RTOS/GDB","Hex/Mem/SVD"][n-7]));return;}
    if ((n===3&&!plugged)||(n===4&&!plotReady())) return noBoard(()=>setWin(n,remember));
    if (remember && n !== S.win) {
      rememberView();
    }
    S.win = n;
    window.lowlvlLab.event({ type: "window", win: n });
    if(n===6) collapsed=false;
    for (const b of tabs) b.setAttribute("aria-selected", String(Number(b.dataset.win) === n));
    for (const w of root.querySelectorAll(".t-win")) w.hidden = Number(w.dataset.win) !== n;
    renderHome();
    if (n !== 2 && document.activeElement === code) $("st-term").focus({preventScroll:true});
    if (n === 2) {renderEditor();fileTabs();}
    if (n === 6) focusCategory();
    if (n === 3) renderSerial(true);
    if (n === 4) renderPlot();
    renderStatus();
  }
  tabs.forEach((b) => b.addEventListener("click", () => setWin(Number(b.dataset.win))));
  $("st-term").addEventListener("keydown", (e) => {
    if (e.defaultPrevented) return;
    const key = e.key, n = Number(key);
    if(e.repeat && ["Escape","Enter"," "].includes(key)){e.preventDefault();return;}
    if(key==="Escape" && !S.modal?.busy){
      if(performance.now()-lastEscape<400){
        lastEscape=-Infinity;e.preventDefault();
        if(S.modal?.picker)closePicker(false);
        $("back-home")?.click();$("cancel-board")?.click();
        historyStack.length=0;setWin(1,false);focusTile();return;
      }
      lastEscape=performance.now();
    }else lastEscape=-Infinity;
    if(!S.modal && S.win===2 && split && e.altKey && key.toLowerCase()==="l"){e.preventDefault();perform("link");return;}

    const inText = e.target === code || e.target === $("tx-command");
    if ($("cancel-board")) {
      if (key === "Escape") { e.preventDefault(); $("cancel-board").click(); }
      else if (key === "Enter" && e.target.matches("input")) {
        e.preventDefault(); $("st-modal").querySelector(".catalog button")?.click();
      }
      return;
    }
    if (S.modal?.picker) {
      if (key === "Tab") {
        const choices = [...picker.querySelectorAll("button")];
        const at = choices.indexOf(document.activeElement);
        choices[(at + (e.shiftKey ? -1 : 1) + choices.length) % choices.length].focus();
        e.preventDefault(); return;
      }
      if (key === "Enter" && e.target.matches("button")) return;
      if (key === "Escape") closePicker(false);
      else if (S.modal.palette && key === "Enter") openPicker();
      else if (!S.modal.palette && key === "Enter") closePicker(true);
      else if (!S.modal.palette && ["ArrowUp","ArrowDown","j","k"].includes(key))
        preview(S.modal.index + (["ArrowDown","j"].includes(key) ? 1 : -1));
      else return;
      e.preventDefault(); return;
    }
    if (S.modal) return;
    if($("back-home")){if(key==="/"&&!e.target.matches("input")){e.preventDefault();root.querySelector(".manager-demo input")?.focus();return;}
      if(key==="Escape"){
        if(e.target.matches("input")){e.target.value="";e.target.dispatchEvent(new Event("input"));$("back-home").focus();return;}
        $("back-home").click();
      }
      if(key==="ArrowRight"&&!e.target.matches("input")){root.querySelector(".manager-demo section button")?.focus();return;}
      if(key==="ArrowLeft"&&!e.target.matches("input")){root.querySelector(".manager-demo .catalog button")?.focus();return;}
      if(key==="ArrowDown"||key==="ArrowUp"){e.preventDefault();const bs=[...root.querySelectorAll(".catalog button")];bs[Math.max(0,Math.min(bs.length-1,bs.indexOf(e.target)+(key==="ArrowDown"?1:-1)))]?.focus();}
      return;
    }
    if (key === "Escape") {
      e.preventDefault();
      if(e.target.matches("input")){e.target.value="";e.target.dispatchEvent(new Event("input"));$("st-term").focus();return;}
      const prev=historyStack.pop();
      if(prev)({category,collapsed,doctor,pkg,selected}=prev);
      setWin(prev?.win||1,false);
      if (S.win === 1) focusTile(); else if(S.win!==6) $("st-term").focus({preventScroll:true});
      return;
    }
    if(e.target.matches("input")&&!e.altKey&&!e.ctrlKey)return;
    if(e.altKey){
      const c=e.code.replace(/^Key|^Digit/,"").toLowerCase();
      if(S.win===2&&/^[1-9]$/.test(c)){e.preventDefault();const id=tabIds()[+c-1];if(id)openFile(id);return;}
      if(S.win===2){
        const op=({n:"new-file",o:"open-file",w:"close-file",s:"split",f4:"split",p:"plot-choice",f8:"problems"})[c];
        if(op){e.preventDefault();perform(op);return;}
      }
      if(S.win===3&&"pchtbd".includes(c)){
        e.preventDefault();
        if(c==="p")serialPaused=!serialPaused;
        if(c==="c")$("st-clear").click();
        if(c==="h")$("hexlify").click();
        if(c==="t")timestamps=!timestamps;
        if(c==="b")perform("baud");
        if(c==="d")decode=!decode;
        renderSerial(true);return;
      }
      if(S.win===4&&"pmgrabd".includes(c)){
        e.preventDefault();if(c==="d")return detach();
        if(c==="p")paused=!paused;else if(c==="m")scope.advanced=!scope.advanced;
        else{scope.advanced=true;scopeAction(c);}renderPlot();return;
      }
      if([5,6].includes(S.win)&&c==="f"){e.preventDefault();root.querySelector(".t-win:not([hidden]) input")?.focus();return;}
      if(S.win===5&&"id12sep".includes(c)){
        e.preventDefault();
        if(c==="1"||c==="2")perform(c==="1"?"section-libraries":"section-packages");
        else if("sep".includes(c))perform("preset-"+"sep".indexOf(c));
        else perform(libSection==="libraries"?(c==="d"?"lib-remove":"lib-install"):"install");
        return;
      }
      if(S.win===6&&"tdup".includes(c)){
        e.preventDefault();if(c==="t")return openPicker();
        category=c==="p"?2:c==="u"?5:4;collapsed=false;panels();if(c==="u")perform("update");return;
      }
    }
    if([1,2].includes(S.win)&&e.altKey&&e.code==="KeyE"){e.preventDefault();examplesDialog();return;}
    const command=e.metaKey||e.ctrlKey||(mod==="Cmd"&&e.altKey&&["KeyN","KeyW","KeyO","Comma"].includes(e.code));
    if(command&&e.code==="KeyN"){e.preventDefault();draft();return;}
    if((e.ctrlKey||e.metaKey)&&e.code==="KeyP"){e.preventDefault();openPicker(true);return;}
    if(key==="F8"&&S.win===2){e.preventDefault();perform("problems");return;}
    if(command && (key===","||e.code==="Comma")){e.preventDefault();setWin(6);return;}
    if(S.win===2){
      if(command && ["KeyR","KeyU"].includes(e.code)){e.preventDefault();perform(e.code==="KeyR"?"verify":"run");return;}
      const op=command?({o:"open-file",n:"new-file",w:"close-file"})[e.code.slice(3).toLowerCase()]:key==="F4"?"split":null;
      if(op){e.preventDefault();perform(op);return;}
    }
    if(!command && !e.altKey && [5,6].includes(S.win)){
      if(key==="/"){e.preventDefault();root.querySelector(".t-win:not([hidden]) input")?.focus();return;}
      if(S.win===5&&e.target.tagName!=="INPUT"){
        if(["Tab","ArrowLeft","ArrowRight","1","2","3"].includes(key)){e.preventDefault();const order=["libraries","packages","rtos"];perform("section-"+(/^[123]$/.test(key)?order[+key-1]:order[(order.indexOf(libSection)+(key==="ArrowLeft"?2:1))%3]));return;}
        if(libSection==="rtos"&&(key==="f"||key==="F")){e.preventDefault();perform("rtos-filter");return;}
        if(["ArrowUp","ArrowDown"].includes(key)){
          e.preventDefault();const d=key==="ArrowUp"?-1:1;
          if(libSection==="rtos")rtos=Math.max(0,Math.min(rtosRows().length-1,rtos+d));
          else if(libSection==="libraries")lib=Math.max(0,Math.min(libRows().length-1,lib+d));else pkg=Math.max(0,Math.min(pkgRows().length-1,pkg+d));
          panels();return;
        }
        const ops=libSection==="rtos"?{Enter:"rtos-new"}:libSection==="libraries"?{Enter:"lib-install",i:"lib-install",d:"lib-remove",a:"lib-include",g:"lib-github"}:{Enter:"install",i:"install",d:"install"," ":"mark",s:"preset-0",e:"preset-1",p:"preset-2"};
        const op=ops[key];
        if(op){
          e.preventDefault();
          const r=pkgRows()[pkg],has=r?.kind==="pkg"&&installed.has(r.i);
          if(libSection==="packages"&&((key==="d"&&!has)||(key==="i"&&has&&!marked.size)))return;
          perform(op);return;
        }
      }
    }
    if(S.win===4&&key==="F3"){e.preventDefault();scopeAction("baud");return;}
    if(S.win===4&&!command&&key.toLowerCase()==="g"){scope.grid=!scope.grid;renderPlot();return;}
    if (key === "F1") { e.preventDefault(); openPicker(true); return; }
    if (S.win === 1 && key.startsWith("Arrow")) { e.preventDefault(); move(key); return; }
    if (S.win === 1 && key === "Enter" && e.target === $("st-term")) {
      e.preventDefault(); activate(selected); return;
    }
    if (S.win === 4 && !e.altKey && !e.ctrlKey && !e.metaKey && ["1","2","3","4"," "].includes(key)) {
      e.preventDefault(); toggleTrace(key); return;
    }
    if((e.ctrlKey||e.metaKey)&&key.toLowerCase()==="s"&&S.win===2){ e.preventDefault();saveBuffer();return; }
    if(S.win===4&&!e.ctrlKey&&!e.metaKey&&["p","r","a","b","x","t","+","-","ArrowLeft","ArrowRight"].includes(key)){
      e.preventDefault(); scopeAction(key); return;
    }
    if(S.win>=5&&key.startsWith("Arrow")){
      e.preventDefault();
      const panel=root.querySelector(".t-win:not([hidden]) .workspace");
      const side=key==="ArrowLeft"?"aside":key==="ArrowRight"?"section":e.target.closest("section")&&panel.querySelector("section").contains(e.target)?"section":"aside";
      if(S.win===6 && key==="ArrowLeft"){focusCategory();return;}
      if(S.win===6 && key==="ArrowRight" && collapsed){collapsed=false;panels();}
      const buttons=[...panel.querySelectorAll(":scope > "+side+" button:not([hidden])")];
      const old=buttons.indexOf(e.target);
      const delta=key==="ArrowUp"?-1:key==="ArrowDown"?1:0;
      const index=old<0?0:Math.max(0,Math.min(buttons.length-1,old+delta));
      if(S.win===6 && side==="aside" && buttons[index]){
        category=Number(buttons[index].dataset.do.split("-")[1]);
        collapsed=false;panels();focusCategory();return;
      }
      buttons[index]?.focus();return;
    }
    if (n >= 1 && n <= 8 && (e.ctrlKey || e.metaKey || (!e.altKey&&!inText))) {
      e.preventDefault();
      setWin(n);
      // Keep keyboard focus inside the terminal: the editor is hidden on other windows.
      if (n === 2) code.focus(); else if(n!==6) $("st-term").focus({ preventScroll: true });
    } else if ((e.ctrlKey || e.metaKey) && (e.key === "r" || e.key === "R")) {
      e.preventDefault(); target(false);
    } else if ((e.ctrlKey || e.metaKey) && (e.key === "u" || e.key === "U")) {
      e.preventDefault(); target(true);
    } else if (e.key === "F8" && S.diags.length) {
      e.preventDefault();
      const li = lineInfo().line;
      jumpTo(S.diags.find((d) => d.line > li) || S.diags[0]);
    } else if (e.key === "F7" && S.style === "toast" && S.diags.length) {
      e.preventDefault();
      $("st-toast").innerHTML = S.diags.map((d) => `<b>✖</b> ${esc(`${d.line}:${d.col}`)} ${esc(d.msg)}`).join("<br>");
    }
  });

  function renderStatus() {
    const errs = (S.diags.length ? S.diags : S.live).length;
    const li = lineInfo();
    markBoardTools();
    const parts = ["lowlvl-cli v"+model.version,plugged||S.ex.kind==="cpp"?S.ex.board:t("No board"), S.ex.kind==="cpp" ? S.ex.port : plugged ? S.ex.port + " @ " + (S.baud || 115200) : "—",
      (errs ? "✖ " : "✔ ") + errs + " err", `Ctrl+S ${t("Save")} · Ctrl+R ${t("Verify")} · Ctrl+U ${t("Upload / Run")} · ${shortcut(",")} ${t("Preferences")} · ${shortcut("F1")} · Esc`, S.theme];
    if (S.win === 2) parts.splice(2,0,altLabel()+"+1..9 · "+altLabel()+"+W",`Ln ${li.line}, Col ${li.col}`);
    $("st-status").textContent = parts.join(" │ ");
    $("st-title").textContent = `lowlvl-cli v${model.version} — ${S.ex.file}`;
  }

  /* ======================= Home window ======================= */
  function cols(el) {
    const probe = document.createElement("span");
    probe.textContent = "0000000000";
    el.append(probe);
    const w = probe.getBoundingClientRect().width / 10 || 8;
    probe.remove();
    return Math.max(40, Math.floor((el.clientWidth - 28) / w));
  }
  const t = key => window.lowlvlI18n.label(key);
  const tr = key => esc(t(key));
  function shortcut(k){return (mod==="Cmd"&&["N","W","O",",","F1","F4","F8"].includes(k)?"Opt+":k.startsWith("F")?"":"Ctrl+")+k;}
  let mod = /mac/i.test(navigator.platform) ? "Cmd" : "Ctrl";
  const syncKeys=os=>{mod=os==="macos"?"Cmd":"Ctrl";fileTabs();renderStatus();};
  document.querySelectorAll("[data-platform]").forEach(el=>el.addEventListener("click",()=>syncKeys(el.dataset.platform)));
  let linked=false, packets=[], lastEscape=-Infinity;
  root.addEventListener("pointerdown",()=>{lastEscape=-Infinity;});

  const historyStack = [];
  function rememberView() {
    historyStack.push({win:S.win,category,collapsed,doctor,pkg,selected});
    if (historyStack.length > 32) historyStack.shift();
  }
  const marked=new Set(), cores=new Set(["Arduino UNO R4 WiFi","ESP32"]),closed=new Set();
  // Presets: [S] Student, [E] Firmware, [P] ARM/RISC-V Pro (same as the TUI).
  const presets=[[1,4],[0,1,2,3,5,6,9],[2,5,7,8]];
  // Library & Package Manager: tab 5 has a Libraries and a Packages section.
  let libSection="libraries", lib=0, libQuery="", showChangelog=true, mouseOn=true;
  // RTOS Manager catalog: the same bundled boards as assets/catalog/rtos-boards.json.
  const RTOS_NAMES=["FreeRTOS","Zephyr","QNX","VxWorks"];
  const RTOS_KINDS={mcu:"Microcontroller",sbc:"Application processor / SBC",sim:"Simulator (no hardware)"};
  let rtos=0, rtosFilter=0;
  const rtosRows=()=>model.rtos.filter(b=>{
    const q=libQuery.trim().toLowerCase();
    if(q&&![b.name,b.vendor,b.cpu,b.arch,...b.rtos.map(r=>r.target)].join(" ").toLowerCase().includes(q))return false;
    if(!rtosFilter)return true;
    const os=["freertos","zephyr","qnx","vxworks"][rtosFilter-1];
    return b.rtos.some(r=>r.os===os&&r.status!=="unsupported")||(rtosFilter>2&&b.mmu);
  });
  // My Boards: the boards you own; Boards Manager opens on them (persisted locally).
  const MY_DEFAULT=[["XIAO-ESP32-S3","esp32:esp32:XIAO_ESP32S3",true],["XIAO-ESP32-C6","esp32:esp32:XIAO_ESP32C6",false],["Arduino UNO R4 WiFi","arduino:renesas_uno:unor4wifi",true],["Arduino UNO R3","arduino:avr:uno",false]];
  let myBoards=MY_DEFAULT.map(b=>b.slice());
  try{const saved=JSON.parse(localStorage.getItem("lowlvl:my-boards")||"null");if(Array.isArray(saved))myBoards=saved.filter(b=>Array.isArray(b)&&typeof b[0]==="string").slice(0,64);}catch{}
  const saveMine=()=>{try{localStorage.setItem("lowlvl:my-boards",JSON.stringify(myBoards));}catch{}};
  // Storage & Cleanup: the author's measured dry run (GB), shown as an example.
  const STORAGE=[["Installer archives (staging/)",2.3,4.2,true],["Older core & tool versions",0,6.4,true],["Platforms none of My Boards use",0,0.9,false],["ESP32 chip SDKs & compilers not in My Boards",2.4,2.4,true],["Build caches, temp builds & old logs",0,0,true]];
  function storageDialog(back){
    const picked=STORAGE.map(c=>c[3]);let ide=false;
    const total=()=>STORAGE.reduce((n,c,i)=>n+(picked[i]?c[1]+((ide||i===0)?c[2]:0):0),0);
    const form=localDialog("Storage & Cleanup",`<pre class="storage-usage">lowlvl-cli data   ~/Developer/lowlvl-cli/arduino-data   11.1 GB\nArduino IDE data  ~/Library/Arduino15                 20.3 GB</pre><div class="storage-rows"></div><label class="storage-ide"><input type="checkbox" id="st-ide"> ${tr("Also clean the Arduino IDE folder")}</label><p class="nb-note" id="st-total"></p><div class="nb-actions"><button type="button" id="st-clean">[Enter] ${tr("Clean Selected")}</button></div>`);
    const rows=form.querySelector(".storage-rows"),note=form.querySelector("#st-total");
    const draw=()=>{rows.innerHTML=STORAGE.map((c,i)=>`<button type="button" data-cat="${i}" aria-pressed="${picked[i]}">${picked[i]?"[x]":"[ ]"} ${esc(tr(c[0]))}${i===3?" ("+t("keeps")+" esp32c6, esp32s3)":""}<span>${c[1].toFixed(1)} GB · ${c[2].toFixed(1)} GB</span></button>`).join("");
      note.textContent=t("Selected")+": "+total().toFixed(1)+" GB · "+t("nothing is deleted before [Y]");};
    rows.onclick=e=>{const b=e.target.closest("[data-cat]");if(b){picked[+b.dataset.cat]=!picked[+b.dataset.cat];draw();}};
    form.querySelector("#st-ide").onchange=e=>{ide=e.target.checked;draw();};
    form.querySelector("#st-clean").onclick=()=>{
      const n=total().toFixed(1);
      form.querySelector(".nb-actions").innerHTML=`<button type="button" id="st-yes">[Y] ${tr("Yes, Delete")}</button><button type="button" id="st-no">[N] ${tr("No, Cancel")}</button>`;
      note.textContent=t("Delete")+" "+n+" GB? "+t("This cannot be undone.");
      form.querySelector("#st-yes").onclick=()=>{note.textContent=t("Freed")+" "+n+" GB · "+t("Browser simulation");form.querySelector(".nb-actions").replaceChildren();};
      form.querySelector("#st-no").onclick=()=>{form.querySelector(".nb-actions").innerHTML=`<button type="button" id="st-clean2">[Enter] ${tr("Clean Selected")}</button>`;form.querySelector("#st-clean2").onclick=()=>{const close=$("local-close");close.onclick=()=>{};storageDialog(back);};draw();};
      form.querySelector("#st-yes").focus();
    };
    if(back){const close=form.querySelector("#local-close"),done=close.onclick;close.onclick=()=>{done();back();};}
    draw();form.querySelector("[data-cat]").focus();
  }
  const libInstalled=new Map([["ArduinoJson","7.0.4"],["Servo","1.2.2"]]);
  let optimization="-O0", tabSize=2;

  let meter = 0, selected = 0, preferred = 0;
  const model = window.lowlvlManifest;
  const groups = [model.quick, ["Blink.ino","rgb_demo.ino","sensor.hpp","sensor.cpp"], model.tools];
  const rows = [[7,8],[9,10],[11,15,16],[12,13,14]];
  const buffers = new Map(), saved = new Map();
  let split = false, secondary = "header", hex = false;
  const scope = {trigger:0,advanced:false, axes:true, grid:true, cursors:true, zoom:1, offset:0, a:.25, b:.75, active:null, drag:null};
  // Preferences → Braille Plotter: Baud rate match (Auto follows Serial.begin) and Plotter baud rate
  const PLOT_BAUDS = [9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600];
  const plotterBaud = {match:"Auto", rate:115200};
  const OPT = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent) ? "Opt" : "Alt";
  const linkBaud = () => plotterBaud.match === "Auto" ? (S.baud || 115200) : plotterBaud.rate;
  function cyclePlotBaud() {
    const i = PLOT_BAUDS.indexOf(plotterBaud.rate);
    plotterBaud.rate = PLOT_BAUDS[(i + 1) % PLOT_BAUDS.length];
    plotterBaud.match = "Manual";
  }
  const installed = new Set();
  let pkg = 0, category = 0, collapsed = false, doctor = 0, check = "", probe = 0;
  let task = 0, halted = false, word = 0x40021000, syntax = true;
  const checks = ["Config file","Themes","Terminal","arduino-cli","clang","clang++","gcc","clangd","clang-format","clang-tidy","cppcheck","gdb","Arduino cores","Serial","Python"];
  const tasks = [["adc","Running",128],["uart","Blocked",12],["idle","Ready",256]];
  const sample = id => EXAMPLES.find(x=>x.id===id);
  const textFor = id => buffers.get(id) ?? sample(id).code;
  const isDirty = id => sample(id).draft || textFor(id) !== (saved.get(id) ?? sample(id).code);
  const action = (id,label,on) => `<button type="button" data-do="${id}" ${on===undefined?"":`aria-pressed="${on}"`}>${tr(label)}</button>`;
  function selectBoard() {
    const modal = $("st-modal");
    const boards = [R4, XIAO_B, {...XIAO_B,board:"XIAO-ESP32-C6",fqbn:"esp32:esp32:XIAO_ESP32C6"}, {...XIAO_B, board:"ESP32S3 Dev Module", fqbn:"esp32:esp32:esp32s3"}];
    modal.innerHTML = `<div class="theme-card" translate="no" role="dialog" aria-labelledby="board-title">
      <b id="board-title">${tr("Select Board")}</b>
      <input aria-label="${tr("Search")}" placeholder="${tr("Search")}">
      <div class="catalog"></div><button id="cancel-board">Esc ↩</button></div>`;
    modal.style.top = $("files").offsetHeight + "px";
    modal.hidden = false;
    $("cancel-board").onclick = () => {
      modal.hidden = true;
      modal.style.removeProperty("top");
      modal.replaceChildren();
      $("st-term").focus({preventScroll:true});
    };
    const input = modal.querySelector("input"), list = modal.querySelector(".catalog");
    input.oninput = () => {
      list.replaceChildren();
      for (const board of boards) {
        const row = board.board + " · " + board.fqbn;
        if (!row.toLowerCase().includes(input.value.trim().toLowerCase())) continue;
        const button = document.createElement("button");
        button.textContent = row;
        button.onclick = () => {
          stop(true);
          S.ex = {...S.ex, ...board};
          $("st-board-name").textContent = board.board;
          $("st-port").textContent = board.port + " · 115200 baud";
          setMem(0, 0);
          renderStatus();
          $("cancel-board").click();
          if(boardAuto) checkBoard();
        };
        list.append(button);
      }
    };
    input.oninput();
    input.focus();
  }
  const opened=new Set(["blink","rgb","header","sensor"]);
  const tabIds=()=>[...opened].filter(id=>!closed.has(id));
  const altLabel=()=>mod==="Cmd"?"Opt":"Alt";
  let inlinePlot=false, detached=null, serialPaused=false, timestamps=false, decode=false;
  function fileTabs() {
    opened.add(S.ex.id);closed.delete(S.ex.id);
    const ids=tabIds(),alt=altLabel();
    if(ids.length<2)split=false;
    if(!ids.includes(secondary)||secondary===S.ex.id)secondary=ids.find(i=>i!==S.ex.id);
    const tabs=ids.map(id=>action("file-"+id,sample(id).file+(sample(id).preview?" [Example]":"")+(isDirty(id)?" ●":""),id===S.ex.id)+action("close-"+id,"×")).join("");
    const tool=(id,label,key)=>{const off=(id==="run"&&!runReady())||(id==="plot-choice"&&!plotReady());return action(id,t(label)+" ("+key+")",id==="split"?split||inlinePlot:undefined).replace("<button ",off?'<button class="unavailable" ':"<button ");};
    $("files").innerHTML=`<div class="code-tabs">${tabs}${action("new-file","[+]")}${S.ex.kind==="cpp"?"":action("select-board",t("Select Board"))}</div>
      <div class="code-tools">${tool("run","Run","Ctrl+U")}${tool("verify","Verify","Ctrl+R")}${tool("save","Save","Ctrl+S")}${tool("examples","Examples",alt+"+E")}${action("sim","[Sim]")}${tool("split","Split",alt+"+S")}${tool("plot-choice","Plotter",alt+"+P")}${action("opt",optimization+" ▾")}${action("mode","["+modeBadge()+"]")}</div>`+
      (split?action("link",alt+"+L "+t("Link A ↔ B"),linked):"");
    const other=$("other-file");
    other.hidden=!split;
    $("studio-plot").hidden=!inlinePlot;
    if(inlinePlot)renderPlot();
    if (split) other.innerHTML=(linked?`<div class="packet-demo">${action("send-a","A → B")} ${action("send-b","B → A")} ${action("sync-proto","shared_proto.h")}<pre>${esc(packets.join("\n"))}</pre></div>`:"")+`<b>${esc(sample(secondary).file)}</b><pre class="t-hl">${syntax?highlight(textFor(secondary)):esc(textFor(secondary))}</pre>`;
  }
  function openFile(id) {
    if (S.ex.id !== id) {
      if (secondary===id) secondary=S.ex.id;
      loadExample(id,true);
    }
    setWin(2);
    code.focus();
  }
  const folders = new Set(["sketches","sketches/workshop"]);
  function draft(source=window.LOWLVL_EXAMPLES[0][3],name=""){
    let n=1;while(tabIds().some(id=>sample(id).file==="Untitled-"+n+".ino"))n++;
    const id="draft"+EXAMPLES.length,file=(name||"Untitled-"+n)+".ino";
    EXAMPLES.push({...sample("blink"),...(S.ex.kind==="ino"?S.ex:{}),id,file,label:file,draft:!name,preview:!!name,code:source});
    $("st-example").add(new Option(file,id));openFile(id);
  }
  function localDialog(title,body){
    const m=$("st-modal");m.hidden=false;
    m.innerHTML=`<form class="theme-card local-preview" translate="no"><b>${tr(title)}</b>${body}<button type="button" id="local-close">[Esc] ${tr("Cancel")}</button></form>`;
    const form=m.querySelector("form");
    $("local-close").onclick=()=>{m.hidden=true;m.replaceChildren();$("st-term").focus();};
    form.onkeydown=e=>{e.stopPropagation();if(e.key==="Escape"){e.preventDefault();$("local-close").click();}};
    return form;
  }
  // lowlvl-sim, the companion circuit simulator: how the simulated board
  // appears in ENVIRONMENT STATUS once it is linked.
  function simDialog(){
    localDialog("Circuit Simulator (lowlvl-sim)",`<pre>Board  : [SIM] Arduino Uno
Port   : sim://127.0.0.1:47321 (${esc(t("Virtual USB"))})
Status : ● ${esc(t("Connected to lowlvl-sim"))}
Update : ${esc(t("simulated board (virtual)"))}</pre><p>${esc(t("Ctrl+U flashes the simulated board. Its serial output and probes appear in the Serial Monitor and Plotter."))}</p>`);
  }
  function choose(title,rows,index,select){
    const form=localDialog(title,rows.map((row,i)=>`<button type="button" data-choice="${i}">[${i+1}] ${esc(row)}</button>`).join(""));
    const buttons=[...form.querySelectorAll("[data-choice]")];
    const pick=i=>{$("local-close").click();select(i);};
    buttons.forEach((b,i)=>{b.onclick=()=>pick(i);b.onfocus=()=>index=i;});
    form.addEventListener("keydown",e=>{
      if(["ArrowUp","ArrowDown"].includes(e.key)){e.preventDefault();buttons[(index+(e.key==="ArrowUp"?-1:1)+buttons.length)%buttons.length].focus();}
      else if(/^[1-9]$/.test(e.key)&&buttons[+e.key-1]){e.preventDefault();pick(+e.key-1);}
    });
    buttons[index].focus();
  }
  function target(upload){
    const ids=tabIds(),start=i=>{if(ids[i]!==S.ex.id)openFile(ids[i]);if(upload)run();else verify(false);};
    if(ids.length===1)return start(0);
    choose("Select Tab to Compile / Upload",ids.map(id=>{const x=sample(id);return x.file+" · "+(x.folder||x.board);}),ids.indexOf(S.ex.id),start);
  }
  function detach(){
    detached=window.open("","_blank","popup,width=940,height=600");
    if(!detached){inlinePlot=true;split=false;setWin(2);return;}
    const doc=detached.document;doc.title="lowlvl-cli · "+t("Browser simulation");
    const pre=doc.createElement("pre");pre.style="font:16px/20px monospace;height:95vh;overflow:hidden;white-space:pre";
    doc.body.style="background:#141622;color:#b8e2ff";doc.body.append(pre);
    const sheet=doc.createElement("link");sheet.rel="stylesheet";sheet.href=new URL("assets/style.css",document.baseURI);doc.head.append(sheet);
    pre.onclick=plotEl.onclick;bindScope(pre);
    doc.onkeydown=e=>{if(e.key==="Escape")detached.close();};
    renderPlot();
  }
  function plotChoice(){
    if(inlinePlot){inlinePlot=false;fileTabs();return;}
    choose("Plotter",[t("Split Plotter Here"),t("Open Plotter in New Window")],0,i=>{
      if(i)return detach();split=false;inlinePlot=true;fileTabs();
    });
  }
  function closeFile(id){
    const ids=tabIds(),i=ids.indexOf(id);
    closed.add(id);const next=ids[i+1]||ids[i-1];
    if(next)openFile(next);else draft();
  }
  function examplesDialog(){
    const form=localDialog("Built-in Examples",`<input placeholder="[/] ${tr("Search")}"><div class="workspace"><select size="10"></select><pre></pre></div><button>${tr("Open as New Sketch")}</button>`);
    const q=form.querySelector("input"),select=form.querySelector("select"),preview=form.querySelector("pre");
    const list=[...window.LOWLVL_EXAMPLES,["Examples for Seeed Studio XIAO","XIAO AnalogRead","A0",window.LOWLVL_EXAMPLES[3][3]]];
    select.onchange=()=>{preview.textContent=list[select.value]?.[3]||"";};
    q.oninput=()=>{select.replaceChildren();let g;list.forEach(([group,name],i)=>{
      if(!(group+" "+name).toLowerCase().includes(q.value.toLowerCase()))return;
      if(!g||g.label!==group){g=document.createElement("optgroup");g.label=group;select.append(g);}
      g.append(new Option(name,i));
    });select.selectedIndex=0;select.onchange();};
    form.onsubmit=e=>{e.preventDefault();if(select.selectedIndex<0)return;const src=preview.textContent;$("local-close").click();draft(src,list[select.value][1]);};
    select.ondblclick=()=>form.requestSubmit();q.oninput();q.focus();
  }
  function saveBuffer() {
    if(S.ex.draft||S.ex.preview){
      const form=localDialog("Save Sketch / File",`<label>${tr("Program Name")} <input required maxlength="80"></label><label>${tr("Destination Folder")} <select></select></label><button type="button" id="folder-add">+ ${tr("New Folder")}</button><button>${tr("Save Here")}</button>`);
      const input=form.querySelector("input"),dir=form.querySelector("select");
      folders.forEach(f=>dir.add(new Option(f,f)));
      $("folder-add").onclick=()=>{const s=prompt(t("New Folder"));if(!s||!/^[\w-]+$/.test(s))return;const f=dir.value+"/"+s;folders.add(f);dir.add(new Option(f,f));dir.value=f;};
      form.onsubmit=e=>{e.preventDefault();let name=input.value.trim();if(!/^[\w-]+(?:\.[\w-]+)*$/.test(name))return;
        if(!name.includes("."))name+=".ino";S.ex.file=name;S.ex.draft=false;S.ex.preview=false;S.ex.folder=dir.value;
        $("st-example").selectedOptions[0].textContent=name;$("local-close").click();saveBuffer();};
      input.focus();return;
    }
    buffers.set(S.ex.id, code.value);
    saved.set(S.ex.id,code.value);
    try { localStorage.setItem("lowlvl:file:"+S.ex.id,code.value); } catch {}
    fileTabs();
    $("console").textContent="✓ "+t("Save")+" · "+S.ex.file;
  }
  let boardAuto=false, intervalIndex=2;
  const intervals=[1,6,12,24,72,168];
  const boardStates=new Map();
  function boardState(){
    return boardStates.get(S.ex.fqbn) || (boardAuto?"checking...":"automatic checks off");
  }
  // ---- Library & Package Manager (same catalogs as the TUI) ----
  const norm=v=>String(v).toLowerCase();
  const matches=(text,q)=>norm(q).split(/\s+/).filter(Boolean).every(w=>norm(text).includes(w));
  function libRows(){
    return model.libraries.filter(l=>!libQuery||matches([l.name,l.summary,l.author,l.category,l.header].join(" "),libQuery))
      .sort((a,b)=>(libInstalled.has(b.name)-libInstalled.has(a.name)));
  }
  function pkgRows(){
    return [...model.packages.map((p,i)=>({kind:"pkg",i,text:[p.label,p.name,p.category,p.description].join(" ")})),
      ...model.boards.map((b,i)=>({kind:"board",i,text:[b.id,b.name,b.maintainer,b.description,...b.boards].join(" ")}))]
      .filter(r=>!libQuery||matches(r.text,libQuery));
  }
  const libMeta=l=>({name:l.name,badge:"[ARDUINO INDEX]",summary:l.summary,author:l.author,category:l.category,version:t("latest from the Arduino Library Registry"),
    arch:l.architectures.replace("*",t("all (*)")),deps:t("Resolved by arduino-cli on install"),size:t("On-demand · 0 MB idle RAM"),url:l.url,
    usageTitle:"Usage",usage:["#include <"+l.header+">",...l.usage.split("|")]});
  const pkgMeta=p=>({name:p.name,badge:"[LOWLVL PKG]",summary:p.description,author:"lowlvl-cli project",category:p.category,version:p.version,
    arch:p.architectures,deps:p.dependencies.join(", "),size:(p.disk_bytes/1024).toFixed(1)+" KB · "+t("runs on demand · 0 MB idle RAM"),
    url:"https://github.com/manuelrdev/lowlvl-cli/tree/main/packages/"+p.id,usageTitle:"Included components",
    usage:["Commands: "+p.commands.join(" · "),"Usage: "+p.usage,"CLI: lowlvl-cli --install-package "+p.id]});
  const boardMeta=b=>({name:b.name,badge:"[3RD-PARTY]",summary:b.description,author:b.maintainer,category:t("Board support platform"),version:b.version+" (catalog)",
    arch:b.id.split(":")[1],deps:t("Toolchains are fetched by arduino-cli on install"),size:t("On-demand · 0 MB idle RAM"),url:b.url,usageTitle:"Included boards",
    usage:["Platform id: "+b.id,`Boards (${b.boardCount}): `+b.boards.join(", "),"arduino-cli core install "+b.id+" --additional-urls "+b.url]});
  function detailsHtml(m,version){
    const grid=[["Author / Maintainer",m.author],["Category",m.category],["Version",version&&version!==m.version?m.version+" ("+t("installed")+" v"+version+")":m.version],
      ["Architectures",m.arch],["Dependencies",m.deps],["Size / Footprint",m.size],["Source / URL",m.url]];
    return `<div class="details"><b>${esc(m.name)}</b><div class="lpm-badges"><span>${m.badge}</span> <span class="${version?"ok":""}">${version?"[INSTALLED v"+esc(version)+"]":"[AVAILABLE]"}</span></div>
      <p>${esc(m.summary)}</p><dl>${grid.map(([k,v])=>`<dt>${tr(k)}</dt><dd>${esc(v||"—")}</dd>`).join("")}</dl>
      <pre class="usage"><b>${tr(m.usageTitle)}</b>\n${m.usage.map(esc).join("\n")}</pre></div>`;
  }
  // [Y] Yes, Install | [N] No, Cancel — browsing never downloads anything.
  function confirmInstall(title,rows,yes){
    const form=localDialog(title,`<dl class="confirm">${rows.map(([k,v])=>`<dt>${tr(k)}</dt><dd>${esc(v)}</dd>`).join("")}</dl><div class="nb-actions"><button type="button" id="yn-yes">[Y] ${tr("Yes, Install")}</button><button type="button" id="yn-no">[N] ${tr("No, Cancel")}</button></div><p class="nb-note">${tr("Nothing downloads before Y.")}</p>`);
    const close=form.querySelector("#local-close");close.hidden=true;
    const no=()=>{close.click();$("console").textContent=t("Install cancelled. Nothing was downloaded.");};
    const ok=()=>{close.click();yes();panels();};
    $("yn-yes").onclick=ok;$("yn-no").onclick=no;
    form.addEventListener("keydown",e=>{const k=e.key.toLowerCase();if(k==="y"){e.preventDefault();ok();}else if(k==="n"){e.preventDefault();no();}});
    $("yn-yes").focus();
  }
  function askLibrary(name){
    const l=model.libraries.find(v=>v.name===name);
    if(!l)return;
    confirmInstall(`Install ${l.name} (${t("latest")} · Arduino Library Registry)?`,[["Download from","Arduino Library Registry (downloads.arduino.cc)"],["Runs",`arduino-cli lib install "${l.name}"`],["Adds","#include <"+l.header+">"]],
      ()=>{libInstalled.set(l.name,"latest");$("console").textContent="✓ "+l.name+" · "+t("Browser simulation");});
  }
  function askPackages(list){
    const ps=list.map(i=>model.packages[i]);
    confirmInstall(ps.length===1?`Install ${ps[0].name} (v${ps[0].version} · lowlvl-cli package)?`:`Install ${ps.length} lowlvl-cli packages?`,
      [["Packages",ps.map(p=>p.name).join(", ")],["Download from","github.com/manuelrdev/lowlvl-cli (checksum-pinned tool.py)"],["Adds",ps.map(p=>p.commands.join(" ")).join(" · ")]],
      ()=>{list.forEach(i=>installed.add(i));marked.clear();renderMeter();});
  }
  function askBoard(b){
    confirmInstall(`Install ${b.name} (${b.version} · 3rd-party)?`,[["Board index URL",b.url],["Runs",`arduino-cli core install ${b.id} --additional-urls <url>`],["Adds",b.boards.slice(0,6).join(", ")]],
      ()=>{cores.add(b.id);$("console").textContent="✓ "+b.id+" · "+t("Browser simulation");});
  }
  function whatsNew(){
    const html=esc(model.changelog).split("\n").map(l=>l.startsWith("### ")?`<b>${l.slice(4)}</b>`:l.startsWith("- ")?"• "+l.slice(2).replace(/\*\*/g,"").replace(/`/g,""):l).join("\n");
    const form=localDialog(`Updated to lowlvl-cli v${model.version} — What's New`,`<pre class="changelog">${html}</pre><div class="nb-actions"><button type="button" id="cl-never">[D] ${tr("Don't show again")}</button></div>`);
    form.querySelector("#local-close").textContent="[Enter / Esc] "+t("Close");
    const never=()=>{showChangelog=false;try{localStorage.setItem("lowlvl:show-changelog","0");}catch{} $("local-close").click();panels();};
    $("cl-never").onclick=never;
    form.addEventListener("keydown",e=>{if(e.key.toLowerCase()==="d"){e.preventDefault();never();}else if(e.key==="Enter"){e.preventDefault();$("local-close").click();}});
    $("local-close").focus();
  }
  function panels() {
    $("st-tab-editor").textContent="2: "+t("Code Studio");
    $("st-tools").textContent="5: "+t("Libs & Pkgs");
    tabs.find(el=>el.dataset.win==="6").textContent="6: "+t("Preferences");
    for (let i=0;i<2;i++) tabs.find(el=>+el.dataset.win===7+i).hidden=!installed.has(i);
    if(S.win<5) return;
    const host=S.win===5?$("tool-panel"):$("panel-"+S.win);
    let left="", right="";
    if(S.win===5){
      const libs=libRows(), rows=pkgRows();
      const head=`<div class="lpm-head"><b>${tr("Library & Package Manager")}</b> ${action("section-libraries","[1: "+t("Libraries")+"]",libSection==="libraries")}${action("section-packages","[2: "+t("Packages")+"]",libSection==="packages")}${action("section-rtos","[3: RTOS]",libSection==="rtos")}</div>`;
      if(libSection==="rtos"){
        const boards=rtosRows();
        rtos=Math.min(rtos,Math.max(0,boards.length-1));
        const b=boards[rtos];
        left=head+action("rtos-filter","[F] RTOS: "+(rtosFilter?RTOS_NAMES[rtosFilter-1]:t("all")))+`<small>${tr("Boards")} (${boards.length})</small>`+boards.map((v,i)=>action("rtos-"+i,["freertos","zephyr","qnx","vxworks"].map((o,j)=>v.rtos.some(r=>r.os===o&&r.status!=="unsupported")&&(v.mmu||j<2)?"FZQV"[j]:"·").join("")+" "+v.name,i===rtos)).join("");
        right=b?`<b>${esc(b.name)}</b><pre>${esc(b.vendor+" · "+t(RTOS_KINDS[b.kind]||b.kind)+" · "+b.arch+"\nCPU "+b.cpu+"\nMMU "+(b.mmu?"yes":"no")+" · flash "+b.flash+" · RAM "+b.ram)}\n\n${esc(["freertos","zephyr","qnx","vxworks"].map((o,j)=>{const r=b.rtos.find(x=>x.os===o);return j>1&&!b.mmu?"✕ "+RTOS_NAMES[j]+" — "+t("needs an MMU"):r&&r.status!=="unsupported"?"✔ "+RTOS_NAMES[j]+" · "+r.status+(r.target?" · "+r.target:""):"– "+RTOS_NAMES[j];}).join("\n"))}</pre>${b.mmu?"":`<p>${tr(model.rtosNote)}</p>`}<div class="lpm-actions">${action("rtos-new","[Enter] "+t("New RTOS Project"))}</div>`:`<p>${tr("No local match.")}</p>`;
      } else if(libSection==="libraries"){
        lib=Math.min(lib,Math.max(0,libs.length-1));
        const l=libs[lib];
        left=head+`<small>${tr("Libraries")} (${libs.length})</small>`+libs.map((v,i)=>action("lib-"+i,v.name+" · "+(libInstalled.has(v.name)?"✓ "+libInstalled.get(v.name):"[ARDUINO INDEX]"),i===lib)).join("");
        right=l?detailsHtml(libMeta(l),libInstalled.get(l.name))+`<div class="lpm-actions">${action("lib-install","[Enter] "+t("Install / Update"))}${action("lib-remove","[D] "+t("Uninstall"))}${action("lib-include","[A] "+t("Insert #include"))}${action("lib-github","[G] "+t("Install From GitHub URL"))}</div>`:`<p>${tr("No local match. Keep typing to search the Arduino Library Registry.")}</p>`;
      } else {
        pkg=Math.min(pkg,Math.max(0,rows.length-1));
        const r=rows[pkg];
        left=head+`<small>${tr("Packages")} (${rows.length})</small>`+rows.map((v,i)=>action("pkg-"+i,v.kind==="pkg"?(marked.has(v.i)?"[x] ":"[ ] ")+model.packages[v.i].label+" · "+(installed.has(v.i)?"✓":"[LOWLVL PKG]"):model.boards[v.i].name+" · [3RD-PARTY]",i===pkg)).join("");
        if(r?.kind==="pkg"){
          const p=model.packages[r.i];
          right=detailsHtml(pkgMeta(p),installed.has(r.i)?p.version:null)+`<div class="lpm-actions">${action("install",installed.has(r.i)&&!marked.size?"[D] "+t("Uninstall"):"[Enter] "+t("Install"))}${action("mark","[Space] "+t("Select"),marked.has(r.i))}${installed.has(r.i)&&r.i<2?action("open",p.label):""}</div>`;
        } else if(r) right=detailsHtml(boardMeta(model.boards[r.i]),cores.has(model.boards[r.i].id)?model.boards[r.i].version:null)+`<div class="lpm-actions">${action("board-install","[Enter] "+t("Install via Boards Manager"))}</div>`;
      }
    } else if(S.win===6){
      left=model.groups.map((name,i)=>action("group-"+i,name,i===category&&!collapsed)).join("");
      const item=(id,label,v)=>action(id,label,v);
      if(!collapsed) switch(category){
        case 0: right=item("tab-size",t("Tab width")+" · "+tabSize)+item("syntax","Syntax highlighting",syntax)+item("split","Split View",split)+item("edit","Code Studio");break;
        case 1: right=item("theme","Live Theme Picker")+`<div class="choices">${THEMES.map((v,i)=>action("theme-"+i,v.name,v.name===S.theme)).join("")}</div><pre class="t-hl">${highlight(textFor("header"))}</pre>`;break;
        case 2: right=`<b>${tr("Braille Plotter")}</b><p>${item("minimal","Minimal",!scope.advanced)}${item("advanced","Advanced",scope.advanced)}</p>`+
            item("baud-match",t("Baud rate match")+" · "+t(plotterBaud.match),plotterBaud.match==="Auto")+
            item("plot-baud",t("Plotter baud rate")+" · "+plotterBaud.rate)+
            item("axes","Axes",scope.axes)+item("grid","Grid",scope.grid)+item("cursors","Cursors A/B",scope.cursors)+item("plot","Braille Plotter");break;
        case 3: right=item("probe",["probe-rs","OpenOCD","J-Link"][probe])+item("baud",S.baud+" baud")+item("serial","Serial Monitor");break;
        case 4: {
          const name=checks[doctor], missing=name==="cppcheck";
          right=item("board-auto","Board update",boardAuto)+
            item("board-interval",t("Board update check every")+" · "+intervals[intervalIndex]+" h")+
            item("board-now","Check for update")+`<p>${tr(boardState())}</p><b>${tr("Environment Doctor")}</b> ${item("packages","Library & Package Manager")}<div class="inspect"><div>${checks.map((v,i)=>action("check-"+i,(i===10?"⚠ ":"✓ ")+v,i===doctor)).join("")}</div><pre>${esc(name)}\n${missing?"⚠ brew install cppcheck\ncppcheck --version":doctor<3?["config/config.toml","9 TOML","TrueColor UTF-8"][doctor]:doctor<12||doctor===14?`✓ /usr/local/bin/${esc(name)}\n${esc(name)} --version`:doctor===12?"arduino:renesas_uno":"COM4 · UNO R4 WiFi"}\n${esc(model.packages.filter(p=>p.dependencies.join(" ").includes(name)).map(p=>p.label).join("\n"))}</pre></div>`;break;
        }
        case 5:right=item("update","Check Update")+item("changelog-pref","Show update changelog on restart",showChangelog)+item("whats-new","What's New")+item("mouse","Mouse clicks",mouseOn)+item("storage","Storage & Cleanup")+item("desktop-icon","Create Desktop Icon")+item("about","About")+item("meter","CPU / RAM")+`<pre>${esc(check)}</pre>`;break;
      }
    } else if(S.win===7){
      left=tasks.map(([name],i)=>action("task-"+i,name,i===task)).join("");
      const [name,status,stack]=tasks[task];
      right=`<b>RTOS/GDB</b><pre>${name} · ${halted?"Halted":status}\nStack high-water · ${stack} words ${stack<=16?"⚠":""}\nQUEUE samples   8\nMUTEX bus       adc</pre>`+action("halt",halted?"Resume":"Pause")+action("step","Step");
    } else {
      left=`<b>Hex/Mem/SVD</b><pre>GPIOA.MODER\n0x${word.toString(16).toUpperCase().padStart(8,"0")}\n${word}</pre>`;
      right=`<div class="bits">${Array.from({length:32},(_,i)=>action("bit-"+(31-i),String(word>>>(31-i)&1),Boolean(word>>>(31-i)&1))).join("")}</div><pre>MODER0 [1:0] = ${word&3}\n${[0,8,16,24].map(i=>(word>>>i&255).toString(16).padStart(2,"0")).join(" ")}</pre>`;
    }
    if(S.win<7){
      left=`<input class="workspace-search" aria-label="${tr("Search")}" placeholder="[/] ${tr("Search")}">`+left;
      if(S.win===5&&libSection==="packages")right=`<div class="presets">${[["S","Student"],["E","Firmware"],["P","ARM/RISC-V Pro"]].map(([k,s],i)=>action("preset-"+i,"["+k+"] "+s)).join("")}</div>`+right;
      else right+=`<pre>config.toml · ${esc(S.theme)} · syntax=${syntax} · ${scope.advanced?"advanced":"minimal"} · Esc ↩</pre>`;
    }
    host.innerHTML=`<aside>${left}</aside><section><small>${tr("Browser simulation")}</small><br>${right}</section>`;
    const field=host.querySelector("input");
    if(field&&S.win===5){
      field.value=libQuery;
      field.oninput=()=>{libQuery=field.value;lib=pkg=0;panels();const f=host.querySelector("input");f.focus();f.setSelectionRange(f.value.length,f.value.length);};
    } else if(field)field.oninput=()=>{for(const b of host.querySelectorAll("aside button"))b.hidden=!b.textContent.toLowerCase().includes(field.value.toLowerCase());};
  }
  function perform(id) {
    if(id==="select-board")return selectBoard();
    const i=Number(id.split("-")[1]);
    if(id.startsWith("close-")&&id!=="close-file")return closeFile(id.slice(6));
    if(id.startsWith("file-"))return openFile(id.slice(5));
    if(id.startsWith("group-")) {if(i!==category)rememberView();collapsed=i===category&&!collapsed;category=i;}
    if(id.startsWith("pkg-")) pkg=i;
    if(id.startsWith("rtos-")&&Number.isInteger(i)) rtos=i;
    if(id==="rtos-new"){const b=rtosRows()[rtos];if(b){modeOverride=b.rtos.some(r=>r.os==="zephyr"&&r.status!=="unsupported")?"zephyr":"freertos";$("console").textContent="✓ "+t("New RTOS Project")+" · "+b.name+" · ["+modeBadge()+"]";}}
    if(id.startsWith("lib-")&&Number.isInteger(i)) lib=i;
    if(id.startsWith("preset-")){marked.clear();presets[i].forEach(j=>marked.add(j));pkg=presets[i][0];}
    if(id.startsWith("check-")) {doctor=i;window.lowlvlLab.event({type:"doctor"});}
    if(id.startsWith("task-")) task=i;
    if(id.startsWith("bit-")) word=(word^(1<<i))>>>0;
    if(id.startsWith("theme-")) { $("st-theme").value=String(i); applyTheme(THEMES[i]); }
    switch(id){
      case "board-auto":
        boardAuto=!boardAuto;
        if(boardAuto) return checkBoard();
        if(boardState()!=="up to date") boardStates.delete(S.ex.fqbn);
        break;
      case "board-interval": intervalIndex=(intervalIndex+1)%intervals.length;break;
      case "board-now": return checkBoard();
      case "theme":return openPicker();
      case "install": {
        const r=pkgRows()[pkg];
        if(r?.kind==="board"){askBoard(model.boards[r.i]);return;}
        const index=r?.i??0, remove=installed.has(index)&&!marked.size;
        if(remove){installed.delete(index);historyStack.splice(0,historyStack.length,...historyStack.filter(n=>n.win!==7+index));renderMeter();break;}
        const list=[...(marked.size?marked:[index])].filter(i=>!installed.has(i));
        if(list.length)askPackages(list);
        return;
      }
      case "mark": {const r=pkgRows()[pkg];if(r?.kind==="pkg"){if(marked.has(r.i))marked.delete(r.i);else marked.add(r.i);}break;}
      case "section-libraries":case "section-packages":libSection=id.slice(8);break;
      case "lib-install":{const l=libRows()[lib];if(l)askLibrary(l.name);return;}
      case "lib-remove":{const l=libRows()[lib];if(l&&libInstalled.delete(l.name))$("console").textContent="✓ "+t("Uninstall")+" · "+l.name;break;}
      case "lib-include":{const l=libRows()[lib];if(!l)break;const include="#include <"+l.header+">\n";setWin(2);if(!code.value.includes(include)){code.value=include+code.value;code.dispatchEvent(new Event("input"));}return;}
      case "lib-github":{
        const form=localDialog("Install From GitHub URL",`<input id="gh-url" placeholder="https://github.com/owner/repo"><button type="button" id="gh-go">[Enter] ${tr("Review install")}</button>`);
        const go=()=>{const v=$("gh-url").value.trim();if(!/^https:\/\/github\.com\/[\w-]+\/[\w.-]+$/.test(v)){$("gh-url").setAttribute("aria-invalid","true");return;}
          $("local-close").click();confirmInstall(`Install ${v.split("/").pop()} (default branch · GitHub)?`,[["Download from",v],["Runs","git clone --depth 1 into $LOWLVL_HOME/libraries"]],()=>libInstalled.set(v.split("/").pop(),"local"));};
        $("gh-go").onclick=go;form.addEventListener("keydown",e=>{if(e.key==="Enter"){e.preventDefault();go();}});$("gh-url").focus();return;
      }
      case "board-install":{const r=pkgRows()[pkg];if(r?.kind==="board")askBoard(model.boards[r.i]);return;}
      case "changelog-pref":showChangelog=!showChangelog;try{localStorage.setItem("lowlvl:show-changelog",showChangelog?"1":"0");}catch{}break;
      case "whats-new":return whatsNew();
      case "mouse":mouseOn=!mouseOn;check=t(mouseOn?"Clicks reach lowlvl-cli.":"Clicks select terminal text; turn this back on with the keyboard.");break;
      case "storage":return storageDialog();
      case "desktop-icon":check=t("Run lowlvl-cli --install-desktop-icon, or use this button in the app, to add a launcher.");break;
      case "tab-size": tabSize=tabSize===2?4:2;code.style.tabSize=hl.style.tabSize=String(tabSize);break;
      case "mode": return choose(t("Project Mode"),MODES.map(m=>tr(m[1])),Math.max(0,MODES.findIndex(m=>m[0]===modeOverride)),i=>{modeOverride=MODES[i][0];fileTabs();renderStatus();$("console").textContent="["+modeBadge()+"] · lowlvl.toml";});
      case "section-rtos":libSection="rtos";break;
      case "rtos-filter":rtosFilter=(rtosFilter+1)%5;rtos=0;break;
      case "opt": optimization=({"-O0":"-O2","-O2":"-Os","-Os":"-Oz","-Oz":"-O0"})[optimization];fileTabs();break;
      case "verify":return target(false);
      case "run":return runReady()?target(true):noBoard(()=>target(true));
      case "problems":if(S.diags[0])jumpTo(S.diags[0]);else verify(false);return;
      case "open-file": $("st-example").focus();return;
      case "new-file":return draft();
      case "examples":return examplesDialog();
      case "close-file":return closeFile(S.ex.id);
      case "plot-choice":return plotReady()||inlinePlot?plotChoice():noBoard(plotChoice);
      case "open":{const r=pkgRows()[pkg];if(r?.kind==="pkg"&&r.i<2)setWin(7+r.i);$("st-term").focus({preventScroll:true});return;}
      case "save":return saveBuffer();
      case "link":linked=!linked;fileTabs();return;
      case "send-a":case "send-b":case "sync-proto":{
        const message=id==="sync-proto"?"shared_proto.h ✓":id==="send-a"?"A → B · PING A":"B → A · PING B";
        packets=[...packets.slice(-4),new Date().toLocaleTimeString()+" "+message];fileTabs();return;
      }
      case "sim":return simDialog();
      case "split":if(inlinePlot){inlinePlot=false;fileTabs();return;}split=!split;if(S.ex.id==="header")secondary="sensor";if(S.ex.id==="sensor")secondary="header";fileTabs();break;
      case "syntax":syntax=!syntax;renderEditor();fileTabs();break;
      case "edit":return setWin(2);
      case "minimal":case "advanced":scope.advanced=id==="advanced";break;
      case "baud-match":plotterBaud.match=plotterBaud.match==="Auto"?"Manual":"Auto";break;
      case "plot-baud":cyclePlotBaud();break;
      case "grid":case "axes":case "cursors":scope[id]=!scope[id];break;
      case "plot":setWin(4);$("st-term").focus({preventScroll:true});return;
      case "serial":setWin(3);$("st-term").focus({preventScroll:true});return;
      case "packages":libSection="packages";setWin(5);$("st-term").focus({preventScroll:true});return;
      case "probe":probe=(probe+1)%3;break;
      case "baud":S.baud=S.baud===115200?9600:115200;$("st-port").textContent=S.ex.port+" · "+S.baud+" baud";break;
      case "update":check=`v${model.version} → ${$("version-text").textContent}`;break;
      case "about":check=`lowlvl-cli v${model.version}\nApache-2.0 · $LOWLVL_HOME\n${t("Browser simulation")}`;break;
      case "meter":cycleMeter();break;
      case "halt":halted=!halted;break;
      case "step":halted=true;task=(task+1)%tasks.length;break;
    }
    panels();
    root.querySelector(`.t-win:not([hidden]) [data-do="${id}"]`)?.focus({preventScroll:true});
  }
  $("st-term").addEventListener("click",e=>{
    const b=e.target.closest("[data-do]");
    if(b)perform(b.dataset.do);
  });
  $("other-file").onclick=e=>{if(!e.target.closest("button"))openFile(secondary);};
  $("st-usb").onclick=()=>{
    queueMicrotask(()=>renderHome());
    plugged=!plugged;
    $("st-usb").setAttribute("aria-pressed",String(plugged));
    $("st-usb").textContent=t(plugged?"USB cable connected":"USB cable unplugged");
    if(!plugged&&[3,4].includes(S.win)&&!(S.win===4&&plotReady()))setWin(2);
    fileTabs();renderStatus();
  };
  $("hexlify").onclick=()=>{hex=!hex;$("hexlify").setAttribute("aria-pressed",String(hex));renderSerial(true);};
  const serialText = s=>hex?Array.from(new TextEncoder().encode(s),b=>b.toString(16).padStart(2,"0")).join(" "):esc(s);

  const labels = groups.flat();
  const logo = String.raw` _     _____        ___     __ _        ____ _     ___
| |   / _ \ \      / / |   / /| |      / ___| |   |_ _|
| |  | | | \ \ /\ / /| |  / / | |  ___| |   | |    | |
| |__| |_| |\ V  V / | |_/ /  | |_|___| |___| |___ | |
|_____\___/  \_/\_/  |____/   |____|   \____|_____|___|`;
  function renderMeter() {
    const el = $("st-meter");
    const cpu = (S.running ? 1.2 + Math.sin(Date.now()/1300)*0.3 : 0.1).toFixed(1);
    const mb = 9.4 + installed.size * .2;
    const cells = Math.ceil(mb / 64 * 5); // the terminal edition's scale: 64 MB is full
    el.title = t("Simulated CPU and RAM");
    el.setAttribute("aria-label", el.title);
    el.dataset.mode = ["bar","numbers","off"][meter];
    el.textContent = meter === 2 ? "·" : `CPU ${meter ? "" : "[█░░░░] "}${cpu}%  RAM ${meter ? "" : `[${"█".repeat(cells)}${"░".repeat(5 - cells)}] `}${mb.toFixed(1)} MB`;
  }
  function cycleMeter() { meter = (meter + 1) % 3; renderMeter(); }
  $("st-meter").onclick = cycleMeter;
  setInterval(() => { if (!document.hidden && meter !== 2) renderMeter(); }, 1000);

  const brandArt = {
    "seeed": "  ╭──╮  ╭──╮\n  │▐█╰──╯█▌│\n  ╰──╮██╭──╯\n     ╰──╯\n  SEEED XIAO",
    "arduino": " ╭────╮ ╭────╮\n │    ╰─╯    │\n │ ─  ╭─╮ +  │\n ╰────╯ ╰────╯\n    ARDUINO",
    "pjrc": "  ▐ ▐ ▐ ▐ ▐\n ╭─────────╮\n │ ▐█████▌ │\n ╰─────────╯\n  TEENSY 4.x",
    "stmicroelectronics": " █▀▀▀ █████\n ▀▀▀█   █\n ▄▄▄█   █\n\n   STM32",
    "raspberry-pi": "  ▄▄▄▄▄▄▄▄▄\n  ▀█▀▀▀▀█▀▀\n   █    █\n  ▄█    █▄\n  PICO RP2040",
    "espressif": " ╭──────────╮\n   ╭──────╮\n     ╭──╮\n      ██\n  ESPRESSIF",
    "other": "  ▐ ▐ ▐ ▐ ▐\n ╭─────────╮\n─│   MCU   │─\n ╰─────────╯\n  ▐ ▐ ▐ ▐ ▐"
  };
  function boardIcon(board) {
    if (board===HOST.board) return "";
    const brand = /seeed|xiao/i.test(board) ? "seeed" : /arduino|uno |nano|mega 2560|mkr/i.test(board) ? "arduino"
      : /teensy|pjrc/i.test(board) ? "pjrc" : /stm32|nucleo|blue pill|st-link/i.test(board) ? "stmicroelectronics"
      : /pico|rp2040|rp2350|raspberry/i.test(board) ? "raspberry-pi" : /esp32|esp8266|espressif/i.test(board) ? "espressif" : "other";
    return `<pre class="board-brand" aria-hidden="true" translate="no">${esc(brandArt[brand])}</pre>`;
  }
  function renderHome() {
    panels();
    if (S.win !== 1) return;
    const host = $("st-home");
    const focus = host.contains(document.activeElement);
    const headings = ["Quick Actions","Recent Projects","Embedded & PlatformIO Tools"];
    host.innerHTML = `<div class="dash-top"><div><pre>${esc(logo)}</pre>Arduino · C/C++ · ${tr("Terminal IDE")} · v${model.version}</div>
      <div>${boardIcon(S.ex.board)}<b>${tr("Environment Status")}</b><br>${esc(S.ex.board)}<br>${esc(S.ex.port)} · 115200<br>✓ ${esc(S.ex.file)}<br><span class="board-state" data-current="${boardState()==="up to date"}">${tr("Update")}: ${tr(boardState())}</span></div></div>
      <div class="dash-grid">${groups.map((g,i) => `<section><b>${tr(headings[i])}</b><div>${homeOrder(g.map(k => labels.indexOf(k))).map(tile).join("")}</div></section>`).join("")}</div>`;
    if (focus) focusTile();
  }
  // Tile ids stay stable (15 is RTOS Manager, 16 the Circuit Simulator); on
  // screen they sit beside the Firmware Memory Inspector (11), above the three
  // small tools, as in the TUI.
  function homeOrder(ids) {
    if (!ids.includes(11)) return ids;
    const out = ids.filter(i => i !== 15 && i !== 16);
    out.splice(out.indexOf(11) + 1, 0, ...[15, 16].filter(i => ids.includes(i)));
    return out;
  }
  function tile(i) {
    const off=(i===9&&!plugged)||(i===10&&!plotReady());
    return `<button data-tile="${i}"${off?' class="unavailable"':""} tabindex="${i===selected || S.win===5 ? 0 : -1}">${tr(labels[i])}</button>`;
  }
  function focusTile() {
    for (const b of $("st-home").querySelectorAll("button")) {
      b.tabIndex = +b.dataset.tile === selected ? 0 : -1;
      if (!b.tabIndex) b.focus({preventScroll:true});
    }
  }
  $("st-home").addEventListener("focusin", event => {
    if (!event.target.matches("[data-tile]")) return;
    selected = Number(event.target.dataset.tile);
    const row = rows.find(r => r.includes(selected));
    if (row?.length > 1) preferred = row.indexOf(selected) / (row.length-1);
  });
  function move(key) {
    const dx = Number(key==="ArrowRight") - Number(key==="ArrowLeft");
    const dy = Number(key==="ArrowDown") - Number(key==="ArrowUp");
    const clamp = (x,n) => Math.min(n, Math.max(0,x));
    if (selected < 3) selected=dx>0?3+selected:clamp(selected+dy,2);
    else if(selected<7){
      if(dx>0){selected=rows[selected-3][0];preferred=0;}
      else selected=dx<0?Math.min(2,selected-3):3+clamp(selected-3+dy,3);
    }else{
      const row=rows.findIndex(r=>r.includes(selected)),col=rows[row].indexOf(selected);
      if(dx<0&&!col) selected=3+row;
      else if (dx) {
        const next = rows[row][clamp(col+dx,rows[row].length-1)];
        if (next !== selected) preferred = rows[row].indexOf(next) / (rows[row].length-1);
        selected = next;
      } else {
        const next = rows[clamp(row+dy,3)];
        selected = next[Math.round(preferred*(next.length-1))];
      }
    }
    focusTile();
  }
  function activate(i) {
    if (S.win===1) {
      selected = i;
      const row = rows.find(r=>r.includes(i));
      if (row?.length > 1) preferred = row.indexOf(i)/(row.length-1);
    }
    if(i===0)return draft();
    // New Project: Arduino sketch, C/C++ (CMake) or RTOS (from the catalog).
    if(i===1)return choose(t("New Project"),[t("Arduino Sketch (.ino)"),t("C / C++ Project (Native · CMake)"),t("RTOS Project (FreeRTOS · Zephyr · QNX · VxWorks)")],0,k=>{if(k===0)draft();else if(k===1){modeOverride="auto";openFile("sensor");}else{libSection="rtos";setWin(5);}});
    if(i===15){libSection="rtos";setWin(5);return;}
    if(i===16)return simDialog();
    if(i===2){category=0;collapsed=false;setWin(6);}
    else if(i<7)return openFile(["blink","sensor",null,"blink","rgb","header","sensor"][i]);
    else if([9,10].includes(i))setWin(i===9?3:4);
    else if(i===8){libSection="libraries";setWin(5);}
    else if(i===14){category=4;collapsed=false;setWin(6);}
    else {
      const details={7:"UNO R4 WiFi · ESP32 · XIAO · RP2040",8:"Arduino.h · Wire · SPI",11:"Flash "+$("st-flash-v").textContent+" · RAM "+$("st-ram-v").textContent,12:"[env:uno_r4_wifi]\nplatform = renesas-ra\nboard = uno_r4_wifi",13:`Ctrl+1…8    ${shortcut(",")} ${t("Preferences")}\n${altLabel()}+1…9    ${altLabel()}+W ${t("Close")}    ${altLabel()}+N [+]    ${altLabel()}+O ${t("Open")}\nCtrl+S ${t("Save")}    Ctrl+R ${t("Verify")}    Ctrl+U ${t("Upload / Run")}\n${altLabel()}+E ${t("Examples")}    ${altLabel()}+S ${t("Split View")}    ${altLabel()}+P ${t("Plotter")}    ${altLabel()}+F8 ${t("Problems")}    Esc`};
      $("st-modal").hidden=false;
      $("st-modal").innerHTML=`<div class="theme-card" translate="no"><b>${tr(labels[i])}</b><pre>${esc(details[i])}</pre><button id="back-home">Esc ↩</button></div>`;
      $("back-home").onclick=()=>{$("st-modal").hidden=true;$("st-modal").replaceChildren();focusTile();};
      if(i===7){
        const boards=true;
        const list=["Arduino UNO R4 WiFi","Arduino UNO R4 Minima","ESP32","XIAO-ESP32-S3","XIAO-ESP32-C6","XIAO-ESP32-C3","XIAO-RP2040","XIAO-SAMD21","XIAO-nRF52840","XIAO-nRF52840-Sense","STM32","Teensy"];
        const panel=$("back-home").parentElement;
        let browseAll=false;
        panel.querySelector("pre").outerHTML=`<div class="manager-demo"><b class="mb-title">${tr("My Boards")}</b><button type="button" id="mb-all">[A] ${tr("Browse All Platform Boards")}</button><input placeholder="[/] ${tr("Search Any Board")}"><button class="add">+ ${tr("Import Custom Board")}</button><button type="button" id="mb-clean">[C] ${tr("Clean Storage")}</button><div class="workspace"><aside class="catalog"></aside><section></section></div></div>`;
        panel.querySelector("#mb-clean").onclick=()=>storageDialog(()=>activate(7));
        panel.querySelector("#mb-all").onclick=()=>{browseAll=!browseAll;field.value="";refresh();};
        const field=panel.querySelector("input"),catalog=panel.querySelector(".catalog"),detail=panel.querySelector("section");
        const add=()=>{
          detail.innerHTML=`<p>${tr("Browser simulation")}</p><input placeholder="${boards?"FQBN":"https://github.com/owner/repo"}"><button>${tr("Save")}</button>`;
          const input=detail.querySelector("input");
          detail.querySelector("button").onclick=()=>{
            const value=input.value.trim();
            if(!(boards?/^[\w.-]+:[\w.-]+:[\w.-]+$/:/^https:\/\/github\.com\/[\w-]+\/[\w.-]+$/).test(value)){input.setAttribute("aria-invalid","true");return;}
            list.push(value);field.value="";refresh();show(value);
          };
        };
        panel.querySelector(".add").onclick=()=>{add();detail.querySelector("input").focus();};
        function show(name){
          const mine=myBoards.find(b=>b[0]===name);
          if(mine&&!browseAll&&!field.value){
            const core=mine[1].split(":").slice(0,2).join(":");
            detail.innerHTML=`<div class="details"><b>${esc(name)}</b><dl><dt>FQBN</dt><dd>${esc(mine[1])}</dd><dt>${tr("Connection")}</dt><dd>${mine[2]?"● "+t("Connected"):"○ "+t("Not connected")}</dd><dt>${tr("Core")}</dt><dd>${esc(core)} ${t("installed")}</dd></dl></div><button type="button" id="mb-select">[S] ${tr("Select Board & Port")}</button> <button type="button" id="mb-remove">[D] ${tr("Remove")}</button>`;
            detail.querySelector("#mb-remove").onclick=()=>{myBoards=myBoards.filter(b=>b[0]!==name);saveMine();refresh();};
            detail.querySelector("#mb-select").onclick=()=>{$("back-home").click();S.ex.board=name;S.ex.fqbn=mine[1];$("st-board-name").textContent=name+" · "+t("Browser simulation");renderStatus();};
            return;
          }
          const third=model.boards.find(b=>b.name===name);
          if(third){detail.innerHTML=detailsHtml(boardMeta(third),cores.has(third.id)?third.version:null)+`<button>[Enter] ${tr("Install")}</button>`;detail.querySelector("button:last-child").onclick=()=>{$("back-home").click();askBoard(third);};return;}
          detail.innerHTML=`<b>${esc(name)}</b><p>${boards?"Arduino · "+esc(S.ex.port):"GitHub · #include &lt;"+esc(name.split("/").pop())+".h&gt;"}</p><button>${tr(cores.has(name)?"Select":"Install")}</button> <button>${tr(boards?"Select":"Include in Sketch")}</button> <button type="button" id="mb-add">[M] ${tr("Add to My Boards")}</button>`;
          const [install,use]=detail.querySelectorAll("button");
          detail.querySelector("#mb-add").onclick=()=>{if(!myBoards.some(b=>b[0]===name)){myBoards.push([name,name.includes(":")?name:"lowlvl:board:"+name.replace(/\W+/g,"_"),false]);saveMine();}detail.querySelector("#mb-add").textContent="✓ "+t("Added to My Boards");};
          install.onclick=()=>{cores.add(name);show(name);};
          use.onclick=()=>{$("back-home").click();openFile("blink");
            if(boards){const chosen={"Arduino UNO R4 WiFi":R4.fqbn,"Arduino UNO R4 Minima":"arduino:renesas_uno:minima","XIAO-ESP32-S3":XIAO_B.fqbn,"XIAO-ESP32-C6":"esp32:esp32:XIAO_ESP32C6","XIAO-ESP32-C3":"esp32:esp32:XIAO_ESP32C3","XIAO-RP2040":"rp2040:rp2040:seeed_xiao_rp2040","XIAO-SAMD21":"Seeeduino:samd:seeed_XIAO_m0","XIAO-nRF52840":"Seeeduino:nrf52:xiaonRF52840","XIAO-nRF52840-Sense":"Seeeduino:nrf52:xiaonRF52840Sense","ESP32":"esp32:esp32:esp32"}[name];S.ex.board=name;S.ex.fqbn=chosen||name;$("st-board-name").textContent=name+" · "+t("Browser simulation");renderStatus();}
            else{const include="#include <"+name.split("/").pop()+".h>\n";if(!code.value.includes(include)){code.value=include+code.value;code.dispatchEvent(new Event("input"));}}
          };
        }
        function refresh(){
          const normalize=s=>s.toLowerCase().replace(/[^a-z0-9]/g,"");
          const mine=!browseAll&&!field.value;
          panel.querySelector(".mb-title").textContent=mine?t("My Boards")+" ("+myBoards.length+")":field.value?t("Search"):t("All Platforms");
          panel.querySelector("#mb-all").textContent=mine?"[A] "+t("Browse All Platform Boards"):"[A] "+t("My Boards");
          const rows=mine?myBoards.map(b=>b[0]):list.filter(v=>!field.value?cores.has(v)||browseAll:normalize(v).includes(normalize(field.value)));
          // 3rd-party board support (lookup only): matched by id, vendor and board names.
          if(field.value)rows.push(...model.boards.filter(b=>matches([b.id,b.name,b.maintainer,...b.boards].join(" "),field.value)).map(b=>b.name));
          catalog.replaceChildren();
          for(const name of rows){const b=document.createElement("button");b.dataset.choice=name;b.textContent=name;b.onfocus=b.onclick=()=>show(name);catalog.append(b);}
          if(rows.length)show(rows[0]);else add();
        }
        field.oninput=refresh;refresh();
        panel.addEventListener("keydown",e=>{if(e.target===field||e.ctrlKey||e.metaKey||e.altKey)return;const k=e.key.toLowerCase();if(k==="a"){e.preventDefault();panel.querySelector("#mb-all").click();}else if(k==="c"){e.preventDefault();storageDialog(()=>activate(7));}else if(k==="/"){e.preventDefault();field.focus();}});
        field.focus();return;
      }
      $("back-home").focus();return;
    }
    $("st-term").focus({preventScroll:true});
  }
  $("st-home").onclick=e=>{const b=e.target.closest("[data-tile]");if(b)activate(+b.dataset.tile);};

  const picker = $("picker");
  const descriptions = ["Terminal colors","Midnight blue","Arduino teal","Warm charcoal","Soft pastels","Purple and pink","Arctic blue","Warm paper","Black and white"];
  function openPicker(palette = false) {
    if (!THEMES.length) return;
    S.modal = {picker:true, old:+$("st-theme").value, index:Math.min(THEMES.length-1,+$("st-theme").value), palette};
    picker.hidden = false;
    picker.tabIndex = -1;
    if (palette) {
      picker.innerHTML = `<div class="theme-card" role="dialog"><button id="pick-theme">${tr("Live Theme Picker")}</button></div>`;
      $("pick-theme").onclick = () => openPicker();
      $("pick-theme").focus();
    } else preview(S.modal.index);
  }
  function preview(index) {
    S.modal.index = Math.max(0, Math.min(THEMES.length-1,index));
    applyTheme(THEMES[S.modal.index]);
    const sample = "#include <Arduino.h>\n// XIAO_SENSOR.INO\nvoid loop() {\n  float temp = readSensor(42);\n  Serial.println(temp);\n}";
    picker.innerHTML = `<div class="theme-card" role="dialog" aria-modal="true"><b>${tr("Choose Your Theme")}</b>
      <div class="theme-columns"><div>${THEMES.map((theme,i) =>
        `<button data-theme-index="${i}" aria-pressed="${i===S.modal.index}">${esc(theme.name)}<span></span><small>${tr(descriptions[i])}</small></button>`).join("")}</div>
      <div class="sample"><b>${tr("Live Preview")}</b><pre class="t-hl">${highlight(sample)}</pre>
        <div class="c-err">✖ ERROR · xiao_sensor.ino:18:5<br>expected ';' before 'digitalWrite'</div>
        <pre class="wave">⣀⠴⠒⠒⠢⣄⣀⡠⠔⠒⠢⣄⣀⡠⠔⠒⠢⣄⣀⡠⠔⠒⠢⣄⣀⡠⠔⠒⠢⣄⣀</pre></div></div>
      <button id="discard">Esc · ${tr("Cancel")}</button> <button id="keep">Enter · ${tr("Save")}</button></div>`;
    picker.querySelectorAll("[data-theme-index]").forEach((b,i) => {
      b.onclick = () => preview(i);
      for (const k of ["bg","accent","accent2"]) {
        const chip = document.createElement("i");
        chip.style.background = col(THEMES[i].slots["ui."+k]?.c, k==="bg" ? DEF.bg : DEF.fg);
        b.querySelector("span").append(chip);
      }
    });
    $("discard").onclick = () => closePicker(false);
    $("keep").onclick = () => closePicker(true);
    picker.focus({preventScroll:true});
    const active = picker.querySelector('[aria-pressed="true"]');
    active.parentNode.scrollTop = active.offsetTop - active.parentNode.clientHeight / 2;
  }
  function closePicker(save) {
    const i = save ? S.modal.index : S.modal.old;
    S.modal = null;
    picker.hidden = true;
    picker.replaceChildren();
    $("st-theme").value = String(i);
    if (save) { try { localStorage.setItem("lowlvl_theme",THEMES[i].name); } catch {} }
    applyTheme(THEMES[i]);
    if (S.win===1) focusTile(); else $("st-term").focus({preventScroll:true});
  }

  /* ======================= serial monitor ======================= */
  const MAXLINES = 400;
  function serialPush(text, cls) {
    S.serial.push({ stamp:new Date().toLocaleTimeString(), t: text, cls: cls || "" });
    if (S.serial.length > MAXLINES) S.serial.splice(0, S.serial.length - MAXLINES);
    serialDirty = true;
  }
  let serialDirty = false;
  function serialWrite(s) {
    S.partial += s;
    let nl;
    while ((nl = S.partial.indexOf("\n")) >= 0) {
      const line = S.partial.slice(0, nl).replace(/\r$/, "");
      S.partial = S.partial.slice(nl + 1);
      serialPush(line);
      window.lowlvlLab.event({ type: "serial", line });
      plotLine(line);
    }
    if (S.partial.length > 2000) { serialPush(S.partial); S.partial = ""; }
  }
  function renderSerial(force) {
    const el = $("st-serial");
    if (serialPaused || !el || S.win !== 3 || (!serialDirty && !force)) return;
    serialDirty = false;
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 30;
    el.innerHTML = S.serial.map((l) => (timestamps?esc(l.stamp||"")+" ":"")+(decode&&/HardFault|Guru Meditation/.test(l.t)?"⚠ ":"")+(l.cls ? `<span class="${l.cls}">${serialText(l.t)}</span>` : serialText(l.t))).join("\n") + (S.partial ? "\n" + esc(S.partial) : "");
    if (atBottom || force) el.scrollTop = el.scrollHeight;
  }
  $("st-clear").addEventListener("click", () => { S.serial = []; S.partial = ""; renderSerial(true); });
  $("st-panic").addEventListener("click", () => {
    serialPush("── demo: a crash on a XIAO ESP32S3, as the Serial Monitor shows it ──", "note");
    for (const l of ["Guru Meditation Error: Core  1 panic'ed (LoadProhibited). Exception was unhandled.", "", "Core  1 register dump:",
      "PC      : 0x400d1a2c  PS      : 0x00060a30  A0      : 0x800d1b08  A1      : 0x3ffb1f70",
      "EXCVADDR: 0x00000000  LBEG    : 0x4000c2e0  LEND    : 0x4000c2f6  LCOUNT  : 0xffffffff", "",
      "Backtrace: 0x400d1a2c:0x3ffb1f70 0x400d1b05:0x3ffb1f90 0x400e3a1d:0x3ffb1fb0", "", "ELF file SHA256: 6f1c2a9e0b4d7e52", "Rebooting..."]) serialPush(l, "err");
    serialPush("decoding crash backtrace…", "note");
    renderSerial(true);
    clearTimeout(S.panicT);
    S.panicT = setTimeout(() => {
      window.lowlvlLab.event({ type: "panic" });
      serialPush("decoded backtrace:", "note");
      for (const l of ["  0x400d1a2c: readSensor() at xiao_esp32s3_temp.ino:18", "  0x400d1b05: loop() at xiao_esp32s3_temp.ino:27", "  0x400e3a1d: loopTask(void*) at cores/esp32/main.cpp:74"]) serialPush(l, "dec");
      serialPush("(the IDE does this with the board's addr2line and the .elf from your last build)", "note");
      renderSerial(true);
    }, 650);
  });

  /* ======================= board update prompt (demo) ======================= */
  function upd() {
    return S.ex.fqbn.startsWith("esp32:")
      ? { board: S.ex.board, port: S.ex.port, what: "Board core (esp32:esp32)", from: "3.0.7", to: "3.1.1", core: true }
      : { board: R4.board, port: R4.port, what: "Wi-Fi module firmware (ESP32-S3)", from: "0.4.1", to: "0.5.2", core: false };
  }
  function checkBoard(){
    if(S.modal) return;
    const id=S.ex.fqbn;
    if(S.ex.kind==="cpp"){setStep(t("No board connected"));return;}
    if(boardStates.get(id)==="up to date"){
      renderHome();setStep(t("up to date"));return;
    }
    boardStates.set(id,"checking...");
    renderHome();
    setTimeout(()=>{
      if(boardStates.get(id)!=="checking...")return;
      boardStates.set(id,"update available");
      renderHome();
      if(S.ex.fqbn===id && !S.modal && $("st-modal").hidden)fwPrompt();
    },300);
  }
  function fwPrompt() {
    if(S.modal)return;
    const U=upd(), m=$("st-modal"), id=S.ex.fqbn;
    const state=S.modal={sel:0,busy:false};
    boardStates.set(id,"update available");
    m.hidden=false;
    m.innerHTML=`<div class="t-dialog" role="dialog" aria-modal="true" aria-labelledby="fw-h" translate="no">
      <h4 id="fw-h">${tr("Board Update Available")}</h4>
      <p>${esc(U.board)} · ${esc(U.port)}</p>
      <p>${U.core?"esp32:esp32":"ESP32-S3"} · ${esc(U.from)} → ${esc(U.to)}</p>
      <p class="demo">${tr("Browser simulation")}</p>
      <div class="choices"><button type="button" data-c="0">[Y] ${tr("Yes")}</button><button type="button" data-c="1">[N] ${tr("No")}</button></div>
      <pre aria-live="polite"></pre></div>`;
    const buttons=[...m.querySelectorAll("[data-c]")];
    function close(){
      m.onclick=m.onkeydown=null;
      m.hidden=true;m.replaceChildren();S.modal=null;
      renderHome();$("st-term").focus({preventScroll:true});
    }
    function choose(yes){
      if(state.busy)return;
      if(!yes){close();return;}
      state.busy=true;
      stop(true);
      m.querySelector(".choices").remove();
      const output=m.querySelector("pre");
      output.tabIndex=-1;output.focus();
      let progress=0;
      const timer=setInterval(()=>{
        progress+=20;
        output.textContent=(U.core?"arduino-cli":"arduino-fwuploader")+"\n["+"█".repeat(progress/5)+"░".repeat(20-progress/5)+"] "+progress+"%\n";
        if(progress<100)return;
        clearInterval(timer);
        boardStates.set(id,"up to date");
        output.textContent+=t("Board update complete. The IDE stays open.");
        setTimeout(()=>{close();setWin(1,false);},1000);
      },300);
    }
    m.onclick=e=>{const b=e.target.closest("[data-c]");if(b)choose(b.dataset.c==="0");};
    m.onkeydown=e=>{
      e.stopPropagation();e.preventDefault();
      if(state.busy)return;
      const key=e.key.toLowerCase();
      if(key==="y"||key==="enter"&&e.target===buttons[0])choose(true);
      else if(["n","escape","enter"].includes(key))choose(false);
      else if(["arrowleft","arrowright","tab"].includes(key))buttons[e.target===buttons[0]?1:0].focus();
    };
    buttons[0].focus();
  }
  $("st-fw").addEventListener("click",fwPrompt);

  /* ======================= plotter ======================= */
  const hiddenSeries = new Set();
  let paused = false;
  function toggleTrace(key) {
    const i = Number(key)-1;
    if (key === " ") paused = !paused;
    else if (hiddenSeries.has(i)) hiddenSeries.delete(i);
    else hiddenSeries.add(i);
    renderPlot();
  }
  $("st-plot").onclick = e => {
    const b = e.target.closest("[data-trace]");
    if (b) toggleTrace(b.dataset.trace);
    if (e.target.dataset.scope) scopeAction(e.target.dataset.scope);
    $("st-term").focus({preventScroll:true});
  };
  const sampleTimes = new Map();
  // Mirrors parse_line in crates/lowlvl-core/src/serial/plot.rs: "sin:0.48 cos:0.87",
  // "temp:21.5,hum:40.2", "V_bus=3.28 I_load=142", "0.48, 0.87", "1 2 3", "3.28".
  const NUMBER = /^[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?$/;
  function parsePlotLine(line) {
    const fields = line.split(/[,\t ;\r\n]+/).map(f => f.trim()).filter(Boolean), out = [];
    for (let i = 0; i < fields.length && out.length < 16; i++) {
      const f = fields[i], cut = Math.max(f.lastIndexOf(":"), f.lastIndexOf("="));
      let label = null, value = f;
      if (cut >= 0) {
        label = f.slice(0, cut).trim() || null; value = f.slice(cut + 1).trim();
        if (!value) { if (NUMBER.test(fields[i + 1] || "")) value = fields[++i]; else continue; }
      }
      if (NUMBER.test(value) && Number.isFinite(Number(value))) out.push([label, Number(value)]);
    }
    return out;
  }
  function plotLine(line) {
    if (paused) return;
    const fields = parsePlotLine(line);
    if (!fields.length) return;
    fields.forEach(([label, value], i) => {
      const name = label || S.plotOrder[i] || `value ${i + 1}`;
      if (!S.plot.has(name)) { if (S.plotOrder.length >= 4) return; S.plot.set(name, []); sampleTimes.set(name, []); S.plotOrder.push(name); }
      const arr = S.plot.get(name);
      arr.push(value);
      const times = sampleTimes.get(name);
      times.push(S.vt);
      if (arr.length > 400) { arr.shift(); times.shift(); }
    });
    plotDirty = true;
  }
  let plotDirty = false;
  const DOTS = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
  const plotEl=$("st-plot");$("studio-plot").onclick=plotEl.onclick;
  const triggers=["Rising","Falling","Single","Free-Run"];
  function scopeAction(key, at=.5, step=1.35) {
    if(key==="detach"){detach();return;}
    if(key==="t"){scope.trigger=(scope.trigger+1)%4;paused=false;}
    if(key==="g")scope.grid=!scope.grid;
    const old=scope.zoom;
    if(key==="p"){category=2;collapsed=false;setWin(6);return;}
    if(key==="baud"){cyclePlotBaud();renderPlot();return;}
    if(key==="mode"){scope.advanced=!scope.advanced;renderPlot();return;}
    if(key==="+"||key==="-") {
      // Multiplicative and clamped, anchored at the pointer (same as the app).
      if(!Number.isFinite(at))at=.5;
      scope.zoom=Math.max(1,Math.min(40,old*(key==="+"?step:1/step)));
      scope.offset+=at*(1/old-1/scope.zoom);
    }
    if(key==="r")Object.assign(scope,{zoom:1,offset:0,a:.25,b:.75,active:null});
    if(["a","b","x"].includes(key))scope.active=key==="x"?null:key;
    if(key==="ArrowLeft"||key==="ArrowRight"){
      const dx=key==="ArrowRight"?.02:-.02;
      if(scope.active)scope[scope.active]=Math.min(1,Math.max(0,scope[scope.active]+dx));
      else scope.offset+=dx/scope.zoom;
    }
    // Self-heal: zoom, pan and cursors are always finite and in range.
    if(!Number.isFinite(scope.zoom))scope.zoom=1;
    if(!Number.isFinite(scope.offset))scope.offset=0;
    for(const k of ["a","b"])if(!Number.isFinite(scope[k]))scope[k]=.5;
    scope.offset=Math.max(0,Math.min(1-1/scope.zoom,scope.offset));
    renderPlot();
  }
  function bindScope(plotEl){
    function position(e){
      const r=plotEl.querySelector(".trace-area")?.getBoundingClientRect();
      const span=r?r.width*(Number(plotEl.dataset.cols)-1):0;
      if(!r||!(span>0))return .5;
      const at=(e.clientX-r.left-r.width/2)/span;
      return Number.isFinite(at)?Math.max(0,Math.min(1,at)):.5;
    }
    // Wheel notches and trackpad pixels add up to 1.15x steps; at most four
    // steps per frame, so a flick zooms smoothly instead of jumping to 40x.
    let wheelRest=0,wheelSteps=0,wheelFrame=false;
    plotEl.addEventListener("wheel",e=>{
      if(!scope.advanced)return;
      e.preventDefault();
      const lines=e.deltaMode===1?e.deltaY:e.deltaMode===2?e.deltaY*10:e.deltaY/40;
      if(!Number.isFinite(lines)||!lines)return;
      if(wheelRest*lines<0)wheelRest=0;
      wheelRest=Math.max(-10,Math.min(10,wheelRest+lines));
      if(!wheelFrame){wheelFrame=true;requestAnimationFrame(()=>{wheelFrame=false;wheelSteps=0;});}
      const at=position(e);
      while(Math.abs(wheelRest)>=1&&wheelSteps<4){
        const up=wheelRest<0;
        wheelRest+=up?1:-1;wheelSteps++;
        scopeAction(up?"+":"-",at,1.15);
      }
    },{passive:false});
    plotEl.onpointerdown=e=>{
      if(!scope.advanced||e.target.closest("button")||!plotEl.querySelector(".trace-area"))return;
      const x=position(e);
      if(e.button===1){paused=!paused;renderPlot();return;}
      const k=["a","b"].sort((a,b)=>Math.abs(scope[a]-x)-Math.abs(scope[b]-x))[0];
      if(scope.cursors&&(e.shiftKey||e.button===2)){scope.active=k;scope[k]=x;renderPlot();return;}
      scope.active=scope.cursors&&(e.target.dataset.handle||(Math.abs(scope[k]-x)*(plotEl.dataset.cols-1)<=2?k:null))||null;
      renderPlot();
      scope.drag=x;
      plotEl.setPointerCapture(e.pointerId);
    };
    plotEl.onpointermove=e=>{
      if(scope.drag===null){
        const key=e.target.closest(".scope-cursor");
        const hover=key?.classList.contains("scope-a")?"a":key?"b":null;
        if(scope.hover!==hover){scope.hover=hover;renderPlot();}
        return;
      }
      const x=position(e);
      if(scope.active)scope[scope.active]=x;
      else scope.offset=Math.max(0,Math.min(1-1/scope.zoom,scope.offset+(scope.drag-x)/scope.zoom));
      scope.drag=x; renderPlot();
    };
    plotEl.onpointerleave=()=>{if(scope.hover){scope.hover=null;renderPlot();}};
    plotEl.onlostpointercapture=plotEl.onpointerup=()=>{scope.drag=null;};
    plotEl.oncontextmenu=e=>{if(scope.advanced)e.preventDefault();};
  }
  bindScope(plotEl);bindScope($("studio-plot"));
  function renderPlot(){
    plotDirty=false;
    if(S.win===4)paintPlot(plotEl);
    if(inlinePlot&&S.win===2)paintPlot($("studio-plot"));
    if(detached&&!detached.closed){
      try{paintPlot(detached.document.querySelector("pre"));}catch{detached=null;}
    }
  }
  function paintPlot(el){
    const advanced=scope.advanced;
    const names=S.plotOrder;
    const keys=advanced?["+","-","r","a","b","x","g","p"]:["p"];
    const controls=keys.map(key=>`<button data-scope="${key}">${key.toUpperCase()} ${tr(({p:"Preferences",g:"Grid",r:"Reset"})[key]||"")}</button>`).join(" ");
    const legend=names.map((name,i)=>`<button data-trace="${i+1}" aria-pressed="${!hiddenSeries.has(i)}" class="c-s${i}">${i+1} ${esc(name)} ${S.plot.get(name).at(-1)}</button>`).join(" ");
    const link=`<span class="scope-link">● ${esc(S.ex.port||"")} @ ${linkBaud()} baud (${tr(plotterBaud.match)}) <button data-scope="baud">[${advanced&&scope.cursors?"F3":OPT+"+B"}] ${tr("Baud")}</button> <button data-scope="mode">[${OPT}+M] ${tr("Mode")}: ${tr(advanced?"Advanced":"Minimal")}</button></span>`;
    const extra=advanced?`<button data-scope="t">T ${tr(triggers[scope.trigger])}</button> ${el.ownerDocument===document?'\x3cbutton data-scope="detach">D '+tr("Detach")+'</button>':"● "+tr("Linked to IDE")}`:"";
    const header=`${link}<span class="scope-menu">${extra} ${legend} <button data-trace=" ">[Space] ${tr(paused?"Resume":"Pause")}</button> ${controls}</span>`;
    if(!names.length){el.innerHTML=header+"\n"+tr("Run a sketch to plot values");return;}
    const axes=advanced&&scope.axes;
    const w=Math.max(20,Math.min(cols(el),132)-(axes?11:2)), h=Math.max(6,Math.floor(el.clientHeight/(parseFloat(getComputedStyle(el).lineHeight)||19))-7);
    const n=Math.max(...names.map(k=>S.plot.get(k).length)); let len=advanced?Math.min(n,Math.max(2,Math.round(n/scope.zoom))):n;
    let start=advanced?Math.min(n-len,Math.round(n*scope.offset)):0;
    const ref=S.plot.get(names.find((_,i)=>!hiddenSeries.has(i)))||[];
    if(advanced&&scope.trigger!==3&&ref.length>3&&!scope.offset){
      const mid=(Math.min(...ref)+Math.max(...ref))/2;
      const edge=i=>scope.trigger===1?ref[i-1]>=mid&&ref[i]<mid:ref[i-1]<=mid&&ref[i]>mid;
      if(scope.trigger===2&&edge(ref.length-1))paused=true;
      if(scope.trigger<2){
        const edges=ref.map((_,i)=>i).filter(edge);
        if(edges.length>1)len=Math.min(len,3*(edges.at(-1)-edges.at(-2))+1);
        start=edges.filter(i=>i<=n-len).at(-1)??0;
      }
    }
    const data=names.map(name=>S.plot.get(name).slice(start,start+len));
    const values=data.flatMap((a,i)=>hiddenSeries.has(i)?[]:a);
    const lo=values.length?Math.min(...values):0;
    const hi=Math.max(lo+.001,values.length?Math.max(...values):1);
    const cells=Array.from({length:h},()=>Array(w).fill(0)), owners=cells.map(r=>r.map(()=>-1));
    function dot(x,y,i){
      const r=y>>2,c=x>>1;
      cells[r][c]|=DOTS[y%4][x%2];owners[r][c]=i;
    }
    if(advanced&&scope.grid)for(let y=0;y<4*h;y+=2)for(let x=0;x<2*w;x+=2)
      if(x%20===0||y%20===0)dot(x,y,-1);
    function sample(series,pos){
      const at=pos*(series.length-1), k=Math.floor(at);
      return series[k]+(series[Math.ceil(at)]-series[k])*(at-k);
    }
    data.forEach((series,i)=>{
      if(hiddenSeries.has(i)||!series.length)return;
      let prev;
      for(let x=0;x<w*2;x++){
        const v=sample(series,x/(2*w-1));
        const y=Math.round((hi-v)/(hi-lo)*(4*h-1));
        for(let j=Math.min(prev??y,y);j<=Math.max(prev??y,y);j++)dot(x,j,i);
        prev=y;
      }
    });
    const cursors=advanced&&scope.cursors;
    const column=key=>Math.round(scope[key]*(w-1));
    const keysAB=["a","b"], channel=data.findIndex((s,i)=>s.length&&!hiddenSeries.has(i));
    const marks=keysAB.map(k=>data.map((s,i)=>hiddenSeries.has(i)?-1:Math.round((hi-sample(s,scope[k]))/(hi-lo)*(4*h-1))>>2));
    const [left,right]=keysAB.map(column).sort((a,b)=>a-b);
    const cls=k=>"scope-"+k+(scope.active===k||scope.hover===k?" grabbed":"");
    const indent=axes?" ".repeat(9):"";
    let lines=[],delta="";
    el.classList.add("scope-view");
    el.ondblclick=e=>{if(advanced&&!e.target.closest("button"))scopeAction("r");};
    if(cursors&&channel>=0){
      const name=names[channel], series=data[channel], times=sampleTimes.get(name).slice(start,start+len);
      const [a,b]=keysAB.map(k=>sample(series,scope[k]));
      const [ta,tb]=keysAB.map(k=>sample(times,scope[k]));
      const ms=Math.abs(tb-ta), freq=ms?(1000/ms).toFixed(1)+"Hz":"—",dy=(b-a).toFixed(3);
      const gap=right-left;
      const text=[gap>=30?` Δt ${ms.toFixed(2)}ms · ${freq} · ΔY ${dy} `:null,
        gap>=30?`Δt${ms.toFixed(1)}ms ${freq} ΔY${dy}`:null,
        gap>=14?` Δt ${ms.toFixed(1)}ms · ${freq} `:null,gap>=14?`Δt${Math.round(ms)}ms ${parseInt(freq)||0}Hz`:null,`${ms.toFixed(1)}ms`,`${Math.round(ms)}ms`].find(s=>s&&s.length<gap)||"";
      const n=gap-1-text.length;
      lines.push(indent+" ".repeat(left)+(gap<4?"":"├"+"─".repeat(n>>1)+text+"─".repeat(n-(n>>1))+"┤"));
      const handles=Array(w).fill(" "),used=new Set([left,right]);
      keysAB.forEach(k=>{
        const x=column(k),label=[-1,1,-2,2,-3,3].map(d=>x+d).find(i=>i>=0&&i<w&&!used.has(i));
        used.add(label);
        const pill=s=>`<span data-handle="${k}" class="dot scope-cursor pill ${cls(k)}">${s}</span>`;
        handles[label]=pill(k.toUpperCase());handles[x]=pill("▾");
      });
      lines.push(indent+handles.join(""));
      delta=`\n<span class="pill ${cls("a")}">[A]</span> ${ta.toFixed(1)}ms ${a.toFixed(3)}  <span class="pill ${cls("b")}">[B]</span> ${tb.toFixed(1)}ms ${b.toFixed(3)}  [Δ] Δt ${ms.toFixed(2)} ms · ${freq} · Δ${esc(name)} ${dy}`;
    }
    for(let y=0;y<h;y++){
      const ticks=keysAB.filter((k,i)=>cursors&&marks[i][channel]===y);
      const label=axes?(y%5===0||y===h-1?(hi-(hi-lo)*y/(h-1)).toFixed(2).padStart(8):"        ")+"│":"";
      let line=`<span class="c-mut">${axes&&ticks.length?label.slice(0,-ticks.length)+ticks.map(k=>`<span class="scope-${k}">▸</span>`).join(""):label}</span>`;
      for(let x=0;x<w;x++){
        const k=cursors&&keysAB.find(k=>column(k)===x),i=owners[y][x];
        const cross=k&&marks[keysAB.indexOf(k)].includes(y);
        const guide=k&&i<0;
        const glyph=cross?"┼":guide?(scope.active===k||scope.hover===k?"│":"┆"):String.fromCharCode(0x2800+cells[y][x]);
        const style=cross||guide?"scope-cursor "+cls(k)+(cross?" cross":" guide"):i<0?"c-mut":"c-s"+i;
        line+=`<span class="dot${!x&&!y?" trace-area":""} ${style}${cursors&&x>left&&x<right?" scope-span":""}">${glyph}</span>`;
      }
      lines.push(line);
    }
    const axis=axes?`\n         ${[0,.25,.5,.75,1].map(f=>String(start+Math.round((len-1)*f)).padEnd(Math.floor(w/4))).join("").trimEnd()}  #`:"";
    el.innerHTML=header+"\n"+lines.join("\n")+axis+delta+(advanced?`   ${scope.zoom.toFixed(2)}×`:"");
    el.dataset.cols=String(w);

    el.classList.toggle("advanced",advanced);
  }

  /* ======================= virtual board ======================= */
  const LED_COLORS = { 10:"#34ef87", 11:"#409aff", 13: "#ffb000", 9: "#ff4d4d", 4: "#ff4d4d", 5: "#ffd23f", 6: "#3ddc84" };
  function renderLeds() {
    const row = $("st-leds");
    const base = S.ex.board === R4.board ? [13,9,10,11] : [13];
    $("rgb-controls").hidden = base.length === 1;
    const pins = [...base, ...[...S.pins.keys()].filter(p => !base.includes(p) && S.pins.get(p).mode === 1)].slice(0,8);
    if (row.childElementCount !== pins.length || row.dataset.pins !== pins.join(",")) {
      row.textContent = "";
      row.dataset.pins = pins.join(",");
      for (const p of pins) {
        const d = document.createElement("div");
        d.className = "led";
        d.dataset.pin = String(p);
        d.style.setProperty("--led", LED_COLORS[p] || "#ff4d4d");
        const i = document.createElement("i");
        const s = document.createElement("span");
        s.textContent = p === 13 ? "L 13" : `D${p}`;
        d.append(i, s);
        row.append(d);
      }
    }
    for (const d of row.children) {
      const p = S.pins.get(Number(d.dataset.pin));
      const v = p ? (p.pwm !== undefined ? p.pwm / 255 : p.v) : 0;
      const on = v > 0.02;
      const pin = d.dataset.pin;
      const label = (pin === "13" ? "L 13" : "D"+pin) + (on ? " HIGH" : " LOW");
      if (d.lastChild.textContent !== label) d.lastChild.textContent = label;
      d.classList.toggle("on", on);
      const toggle = $("rgb-" + pin);
      if (toggle && toggle.getAttribute("aria-pressed") !== String(on)) toggle.setAttribute("aria-pressed", String(on));
      d.firstChild.style.opacity = v > 0.02 ? String(0.35 + 0.65 * v) : "";
    }
  }
  const lab = window.lowlvlLab;
  const pinEvent = (pin, v) => lab.event({ type: "pin", pin, value: v ? 1 : 0, at: S.vt });
  const board = {
    now: () => S.vt,
    pinMode(p, m) { S.pins.set(p, { mode: m, v: 0 }); },
    digitalWrite(p, v) { const s = S.pins.get(p) || { mode: 1 }; s.v = v ? 1 : 0; delete s.pwm; S.pins.set(p, s); if (S.running) pinEvent(p, v); },
    analogWrite(p, v) { const s = S.pins.get(p) || { mode: 1 }; s.pwm = v; s.v = v > 0 ? 1 : 0; S.pins.set(p, s); lab.event({ type: "pwm", pin: p, value: v }); },
    digitalRead(p) { if (p === 2) return S.button ? 0 : 1; const s = S.pins.get(p); return s ? s.v : 0; },
    analogRead(p) {
      if (p !== 14) return 300 + Math.round(Math.random() * 20);
      const value = Math.max(0, Math.min(1023, S.pot + Math.round((Math.random() - 0.5) * 6)));
      lab.event({ type: "analog", value, plotter: S.win === 4 });
      return value;
    },
    tone() {},
    serialBegin(baud) { S.baud = baud; renderStatus(); $("st-port").textContent = `${S.ex.port} · ${baud} baud`; },
    serialWrite: (s) => serialWrite(s),
  };

  const channels = { RED:9, GREEN:10, BLUE:11 };
  function renderRGB() {
    $("rgb-controls").innerHTML = ["Red","Green","Blue","All"].map((label,i) =>
      `<button id="rgb-${i+9}">${tr(label)}</button>`).join("");
    $("rgb-controls").onclick = e => {
      if (!e.target.matches("button")) return;
      const pin = +e.target.id.slice(4);
      const pins = pin===12 ? [9,10,11] : [pin];
      const on = !pins.every(p => S.pins.get(p)?.v);
      pins.forEach(p=>board.digitalWrite(p,on));
      renderLeds();
    };
    renderLeds();
  }
  $("tx").onsubmit = e => {
    e.preventDefault();
    const input = $("tx-command"), cmd = input.value.trim().toUpperCase();
    const match = /^(RED|GREEN|BLUE|RGB) (ON|OFF)$/.exec(cmd);
    if (match && S.ex.board === R4.board) {
      const pins = match[1] === "RGB" ? [9,10,11] : [channels[match[1]]];
      pins.forEach(pin => board.digitalWrite(pin,match[2]==="ON"));
      renderLeds();
      serialPush("✓ " + cmd, "note");
    } else serialPush("TX > " + cmd);
    renderSerial(true);
    input.value = "";
  };
  document.addEventListener("lowlvl:languagechange", () => {
    renderHome(); renderRGB(); renderMeter(); renderPlot();fileTabs();
    if (S.modal?.palette) $("pick-theme").textContent = t("Live Theme Picker");
    else if (S.modal?.picker) preview(S.modal.index);
  });
  function setStep(text, pct) {
    $("st-step").textContent = text;
    const log=$("console");
    log.textContent=(log.textContent+"\n"+text).split("\n").slice(-5).join("\n");
    log.scrollTop=log.scrollHeight;
    if (pct !== undefined) $("st-progress").style.width = `${pct}%`;
  }
  function setMem(flash, ram) {
    const ex = S.ex;
    if (!ex.flash) { $("st-flash").style.width = "0"; $("st-ram").style.width = "0"; $("st-flash-v").textContent = "–"; $("st-ram-v").textContent = "–"; return; }
    const f = Math.round(flash / ex.flash * 100), r = Math.round(ram / ex.ram * 100);
    $("st-flash").style.width = `${f}%`; $("st-ram").style.width = `${r}%`;
    $("st-flash-v").textContent = `${f}%`; $("st-ram-v").textContent = `${r}%`;
  }

  let runToken = 0;
  function run(opts) {
    const show = S.shown = !(opts && opts.quiet);
    if (!verify(!show)) { if (!show) verify(false); return; }
    stop(true);
    const token = ++runToken;
    const ex = S.ex;
    paused = false; hiddenSeries.clear();
    $("st-run").disabled = true;
    $("st-stop").disabled = false;
    const len = code.value.length;
    const flash = ex.base[0] + len * 6, ram = ex.base[1] + Math.round(len / 3);
    const steps = ex.kind === "cpp"
      ? [[`$ clang++ -std=c++20 -Wall ${optimization} ${ex.file}`, 30], ["Compiling…", 70], ["Linking…", 100]]
      : [[`$ arduino-cli compile --fqbn ${ex.fqbn}`, 20], ["Compiling sketch…", 45], ["Compiling core…", 60], ["Linking…", 70],
        [`$ arduino-cli upload -p ${ex.port} --fqbn ${ex.fqbn}`, 80], [`Uploading to ${ex.port}…`, 95], ["Done uploading.", 100]];
    let i = 0;
    S.serial = []; S.partial = ""; S.plot = new Map(); S.plotOrder = []; sampleTimes.clear();
    serialPush(`── ${ex.kind === "cpp" ? "build and run" : "upload"}: ${ex.file} → ${ex.board} (simulated) ──`, "note");
    S.building = true;
    renderHome();
    const next = () => {
      if (token !== runToken) { S.building = false; return; }
      if (i >= steps.length) {
        S.building = false;
        if (ex.flash) {
          setMem(flash, ram);
          serialPush(`Sketch uses ${flash.toLocaleString("en-US")} bytes (${Math.round(flash / ex.flash * 100)}%) of program storage space. Maximum is ${ex.flash.toLocaleString("en-US")} bytes.`, "note");
          serialPush(`Global variables use ${ram.toLocaleString("en-US")} bytes (${Math.round(ram / ex.ram * 100)}%) of dynamic memory.`, "note");
        } else setMem(0, 0);
        setStep(ex.kind === "cpp" ? "✓ Built; running" : "✓ Uploaded; running", 100);
        if (ex.kind === "cpp") runCpp(token); else startVM();
        if (show && S.win === 2 && !S.modal) setWin(3);
        return;
      }
      const [label, pct] = steps[i++];
      setStep(label, pct);
      if (label.startsWith("$")) serialPush(label, "note");
      setTimeout(next, 260 + Math.random() * 180);
    };
    next();
  }

  function startVM() {
    S.pins = new Map();
    S.vt = 0;
    try {
      S.gen = E.makeVM(E.parse(E.lex(code.value)), board);
    } catch (e) {
      fail(e);
      return;
    }
    S.running = true;
    lab.start(S.ex.id);
    if (S.shown) lab.event({ type: "run" });
    S.wall0 = performance.now();
    $("st-run").disabled = false;
    $("st-stop").disabled = false;
    renderStatus();
    renderHome();
    loop();
  }
  function runCpp(token) {
    S.running = true;
    $("st-run").disabled = false;
    serialPush("(a browser can't run C++20: what the program prints is computed by this page from the same math)", "note");
    if(S.ex.id==="sensor"){
      const header=textFor("header");
      const vref=Number(header.match(/vref\s*=\s*([\d.]+)/)?.[1]);
      const mask=Number(header.match(/mask\s*=\s*(0x[\da-f]+|\d+)/i)?.[1]);
      const tests=[...code.value.matchAll(/assert\(adc::volts\((0x[\da-f]+|\d+)\)\s*==\s*(adc::vref|[\d.]+)\)/gi)];
      const ok=mask&&Number.isFinite(vref)&&tests.length&&tests.every(([,v,expected])=>Math.abs(vref*(Number(v)&mask)/mask-(expected==="adc::vref"?vref:Number(expected)))<1e-6);
      const output="./sensor · "+t("Browser simulation")+" · "+tests.length+" tests · exit "+(ok?0:1);
      serialPush(output,ok?"note":"err");setStep(output,100);stop(true);return;
    }
    const N = 64;
    const sig = Array.from({ length: N }, (_, n) => Math.sin(2 * Math.PI * 4 * n / N) + 0.35 * Math.sin(n * 2.7));
    const sm = sig.map((_, i) => { let s = 0, c = 0; for (let k = Math.max(0, i - 3); k <= i; k++) { s += sig[k]; c++; } return s / c; });
    let best = 1, bm = 0;
    for (let k = 1; k < N / 2; k++) { let re = 0, im = 0; for (let n = 0; n < N; n++) { re += sm[n] * Math.cos(-2 * Math.PI * k * n / N); im += sm[n] * Math.sin(-2 * Math.PI * k * n / N); } const mag = Math.hypot(re, im); if (mag > bm) { bm = mag; best = k; } }
    let n = 0;
    const timer = setInterval(() => {
      if (token !== runToken) { clearInterval(timer); return; }
      for (let k = 0; k < 4 && n < N; k++, n++) serialWrite(`in:${sig[n].toFixed(3)},filtered:${sm[n].toFixed(3)}\n`);
      if (n >= N) {
        clearInterval(timer);
        serialWrite(`strongest bin: ${best} of ${N / 2}\n`);
        serialPush("process exited with code 0", "note");
        S.running = false;
        $("st-stop").disabled = true;
        setStep("✓ Program finished (exit 0)");
        renderStatus();
        renderHome();
      }
    }, 40);
  }
  function fail(e) {
    stop(true);
    const line = e.line || (e.node && e.node.line) || 1;
    const c = e.col || 1;
    S.diags = [{ sev: "error", line, col: c, msg: e.message, file: S.ex.file }];
    serialPush(`runtime error: ${S.ex.file}:${line}: ${e.message}`, "err");
    setStep("✖ Stopped: runtime error");
    renderDiags("");
    renderSerial(true);
    renderStatus();
  }
  function stop(silent) {
    runToken++;
    S.building = false;
    if (S.running && !silent) serialPush("stopped", "note");
    S.running = false;
    S.gen = null;
    cancelAnimationFrame(S.raf);
    $("st-run").disabled = false;
    $("st-stop").disabled = true;
    renderStatus();
  }
  function loop() {
    cancelAnimationFrame(S.raf);
    const step = (now) => {
      if (!S.running || !S.gen) return;
      if (!document.hidden) {
        const target = (now - S.wall0) * S.speed;
        let budget = 40000;
        try {
          while (S.vt < target && budget-- > 0) {
            const r = S.gen.next();
            if (r.done) { S.running = false; break; }
            S.vt += r.value > 0 ? r.value : 0.02;
          }
        } catch (e) { fail(e); return; }
        if (S.vt < target - 1000) S.wall0 = now - S.vt / S.speed; // fell behind: don't spiral
      }
      renderLeds();
      if (now - S.lastDraw >= 49) {
        S.lastDraw = now - ((now - S.lastDraw) % 50);
        renderSerial(false);
        if (plotDirty) renderPlot();
      }
      S.raf = requestAnimationFrame(step);
    };
    S.raf = requestAnimationFrame(step);
  }

  /* ======================= wiring ======================= */
  function loadExample(id,retain=false) {
    stop(true);
    hiddenSeries.clear(); paused = false; S.baud = 115200;
    $("st-example").value = id;
    S.ex = EXAMPLES.find((x) => x.id === id) || EXAMPLES[0];
    if(!retain)buffers.delete(id);
    code.value = textFor(id);
    if(id===secondary)secondary=id==="header"?"sensor":"header";
    fileTabs();
    $("console").textContent="";
    S.diags = []; S.live = [];
    S.pins = new Map();
    S.serial = []; S.partial = ""; S.plot = new Map(); S.plotOrder = []; sampleTimes.clear();
    $("st-tab-editor").textContent = "2: "+t("Code Studio");
    $("st-board-name").textContent = S.ex.board;
    $("st-port").textContent = `${S.ex.port} · 115200 baud`;
    root.querySelector(".board-pcb").hidden = S.ex.kind === "cpp";
    setStep(S.ex.hint || "Ready. Press Upload / Run.", 0);
    setMem(0, 0);
    renderDiags("");
    renderLeds();
    renderStatus();
    renderHome();
  }
  function renderAll() { renderEditor(); renderHome(); renderStatus(); renderPlot(); }

  (function init() {
    const sel = $("st-example");
    const main = document.createElement("optgroup"); main.label = "Featured";
    const more = document.createElement("optgroup"); more.label = "More sketches";
    for (const ex of EXAMPLES) {
      const o = document.createElement("option");
      o.value = ex.id;
      o.textContent = ex.label;
      (ex.more ? more : main).append(o);
    }
    sel.append(main, more);
    sel.addEventListener("change", () => { loadExample(sel.value); setWin(2); });
    $("st-errstyle").addEventListener("change", (e) => { S.style = e.target.value; renderDiags(S.verified && !S.diags.length ? "" : ""); renderEditor(); });
    $("st-verify").addEventListener("click", () => target(false));
    $("st-bug").addEventListener("click", injectBug);
    $("st-run").addEventListener("click", () => perform("run"));
    $("st-stop").addEventListener("click", () => { stop(); setStep("Stopped."); renderSerial(true); renderHome(); });
    $("st-speed").addEventListener("change", (e) => { S.speed = Number(e.target.value) || 1; S.wall0 = performance.now() - S.vt / S.speed; });
    const btn = $("st-button");
    const press = (on) => (e) => { e.preventDefault(); S.button = on; lab.event({ type: "button", value: on }); btn.classList.toggle("down", on); };
    btn.addEventListener("pointerdown", press(true));
    for (const ev of ["pointerup", "pointerleave", "pointercancel"]) btn.addEventListener(ev, press(false));
    btn.addEventListener("keydown", (e) => { if (e.key === " " || e.key === "Enter") press(true)(e); });
    btn.addEventListener("keyup", (e) => { if (e.key === " " || e.key === "Enter") press(false)(e); });
    $("st-pot").addEventListener("input", (e) => { S.pot = Number(e.target.value); $("st-pot-v").textContent = e.target.value; });
    window.addEventListener("resize", () => { renderHome(); renderPlot(); });
    document.addEventListener("visibilitychange", () => { if (!document.hidden && S.running) S.wall0 = performance.now() - S.vt / S.speed; });
    renderRGB(); renderMeter();
    for (const ex of EXAMPLES){
      try{const value=localStorage.getItem("lowlvl:file:"+ex.id);if(value!==null){buffers.set(ex.id,value);saved.set(ex.id,value);}}catch{}
    }
    const linked = EXAMPLES.some((ex) => ex.id === lab.example) ? lab.example : null;
    loadExample(linked || "blink",true);
    // Show-once "What's New": only for a returning visitor who saw an older version.
    let seenVersion=null;
    try{showChangelog=localStorage.getItem("lowlvl:show-changelog")!=="0";seenVersion=localStorage.getItem("lowlvl:changelog");localStorage.setItem("lowlvl:changelog",model.version);}catch{}
    setWin(linked ? 2 : 1);
    loadThemes();
    // bring the board to life the first time the studio scrolls into view (stays on Home)
    const io = "IntersectionObserver" in window ? new IntersectionObserver((es) => {
      if (es.some((x) => x.isIntersecting)) {
        io.disconnect(); if (!runToken || (runToken === 1 && S.win === 1)) run({ quiet: true });
        if (seenVersion && seenVersion !== model.version && showChangelog && $("st-modal").hidden) whatsNew();
      }
    }, { threshold: 0.25 }) : null;
    if (io) io.observe(root); else run({ quiet: true });
  })();
})();
