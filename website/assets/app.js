// SPDX-License-Identifier: Apache-2.0
// lowlvl-cli website: release info, OS detection, install commands and the
// interactive terminal preview. Plain JS, no dependencies, no inline styles
// in markup (CSP); every external string is inserted as text, never as HTML.
"use strict";

const FALLBACK_REPO = "manuelrdev/lowlvl-cli";
const REPO_RE = /^[A-Za-z0-9-]{1,39}\/[A-Za-z0-9._-]{1,100}$/;

/* ---------- repository and URLs ---------- */

function detectRepo() {
  const q = new URLSearchParams(location.search).get("repo");
  if (q && REPO_RE.test(q)) return q;
  const m = location.hostname.match(/^([a-z0-9-]+)\.github\.io$/i);
  if (m) {
    const first = location.pathname.split("/").filter(Boolean)[0];
    const name = first && !first.includes(".") ? first : "lowlvl-cli";
    return `${m[1]}/${name}`;
  }
  return FALLBACK_REPO;
}

const REPO = detectRepo();
const CONFIGURED = REPO_RE.test(REPO);
const [OWNER, NAME] = REPO.split("/");
const GH = `https://github.com/${REPO}`;
const SITE = location.hostname.endsWith(".github.io")
  ? `${location.origin}/${NAME}/`
  : `https://${OWNER}.github.io/${NAME}/`;

/* Show a command with line-break chances after "/" and spaces, so long URLs
   wrap at sensible points; copying (textContent) is unaffected. */
function setCommand(el, text) {
  if (!el) return;
  el.textContent = "";
  for (const part of text.split(/(?<=[/ ])/)) {
    el.append(part, document.createElement("wbr"));
  }
}

function fillLinks() {
  for (const a of document.querySelectorAll("[data-repo-link]")) {
    a.href = CONFIGURED ? GH + a.dataset.repoLink : "#";
  }
  const set = (id, text) => {
    const el = document.getElementById(id);
    setCommand(el, text);
  };
  const sh = `curl -fsSL ${SITE}install.sh | sh`;
  set("hero-cmd-text", sh);
  set("cmd-linux", sh);
  set("cmd-macos", sh);
  set("cmd-windows", `irm ${SITE}install.ps1 | iex`);
  set("cmd-brew", `brew tap ${OWNER}/${NAME} ${GH} && brew install lowlvl-cli`);
  set("cmd-source", `cargo install --locked --git ${GH} lowlvl-cli`);
}

/* ---------- platform detection ---------- */

async function detectPlatform() {
  const ua = navigator.userAgent;
  const uad = navigator.userAgentData;
  const platform = (uad && uad.platform) || navigator.platform || "";
  let os = "linux";
  if (/android|iphone|ipad|ipod/i.test(ua)) os = "mobile";
  else if (/win/i.test(platform) || /windows/i.test(ua)) os = "windows";
  else if (/mac/i.test(platform) || /mac os x/i.test(ua)) os = "macos";
  let arch = /aarch64|arm64/i.test(ua) ? "aarch64" : "x86_64";
  let archKnown = /aarch64|arm64|x86_64|x64|amd64|win64/i.test(ua);
  if (uad && uad.getHighEntropyValues) {
    try {
      const v = await uad.getHighEntropyValues(["architecture"]);
      if (v.architecture) {
        arch = v.architecture === "arm" ? "aarch64" : "x86_64";
        archKnown = true;
      }
    } catch (_) { /* keep the guess */ }
  }
  if (os === "macos" && !archKnown) arch = "aarch64"; // Safari hides it; Apple Silicon is the common case
  const target = {
    windows: "x86_64-pc-windows-msvc",
    macos: `${arch}-apple-darwin`,
    linux: `${arch}-unknown-linux-musl`,
  }[os];
  return { os, arch, archKnown, target };
}


function selectTab(id) {
  for (const t of document.querySelectorAll('[role="tab"]')) {
    const on = t.id === id;
    t.setAttribute("aria-selected", String(on));
    t.tabIndex = on ? 0 : -1;
    document.getElementById(t.getAttribute("aria-controls")).hidden = !on;
  }
}

function setupTabs() {
  const tabs = [...document.querySelectorAll('[role="tab"]')];
  tabs.forEach((t, i) => {
    t.addEventListener("click", () => selectTab(t.id));
    t.addEventListener("keydown", (e) => {
      const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
      if (!d) return;
      const next = tabs[(i + d + tabs.length) % tabs.length];
      selectTab(next.id);
      next.focus();
    });
  });
}

function setupCopy() {
  for (const b of document.querySelectorAll("[data-copy]")) {
    b.addEventListener("click", async () => {
      const text = document.getElementById(b.dataset.copy).textContent;
      try {
        await navigator.clipboard.writeText(text);
        b.textContent = "Copied";
      } catch (_) {
        b.textContent = "Select ↵";
      }
      setTimeout(() => { b.textContent = "Copy"; }, 1600);
    });
  }
}

/* ---------- latest release ---------- */

function fmtSize(n) {
  if (!Number.isFinite(n)) return "";
  return n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`;
}

function safeDownloadUrl(u) {
  try {
    const url = new URL(u);
    return url.protocol === "https:" && url.hostname === "github.com" ? url.href : null;
  } catch (_) {
    return null;
  }
}

async function latestRelease() {
  const key = `lowlvl-release:${REPO}`;
  try {
    const cached = JSON.parse(sessionStorage.getItem(key) || "null");
    if (cached && Date.now() - cached.at < 10 * 60 * 1000) return cached.data;
  } catch (_) { /* storage unavailable */ }
  const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
    headers: { Accept: "application/vnd.github+json" },
  });
  if (!res.ok) throw new Error(res.status === 404 ? "no release published yet" : `GitHub API: HTTP ${res.status}`);
  const data = await res.json();
  try { sessionStorage.setItem(key, JSON.stringify({ at: Date.now(), data })); } catch (_) { /* ignore */ }
  return data;
}

/* ---------- download card ---------- */

const TARGET_LABEL = {
  "x86_64-pc-windows-msvc": ["windows", "Windows", "x64"],
  "aarch64-apple-darwin": ["macos", "macOS", "Apple Silicon"],
  "x86_64-apple-darwin": ["macos", "macOS", "Intel"],
  "x86_64-unknown-linux-musl": ["linux", "Linux", "x86_64"],
  "aarch64-unknown-linux-musl": ["linux", "Linux", "ARM64"],
};
const WHERE = {
  windows: "Installs into C:\\Developer\\lowlvl-cli (asks before creating C:\\Developer). No admin rights; the download's SHA-256 is checked.",
  macos: "Installs into ~/Developer/lowlvl-cli: app, settings, Arduino cores and sketches in one folder. The SHA-256 (and minisign signature, if installed) is checked.",
  linux: "Installs into /Developer/lowlvl-cli or ~/Developer/lowlvl-cli, your choice; sudo only if you pick /Developer. The SHA-256 (and minisign signature, if installed) is checked.",
};
let RELEASE = null;
let RELEASE_ERROR = "";
let DETECTED = null;
let CURRENT_TARGET = "x86_64-unknown-linux-musl";

function renderDownload(target) {
  CURRENT_TARGET = target;
  const [os, osName, cpu] = TARGET_LABEL[target] || TARGET_LABEL["x86_64-unknown-linux-musl"];
  const detected = DETECTED && DETECTED.target === target;
  const head = document.getElementById("dl-os");
  head.textContent = "";
  const strong = document.createElement("strong");
  strong.textContent = `${osName} · ${cpu}`;
  head.append(detected ? "Detected " : DETECTED && DETECTED.os === "mobile" ? "For your computer: " : "Selected ", strong);
  document.getElementById("dl-target").value = target;
  setCommand(document.getElementById("hero-cmd-text"),
    os === "windows" ? `irm ${SITE}install.ps1 | iex` : `curl -fsSL ${SITE}install.sh | sh`);
  document.getElementById("dl-cmd-label").textContent =
    os === "windows" ? "Install with one PowerShell command:" : "Install with one terminal command:";
  document.getElementById("dl-where").textContent = WHERE[os];
  selectTab(`tab-${os}`);

  const primary = document.getElementById("dl-primary");
  const note = document.getElementById("dl-note");
  note.textContent = "";
  for (const tr of document.querySelectorAll("#rel-assets tbody tr")) {
    tr.classList.toggle("mine", tr.dataset.target === target);
  }
  const asset = RELEASE && RELEASE.assets.find((a) => a.target === target);
  if (asset) {
    primary.href = asset.url;
    primary.textContent = `Download for ${osName} (${asset.name.endsWith(".zip") ? ".zip" : ".tar.gz"}, ${fmtSize(asset.size)})`;
    note.append(`${asset.name} · v${RELEASE.version}`);
    if (asset.digest) {
      note.append(" · SHA-256 ");
      const code = document.createElement("code");
      code.textContent = `${asset.digest.slice(0, 16)}…`;
      code.title = asset.digest;
      note.append(code);
    }
    if (detected && os === "macos" && !DETECTED.archKnown) note.append(" · Intel Mac? Choose it above.");
  } else {
    primary.href = "#release";
    primary.textContent = "Download archive";
    note.textContent = RELEASE ? `No ${osName} ${cpu} build in v${RELEASE.version}; see all releases.`
      : RELEASE_ERROR || "Loading the latest release…";
  }
}

async function showRelease() {
  const meta = document.getElementById("rel-meta");
  const badge = document.getElementById("rel-version");
  const tbody = document.querySelector("#rel-assets tbody");
  const fallback = (msg) => {
    RELEASE_ERROR = `${msg}. The install command above still works.`;
    renderDownload(CURRENT_TARGET);
    badge.textContent = "—";
    meta.textContent = "";
    meta.append(`${msg}. `);
    if (CONFIGURED) {
      const a = document.createElement("a");
      a.href = `${GH}/releases/latest`;
      a.textContent = "Open GitHub Releases";
      meta.append(a);
    }
    document.getElementById("rel-assets").hidden = true;
    document.getElementById("rel-notes-wrap").hidden = true;
  };
  if (!CONFIGURED) {
    fallback("This site is not connected to a repository yet");
    return;
  }
  let rel;
  try {
    rel = await latestRelease();
  } catch (e) {
    fallback(`Could not load release data (${e.message})`);
    return;
  }
  const version = String(rel.tag_name || "").replace(/^v/, "");
  badge.textContent = version || "?";
  const date = rel.published_at ? new Date(rel.published_at).toLocaleDateString(undefined, { dateStyle: "medium" }) : "";
  meta.textContent = `Published ${date}.`;
  tbody.textContent = "";
  const assets = [];
  for (const a of rel.assets || []) {
    const url = safeDownloadUrl(a.browser_download_url);
    if (!url) continue;
    const tr = document.createElement("tr");
    const name = document.createElement("td");
    const link = document.createElement("a");
    link.href = url;
    link.textContent = a.name;
    name.append(link);
    const size = document.createElement("td");
    size.textContent = fmtSize(a.size);
    const hash = document.createElement("td");
    hash.className = "hash";
    const digest = typeof a.digest === "string" && /^sha256:[0-9a-f]{64}$/.test(a.digest) ? a.digest.slice(7) : "";
    hash.textContent = digest || (a.name.startsWith("lowlvl-cli-") ? "in checksums.txt" : "");
    hash.title = digest;
    tr.append(name, size, hash);
    const target = Object.keys(TARGET_LABEL).find((t) => a.name === `lowlvl-cli-${version}-${t}.tar.gz` || a.name === `lowlvl-cli-${version}-${t}.zip`);
    if (target) {
      tr.dataset.target = target;
      assets.push({ target, url, name: a.name, size: a.size, digest });
    }
    tbody.append(tr);
  }
  RELEASE = { version, assets };
  renderDownload(CURRENT_TARGET);
  const notes = document.getElementById("rel-notes");
  notes.textContent = (rel.body || "No notes.").slice(0, 20000);
}

/* ---------- terminal preview ---------- */

const COLS = 80;
const ROWS = 24;
// Default terminal colors used for "reset" and the 16 ANSI colors (Terminal Native).
const TERM_DEFAULT = { fg: "#d0d4dc", bg: "#14171c" };
const ANSI = [
  "#1d1f24", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#c8ccd4",
  "#5c6370", "#ff7b86", "#b5e890", "#ffd68a", "#7cc4ff", "#de95f0", "#7fd8e2", "#ffffff",
];

let themes = [];
let theme = null;
let activeWin = 2;
let showBanner = true;
let plotPhase = 0;
let animating = false;

function webColor(v, fallback) {
  if (!v || v === "reset") return fallback;
  if (v.startsWith("ansi:")) return ANSI[Number(v.slice(5)) & 15];
  return /^#[0-9a-f]{6}$/i.test(v) ? v : fallback;
}

/** Style for a slot: {fg, bg, b, i, u}. `*_bg` slots color the background. */
function slot(key) {
  const s = (theme && theme.slots[key]) || {};
  const base = (theme && theme.slots["ui.bg"]) || {};
  const pageBg = webColor(base.c, TERM_DEFAULT.bg);
  const out = { b: !!s.b, i: !!s.i, u: !!s.u };
  if (key.endsWith("_bg")) {
    out.bg = webColor(s.c, pageBg);
  } else {
    out.fg = webColor(s.c, TERM_DEFAULT.fg);
    if (s.bg) out.bg = webColor(s.bg, pageBg);
  }
  if (s.r) {
    const fg = out.fg || TERM_DEFAULT.fg;
    out.fg = out.bg || pageBg;
    out.bg = fg;
  }
  return out;
}

const mix = (...styles) => Object.assign({}, ...styles);
const seg = (t, style) => ({ t, s: style || {} });
const width = (segs) => segs.reduce((n, x) => n + [...x.t].length, 0);

function fit(segs, w, fillStyle) {
  const out = [];
  let n = 0;
  for (const x of segs) {
    const chars = [...x.t];
    if (n >= w) break;
    const take = chars.slice(0, w - n);
    out.push(seg(take.join(""), x.s));
    n += take.length;
  }
  if (n < w) out.push(seg(" ".repeat(w - n), fillStyle || {}));
  return out;
}

/* C/C++ highlighter, close enough to lowlvl-cli's own lexer for a preview. */
const KW = new Set("if else for while do return break continue switch case default static const void struct class public private new delete true false nullptr sizeof".split(" "));
const TY = new Set("int float double char bool long short unsigned uint8_t uint16_t uint32_t int32_t size_t String byte auto".split(" "));
const BUILTIN = new Set("pinMode digitalWrite digitalRead analogRead analogWrite delay millis Serial HIGH LOW INPUT OUTPUT INPUT_PULLUP LED_BUILTIN Wire".split(" "));

function highlight(line) {
  const inc = line.match(/^(#include)(\s+)(<[^>]*>|"[^"]*")(.*)$/);
  if (inc) {
    return [seg(inc[1], slot("syntax.preprocessor")), seg(inc[2], {}), seg(inc[3], slot("syntax.string")),
      seg(inc[4], slot("syntax.comment"))];
  }
  const out = [];
  const re = /(\/\/.*$)|("(?:[^"\\]|\\.)*")|(#\s*\w+)|(\b\d+(?:\.\d+)?f?\b|\b0x[0-9a-fA-F]+\b)|([A-Za-z_]\w*)|(\s+)|([()[\]{};,.])|(.)/g;
  let m;
  while ((m = re.exec(line))) {
    const [t, com, str, pre, num, id, ws, punct] = m;
    let k = "syntax.operator";
    if (com) k = "syntax.comment";
    else if (str) k = "syntax.string";
    else if (pre) k = "syntax.preprocessor";
    else if (num) k = "syntax.number";
    else if (ws) k = null;
    else if (punct) k = "syntax.punctuation";
    else if (id) {
      const rest = line.slice(re.lastIndex);
      if (KW.has(id)) k = "syntax.keyword";
      else if (TY.has(id)) k = "syntax.type";
      else if (BUILTIN.has(id)) k = "syntax.arduino_builtin";
      else if (/^\s*\(/.test(rest)) k = "syntax.function";
      else k = "syntax.identifier";
    }
    out.push(seg(t, k ? slot(k) : {}));
  }
  return out;
}

const SKETCH = [
  "#include <Wire.h>",
  "",
  "const int SENSOR = 0x48;",
  "",
  "void setup() {",
  "  Serial.begin(115200);",
  "  pinMode(LED_BUILTIN, OUTPUT);",
  "  Wire.begin();",
  "}",
  "",
  "void loop() {",
  "  float t = readTemp(SENSOR) * 0.0625f;",
  "  digitalWrite(LED_BUILTIN, t > 30 ? HIGH : LOW)",
  "  Serial.print(\"temp:\");",
  "  Serial.println(t);",
  "  delay(250);",
  "}",
];
const ERR_LINE = 13;

function homeRows(h) {
  const L = 46;
  const head = (t) => [seg(` ${t}`, slot("ui.muted"))];
  const item = (t, key, sel) => {
    const st = sel ? mix(slot("ui.fg"), { bg: slot("ui.selection_bg").bg }) : slot("ui.fg");
    const left = `${sel ? " ▸ " : "   "}${t}`;
    return [seg(left, st), seg(" ".repeat(Math.max(1, L - 2 - left.length - key.length)), sel ? st : {}),
      seg(key, slot("ui.muted"))];
  };
  const left = [
    [seg(" ▍lowlvl-cli", mix(slot("ui.accent"), { b: true }))],
    [seg(" Arduino & C/C++ in your terminal", slot("ui.muted"))],
    [], head("CREATE"),
    item("New Arduino Sketch", "Ctrl+N", true),
    item("New C/C++ Project", ""),
    [], head("OPEN"),
    item("Open Project / Sketchbook…", "Ctrl+O"),
    item("Import platformio.ini…", ""),
    [], head("TOOLS"),
    item("Boards Manager", "Alt+B"),
    item("Library Manager", "Alt+I"),
    item("Serial Monitor", "Alt+M"),
    item("Serial Plotter", "Alt+L"),
    item("Firmware Memory Inspector", ""),
    item("Theme Picker", ""),
    item("Environment Doctor", ""),
  ];
  const ok = (t) => [seg(" ● ", slot("ui.accent")), seg(t, slot("ui.fg"))];
  const right = [
    [seg(" STATUS", slot("ui.muted"))],
    ok("arduino-cli 1.2.2"),
    ok("Arduino Uno on /dev/ttyACM0"),
    ok("cores: arduino:avr, esp32:esp32"),
    ok("clangd 19.1 · clang-format"),
    ok("update check: up to date"),
    [],
    [seg(" KEYS", slot("ui.muted"))],
    [seg(" Ctrl+1..9 ", slot("ui.accent")), seg(" switch windows", slot("ui.fg"))],
    [seg(" F1        ", slot("ui.accent")), seg(" command palette", slot("ui.fg"))],
    [seg(" Ctrl+R    ", slot("ui.accent")), seg(" verify / compile", slot("ui.fg"))],
    [seg(" Ctrl+U    ", slot("ui.accent")), seg(" upload", slot("ui.fg"))],
    [seg(" Ctrl+Q    ", slot("ui.accent")), seg(" quit", slot("ui.fg"))],
  ];
  const rows = [];
  for (let i = 0; i < h; i++) {
    rows.push([...fit(left[i] || [], L - 1), seg("│", slot("ui.border")), ...(right[i] || [])]);
  }
  return rows;
}

function editorRows(h) {
  const rows = [];
  const cursor = slot("ui.cursor_line_bg").bg;
  for (let i = 0; i < h; i++) {
    const n = i + 1;
    if (n > SKETCH.length) {
      rows.push([seg("    ", {}), seg("~", slot("ui.line_number"))]);
      continue;
    }
    const err = n === ERR_LINE;
    const gutter = err ? seg("✖", slot("diagnostics.error")) : seg(" ", {});
    const num = seg(String(n).padStart(3) + " ", err ? slot("ui.line_number_active") : slot("ui.line_number"));
    let code = highlight(SKETCH[i]);
    if (err) {
      code = code.concat([seg("  ✖ expected ';'", slot("diagnostics.inline_text"))]);
      code = code.map((x) => seg(x.t, mix(x.s, { bg: x.s.bg || cursor })));
      rows.push([gutter, num, ...fit(code, COLS - 5, { bg: cursor })]);
    } else {
      rows.push([gutter, num, ...code]);
    }
  }
  return rows;
}

function serialRows(h) {
  const t = (s) => seg(s, slot("ui.muted"));
  const lines = [
    [t("[    0.012] "), seg("ESP-ROM:esp32s3-20210327", slot("ui.fg"))],
    [t("[    0.418] "), seg("I (412) boot: Loaded app from partition at offset 0x10000", slot("diagnostics.info"))],
    [t("[    0.903] "), seg("sensor ready, addr=0x48", slot("ui.fg"))],
    [t("[    1.154] "), seg("temp:21.4", slot("ui.fg"))],
    [t("[    1.405] "), seg("temp:21.5", slot("ui.fg"))],
    [t("[    1.656] "), seg("W (1650) wifi: retrying connection (2/5)", slot("diagnostics.warning"))],
    [t("[    1.907] "), seg("temp:21.5", slot("ui.fg"))],
    [t("[    2.158] "), seg("E (2152) i2c: bus timeout on read", slot("diagnostics.error"))],
    [t("[    2.409] "), seg("temp:21.6", slot("ui.fg"))],
    [seg("→ status", slot("ui.accent"))],
    [t("[    2.660] "), seg("ok uptime=2s heap=284120", slot("ui.fg"))],
  ];
  const rows = [[seg(" ● /dev/ttyACM0 @ 115200 · NL · time colorize", slot("ui.accent"))]];
  for (let i = 1; i < h - 2; i++) rows.push(lines[i - 1] ? [seg(" ", {}), ...lines[i - 1]] : []);
  rows.push([seg(" > ", slot("ui.accent")), seg("reset", slot("ui.fg")), seg("▏", slot("ui.accent"))]);
  rows.push([seg(" Enter send · ↑/↓ history · F3 baud · F4 line ending · Ctrl+K (dis)connect", slot("ui.muted"))]);
  return rows;
}

const DOTS = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

function plotRows(h) {
  const series = (theme && theme.series) || [];
  const color = (i) => webColor(series[i % Math.max(1, series.length)], TERM_DEFAULT.fg);
  const legend = [seg(" ", {}), seg("━ temp", { fg: color(0) }), seg("   ", {}), seg("━ humidity", { fg: color(1) }),
    seg("   ", {}), seg("━ light", { fg: color(2) })];
  const ph = h - 3;
  const pw = COLS - 8;
  const cells = Array.from({ length: ph }, () => Array.from({ length: pw }, () => ({ bits: 0, s: -1 })));
  const fns = [
    (x) => 0.5 + 0.38 * Math.sin(x / 9 + plotPhase),
    (x) => 0.45 + 0.25 * Math.sin(x / 15 + plotPhase * 0.6 + 1.3),
    (x) => 0.25 + 0.12 * Math.sin(x / 5 + plotPhase * 1.7) + 0.05 * Math.sin(x / 2.3),
  ];
  fns.forEach((f, si) => {
    let prev = null;
    for (let x = 0; x < pw * 2; x++) {
      const y = Math.round((1 - f(x)) * (ph * 4 - 1));
      const ys = prev === null ? [y] : Array.from({ length: Math.abs(y - prev) + 1 }, (_, k) => prev + Math.sign(y - prev) * k);
      for (const yy of ys) {
        const cy = Math.min(ph - 1, Math.max(0, yy >> 2));
        const c = cells[cy][x >> 1];
        c.bits |= DOTS[Math.min(3, Math.max(0, yy & 3))][x & 1];
        c.s = si;
      }
      prev = y;
    }
  });
  const rows = [legend];
  for (let r = 0; r < ph; r++) {
    const label = r === 0 ? " 100 ┤" : r === ph - 1 ? "   0 ┤" : "     │";
    const row = [seg(label, slot("plotter.label"))];
    for (const c of cells[r]) {
      row.push(seg(c.bits ? String.fromCharCode(0x2800 + c.bits) : " ", c.s >= 0 ? { fg: color(c.s) } : {}));
    }
    rows.push(row);
  }
  rows.push([seg(" 500 samples · window 10 s · Space pause · +/- zoom · F3 baud", slot("ui.muted"))]);
  return rows;
}

const WINDOWS = [
  { n: 1, title: "Home", rows: homeRows },
  { n: 2, title: "Blink.ino ✖1", rows: editorRows },
  { n: 3, title: "Serial ttyACM0", rows: serialRows },
  { n: 4, title: "Plot ttyACM0", rows: plotRows },
];

function renderScreen() {
  const pre = document.getElementById("screen");
  if (!pre || !theme) return;
  const baseFg = webColor((theme.slots["ui.fg"] || {}).c, TERM_DEFAULT.fg);
  const baseBg = webColor((theme.slots["ui.bg"] || {}).c, TERM_DEFAULT.bg);
  pre.style.background = baseBg;
  pre.style.color = baseFg;

  const tabs = [];
  for (const w of WINDOWS) {
    const on = w.n === activeWin;
    const st = on ? mix(slot("ui.tab_active_fg"), { bg: slot("ui.tab_active_bg").bg }) : slot("ui.tab_inactive_fg");
    tabs.push(seg(` ${w.n}: ${w.title} `, mix(st, { tab: w.n })));
  }
  const tabFill = (theme.slots["ui.status_bg"] || {}).c;
  const rows = [fit(tabs, COLS, tabFill && tabFill !== "reset" ? { bg: slot("ui.status_bg").bg } : {})];
  const bodyH = ROWS - 2 - (showBanner ? 1 : 0);
  const body = WINDOWS[activeWin - 1].rows(bodyH);
  for (let i = 0; i < bodyH; i++) rows.push(fit(body[i] || [], COLS));
  if (showBanner) {
    const b = mix(slot("diagnostics.banner_error_fg"), { bg: slot("diagnostics.banner_error_bg").bg });
    rows.push(fit([seg(" ✖ ERROR Blink.ino:13:50 expected ';' after expression · Enter jump · F8 next", b)], COLS, b));
  }
  const sb = mix(slot("ui.status_fg"), { bg: slot("ui.status_bg").bg });
  const errs = showBanner ? "✖1 ⚠0" : "✖0 ⚠0";
  const left = " lowlvl-cli │ arduino:avr:uno │ /dev/ttyACM0 │ Ln 13, Col 50";
  rows.push(fit([seg(left, sb), seg(" ".repeat(Math.max(1, COLS - left.length - errs.length - 7)), sb),
    seg(errs, sb), seg(" │ F1 ", sb)], COLS, sb));

  const frag = document.createDocumentFragment();
  rows.forEach((row, i) => {
    for (const x of row) {
      const span = document.createElement("span");
      span.textContent = x.t;
      if (x.s.fg) span.style.color = x.s.fg;
      if (x.s.bg) span.style.background = x.s.bg;
      if (x.s.b) span.style.fontWeight = "700";
      if (x.s.i) span.style.fontStyle = "italic";
      if (x.s.u) span.style.textDecoration = "underline";
      if (x.s.tab) {
        span.className = "tab";
        span.dataset.win = String(x.s.tab);
      }
      frag.append(span);
    }
    if (i < rows.length - 1) frag.append("\n");
  });
  pre.replaceChildren(frag);
}

function switchWindow(n) {
  activeWin = n;
  renderScreen();
  animate();
}

function animate() {
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (animating || reduce || activeWin !== 4) return;
  animating = true;
  let last = 0;
  const step = (now) => {
    if (activeWin !== 4 || document.hidden) {
      animating = false;
      return;
    }
    if (now - last > 66) {
      plotPhase += 0.12;
      renderScreen();
      last = now;
    }
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

async function setupPreview() {
  const select = document.getElementById("theme-select");
  try {
    const res = await fetch("assets/themes.json");
    themes = await res.json();
  } catch (_) {
    themes = [];
  }
  if (!themes.length) {
    document.querySelector(".demo").hidden = true;
    return;
  }
  for (const group of ["built-in", "community"]) {
    const og = document.createElement("optgroup");
    og.label = group === "built-in" ? "Built-in" : "Community (download in-app)";
    themes.forEach((t, i) => {
      if (t.source !== group) return;
      const o = document.createElement("option");
      o.value = String(i);
      o.textContent = t.name;
      og.append(o);
    });
    if (og.children.length) select.append(og);
  }
  const start = Math.max(0, themes.findIndex((t) => t.name === "Lowlvl Dark"));
  select.value = String(start);
  theme = themes[start];
  select.addEventListener("change", () => {
    theme = themes[Number(select.value)];
    renderScreen();
  });
  document.getElementById("banner-toggle").addEventListener("change", (e) => {
    showBanner = e.target.checked;
    renderScreen();
  });
  const term = document.getElementById("term");
  term.addEventListener("keydown", (e) => {
    const n = Number(e.key);
    if (n >= 1 && n <= 4 && !e.metaKey) {
      e.preventDefault();
      switchWindow(n);
    } else if (e.key === "Tab" && e.ctrlKey) {
      e.preventDefault();
      switchWindow((activeWin % 4) + 1);
    }
  });
  term.addEventListener("click", (e) => {
    const n = Number(e.target && e.target.dataset && e.target.dataset.win);
    if (n) switchWindow(n);
    term.focus();
  });
  document.addEventListener("visibilitychange", animate);
  renderScreen();
}

/* ---------- boot ---------- */

(async function main() {
  fillLinks();
  setupTabs();
  setupCopy();
  setupPreview();
  DETECTED = await detectPlatform();
  document.getElementById("dl-target").addEventListener("change", (e) => renderDownload(e.target.value));
  renderDownload(DETECTED.target || "x86_64-unknown-linux-musl");
  showRelease();
})();
