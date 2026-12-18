// SPDX-License-Identifier: Apache-2.0
// lowlvl-cli website: repository links, the OS-tabbed download card, the
// version pill, copy buttons and live benchmark sizes. Plain JS, no
// dependencies; external strings are inserted as text, never as HTML (CSP).
"use strict";

const FALLBACK_REPO = "manuelrdev/lowlvl-cli";
const REPO_RE = /^[A-Za-z0-9-]{1,39}\/[A-Za-z0-9._-]{1,100}$/;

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
const [OWNER, NAME] = REPO.split("/");
const GH = `https://github.com/${REPO}`;
const SITE = location.hostname.endsWith(".github.io") ? `${location.origin}/${NAME}/` : `https://${OWNER}.github.io/${NAME}/`;
const $ = (id) => document.getElementById(id);

/* Line-break chances after "/" and spaces so long commands wrap at sensible
   points instead of overflowing; copying (textContent) is unaffected. */
function setCommand(el, text) {
  if (!el) return;
  el.textContent = "";
  for (const part of text.split(/(?<=[/ ])/)) el.append(part, document.createElement("wbr"));
}

function fillLinks() {
  for (const a of document.querySelectorAll("[data-repo-link]")) a.href = GH + a.dataset.repoLink;
}

async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch (_) { /* fall through */ }
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.setAttribute("readonly", "");
  ta.className = "skip";
  document.body.append(ta);
  ta.select();
  let ok = false;
  try { ok = document.execCommand("copy"); } catch (_) { ok = false; }
  ta.remove();
  return ok;
}

function setupCopy() {
  document.addEventListener("click", async (e) => {
    const b = e.target.closest("[data-copy]");
    if (!b) return;
    const src = $(b.dataset.copy);
    if (!src) return;
    const ok = await copyText(src.textContent);
    b.textContent = ok ? "Copied!" : "Press Ctrl+C";
    b.classList.toggle("done", ok);
    clearTimeout(b._t);
    b._t = setTimeout(() => { b.textContent = "Copy"; b.classList.remove("done"); }, 1600);
  });
}

function setupNav() {
  const t = document.querySelector(".nav-toggle");
  const ul = $("nav-links");
  if (!t || !ul) return;
  t.addEventListener("click", () => {
    const open = ul.classList.toggle("open");
    t.setAttribute("aria-expanded", String(open));
  });
  ul.addEventListener("click", (e) => { if (e.target.closest("a")) { ul.classList.remove("open"); t.setAttribute("aria-expanded", "false"); } });
}

/* ---------- platform ---------- */

async function detectPlatform() {
  const ua = navigator.userAgent;
  const uad = navigator.userAgentData;
  const platform = (uad && uad.platform) || navigator.platform || "";
  let os = "linux";
  let mobile = false;
  if (/android|iphone|ipad|ipod/i.test(ua)) { mobile = true; os = /android/i.test(ua) ? "linux" : "macos"; }
  else if (/win/i.test(platform) || /windows/i.test(ua)) os = "windows";
  else if (/mac/i.test(platform) || /mac os x/i.test(ua)) os = "macos";
  let arch = /aarch64|arm64/i.test(ua) ? "aarch64" : "x86_64";
  let archKnown = /aarch64|arm64|x86_64|x64|amd64|win64/i.test(ua);
  if (uad && uad.getHighEntropyValues) {
    try {
      const v = await uad.getHighEntropyValues(["architecture"]);
      if (v.architecture) { arch = v.architecture === "arm" ? "aarch64" : "x86_64"; archKnown = true; }
    } catch (_) { /* keep the guess */ }
  }
  // Safari hides the CPU; Apple Silicon is by far the common case now
  if (os === "macos" && !archKnown) arch = "aarch64";
  return { os, arch, archKnown, mobile };
}

/* ---------- release data ---------- */

function fmtSize(n) {
  if (!Number.isFinite(n)) return "";
  return n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`;
}
function safeDownloadUrl(u) {
  try {
    const url = new URL(u);
    return url.protocol === "https:" && url.hostname === "github.com" ? url.href : null;
  } catch (_) { return null; }
}
async function githubJson(path) {
  const key = `lowlvl:${path}`;
  try {
    const c = JSON.parse(sessionStorage.getItem(key) || "null");
    if (c && Date.now() - c.at < 10 * 60 * 1000) return c.data;
  } catch (_) { /* storage off */ }
  const res = await fetch(`https://api.github.com/${path}`, { headers: { Accept: "application/vnd.github+json" } });
  if (!res.ok) throw new Error(res.status === 404 ? "no release published yet" : `GitHub API: HTTP ${res.status}`);
  const data = await res.json();
  try { sessionStorage.setItem(key, JSON.stringify({ at: Date.now(), data })); } catch (_) { /* ignore */ }
  return data;
}

/* ---------- download card ---------- */

const TARGETS = {
  macos: [["aarch64-apple-darwin", "Apple Silicon"], ["x86_64-apple-darwin", "Intel"]],
  windows: [["x86_64-pc-windows-msvc", "x64"]],
  linux: [["x86_64-unknown-linux-musl", "x86_64"], ["aarch64-unknown-linux-musl", "ARM64 (Pi)"]],
};
const OS_NAME = { macos: "macOS", windows: "Windows", linux: "Linux", cargo: "Cargo" };
const WHERE = {
  macos: "Installs into ~/Developer/lowlvl-cli with arduino-cli and the C/C++ tools it needs. Checks every download's SHA-256 (and the minisign signature, if you have minisign).",
  windows: "Installs into C:\\Developer\\lowlvl-cli (asks before creating C:\\Developer) with arduino-cli and a portable GCC + LLVM toolchain. No admin rights.",
  linux: "Installs into ~/Developer/lowlvl-cli (or /Developer) with arduino-cli; asks before using sudo for compilers, the serial group and udev rules.",
  cargo: "Builds from source with Rust 1.89 or newer. You install arduino-cli and a C/C++ toolchain yourself; lowlvl-cli --doctor tells you what's missing.",
};
const state = { os: "linux", target: "x86_64-unknown-linux-musl", detected: null, release: null, error: "" };

function renderDownload() {
  const { os } = state;
  for (const b of document.querySelectorAll(".dl-card .tabs button")) {
    const on = b.dataset.os === os;
    b.setAttribute("aria-selected", String(on));
    b.tabIndex = on ? 0 : -1;
  }
  const d = state.detected;
  const det = $("dl-detected");
  det.textContent = "";
  const strong = document.createElement("strong");
  if (os === "cargo") {
    strong.textContent = "Any platform with Rust";
    det.append("From source: ", strong);
  } else {
    const cpu = (TARGETS[os].find(([t]) => t === state.target) || TARGETS[os][0])[1];
    strong.textContent = `${OS_NAME[os]} · ${cpu}`;
    strong.translate = false; // a product name: keeps one sentence key for every OS
    const isDetected = d && !d.mobile && d.os === os;
    det.append(isDetected ? "Detected " : d && d.mobile ? "For your computer: " : "Selected ", strong);
  }
  const cmd = os === "windows" ? `irm ${SITE}install.ps1 | iex`
    : os === "cargo" ? `cargo install --locked --git ${GH} lowlvl-cli`
    : `curl -fsSL ${SITE}install.sh | sh`;
  setCommand($("dl-cmd"), cmd);
  $("dl-label").textContent = os === "windows" ? "Install with one PowerShell command:" : os === "cargo" ? "Build and install with Cargo:" : "Install with one terminal command:";
  $("dl-where").textContent = WHERE[os];

  // CPU switch for macOS and Linux
  const arch = $("dl-arch");
  const seg = $("dl-arch-seg");
  seg.textContent = "";
  const choices = TARGETS[os] || [];
  arch.hidden = choices.length < 2;
  for (const [t, label] of choices) {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("role", "radio");
    b.setAttribute("aria-checked", String(t === state.target));
    b.textContent = label;
    b.addEventListener("click", () => { state.target = t; renderDownload(); });
    seg.append(b);
  }

  const primary = $("dl-primary");
  const note = $("dl-note");
  const sha = $("dl-sha");
  note.textContent = "";
  sha.hidden = true;
  if (os === "cargo") {
    primary.href = GH;
    primary.textContent = "Source on GitHub";
    note.textContent = "Needs a C toolchain for the TLS library on Windows (Visual Studio Build Tools).";
    return;
  }
  const rel = state.release;
  const asset = rel && rel.assets.find((a) => a.target === state.target);
  if (asset) {
    primary.href = asset.url;
    primary.textContent = `Download ${asset.name.endsWith(".zip") ? ".zip" : ".tar.gz"} (${fmtSize(asset.size)})`;
    note.textContent = `${asset.name} · v${rel.version}`;
    if (asset.digest) {
      sha.hidden = false;
      $("dl-sha-v").textContent = asset.digest;
      sha.dataset.full = asset.digest;
      sha.setAttribute("aria-label", `SHA-256 ${asset.digest}. Click to copy.`);
    }
  } else {
    primary.href = `${GH}/releases/latest`;
    primary.textContent = "Download";
    note.textContent = rel ? `No ${OS_NAME[os]} build for this CPU in v${rel.version}; see all releases.` : state.error || "Loading the latest release…";
  }
}

function setupDownload() {
  const tabs = [...document.querySelectorAll(".dl-card .tabs button")];
  for (const b of tabs) {
    b.addEventListener("click", () => {
      state.os = b.dataset.os;
      if (TARGETS[state.os]) {
        const pref = state.detected && `${state.detected.arch}`;
        state.target = (TARGETS[state.os].find(([t]) => pref && t.startsWith(pref)) || TARGETS[state.os][0])[0];
      }
      renderDownload();
    });
    b.addEventListener("keydown", (e) => {
      const i = tabs.indexOf(b);
      const j = e.key === "ArrowRight" ? (i + 1) % tabs.length : e.key === "ArrowLeft" ? (i + tabs.length - 1) % tabs.length : -1;
      if (j >= 0) { e.preventDefault(); tabs[j].focus(); tabs[j].click(); }
    });
  }
  $("dl-sha").addEventListener("click", async () => {
    const s = $("dl-sha");
    const ok = await copyText(s.dataset.full || "");
    $("dl-sha-c").textContent = ok ? "Copied!" : "copy failed";
    s.classList.toggle("done", ok);
    clearTimeout(s._t);
    s._t = setTimeout(() => { $("dl-sha-c").textContent = "copy"; s.classList.remove("done"); }, 1600);
  });
}

async function loadRelease() {
  let rel;
  try {
    rel = await githubJson(`repos/${REPO}/releases/latest`);
  } catch (e) {
    state.error = `Couldn't load release data (${e.message}). The install command still works.`;
    $("version-text").textContent = "Releases on GitHub";
    renderDownload();
    return null;
  }
  const version = String(rel.tag_name || "").replace(/^v/, "");
  const date = rel.published_at ? new Date(rel.published_at).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" }) : "";
  $("version-text").textContent = `v${version}${date ? ` · ${date}` : ""}`;
  const assets = [];
  let sums = null;
  for (const a of rel.assets || []) {
    const url = safeDownloadUrl(a.browser_download_url);
    if (!url) continue;
    if (a.name === "checksums.txt") sums = url;
    const target = Object.values(TARGETS).flat().map(([t]) => t)
      .find((t) => a.name === `lowlvl-cli-${version}-${t}.tar.gz` || a.name === `lowlvl-cli-${version}-${t}.zip`);
    if (!target) continue;
    const digest = typeof a.digest === "string" && /^sha256:[0-9a-f]{64}$/.test(a.digest) ? a.digest.slice(7) : "";
    assets.push({ target, url, name: a.name, size: a.size, digest });
  }
  if (sums) $("foot-sums").href = sums;
  state.release = { version, assets };
  renderDownload();
  return state.release;
}

/* ---------- benchmarks ---------- */

async function loadBench(ours) {
  const mine = ours && ours.assets.find((a) => a.target === "aarch64-apple-darwin");
  let ide = null;
  let ideVersion = "";
  try {
    const rel = await githubJson("repos/arduino/arduino-ide/releases/latest");
    ideVersion = String(rel.tag_name || "");
    ide = (rel.assets || []).find((a) => /_macOS_arm64\.dmg$/.test(a.name));
  } catch (_) { /* keep the static numbers in the page */ }
  const a = mine ? mine.size : 3.8 * 1048576;
  const b = ide ? ide.size : 189.1 * 1048576;
  $("b-ours-v").textContent = fmtSize(a);
  $("b-ide-v").textContent = fmtSize(b);
  const max = Math.max(a, b);
  // CSSOM writes are allowed by the CSP (inline style attributes are not)
  requestAnimationFrame(() => {
    $("b-ours").style.setProperty("--w", `${Math.max(1, (a / max) * 100)}%`);
    $("b-ide").style.setProperty("--w", `${(b / max) * 100}%`);
  });
  if (ide && mine) {
    const src = $("bench-src");
    src.textContent = "";
    src.append(`Sources: ${mine.name} (v${ours.version}) and ${ide.name} (Arduino IDE ${ideVersion}), as listed by GitHub today. That's ${Math.round(b / a)}× smaller.`);
  }
}

/* ---------- boot ---------- */

(async function main() {
  fillLinks();
  setupCopy();
  setupNav();
  setupDownload();
  state.detected = await detectPlatform();
  state.os = state.detected.os;
  state.target = (TARGETS[state.os].find(([t]) => t.startsWith(state.detected.arch)) || TARGETS[state.os][0])[0];
  renderDownload();
  const rel = await loadRelease();
  const io = "IntersectionObserver" in window ? new IntersectionObserver((es) => {
    if (es.some((x) => x.isIntersecting)) { io.disconnect(); loadBench(rel); }
  }) : null;
  if (io) io.observe($("benchmarks")); else loadBench(rel);
})();
