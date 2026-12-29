// SPDX-License-Identifier: Apache-2.0
// lowlvl-cli website: repository links, the OS-tabbed download card, the
// version pill, copy buttons and live benchmark sizes. Plain JS, no
// dependencies; external strings are inserted as text, never as HTML (CSP).
"use strict";

const REPO = "manuelrdev/lowlvl-cli";
const GH = `https://github.com/${REPO}`;
const SITE = new URL("./", location.href).href;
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

/* Shared with the wiki: wiki/assets/theme.js applies the saved choice before
   first paint, under the same storage key. */
function setupTheme() {
  const select = $("theme-select");
  select.value = document.documentElement.getAttribute("data-theme");
  select.addEventListener("change", () => {
    try { localStorage.setItem("lowlvl-wiki-theme", select.value); } catch (_) { /* storage off */ }
    document.documentElement.setAttribute("data-theme", select.value);
  });
}

/* A link to the collapsed download help also opens it. */
function setupVerify() {
  const open = () => { if (location.hash === "#verify-downloads") $("verify-downloads").open = true; };
  addEventListener("hashchange", open);
  $("dl-wintip").addEventListener("click", () => { $("verify-downloads").open = true; });
  open();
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
  return (n / 1e6).toFixed(2) + " MB";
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
const state = { os: "linux", target: "x86_64-unknown-linux-musl", detected: null, release: null };

function renderDownload() {
  const { os } = state;
  paintBench();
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
    const isDetected = d && !d.mobile && d.os === os && state.target.startsWith(d.arch);
    det.append(isDetected ? "Detected " : d && d.mobile ? "For your computer: " : "Selected ", strong);
  }
  const cmd = os === "windows" ? `irm ${SITE}install.ps1 | iex`
    : os === "cargo" ? `cargo install --locked --git ${GH} lowlvl-cli`
    : `curl -fsSL ${SITE}install.sh | sh`;
  setCommand($("dl-cmd"), cmd);
  $("dl-label").textContent = os === "windows" ? "Install with one PowerShell command:" : os === "cargo" ? "Build and install with Cargo:" : "Install with one terminal command:";
  $("dl-where").textContent = WHERE[os];
  $("dl-wintip").hidden = os !== "windows";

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
    note.textContent = "Releases on GitHub";
  }
}

function setupDownload() {
  const tabs = [...document.querySelectorAll(".dl-card .tabs button")];
  for (const b of tabs) {
    b.addEventListener("click", () => {
      state.os = b.dataset.os;
      if (TARGETS[state.os]) {
        const pref = state.detected?.os === state.os && `${state.detected.arch}`;
        state.target = (TARGETS[state.os].find(([t]) => pref && t.startsWith(pref)) || TARGETS[state.os][0])[0];
      }
      renderDownload();
      if (TARGETS[state.os]) sweepBench();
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

let catalog = {};
// Cargo preserves the last native target, including a manual CPU choice.
function paintBench() {
  const os = Object.keys(TARGETS).find(o => TARGETS[o].some(([t]) => t === state.target));
  const arch = state.target.startsWith("aarch64") ? "arm64" : "x64";
  $("benchmarks").dataset.os = os;
  // Until the catalog loads, keep the labelled Mac values already in the page.
  if (!catalog.measurements) return;
  const key = os + "-" + arch;
  const platform = OS_NAME[os] + " · " + arch;
  const log = catalog.measurements?.[key];
  const asset = catalog.releases?.[key];
  const t = window.lowlvlI18n.label;
  const pending = t("Pending local run");
  const metric = (data, unit) => data ? data.median.toFixed(2) + unit : log ? "—" : pending;
  $("stat-frame").textContent = metric(log?.first_frame_ms, " ms");
  $("stat-ram").textContent = metric(log?.ram_monitor_open_mb, " MB");
  const binary = asset?.binary_bytes || log?.binary_bytes;
  $("stat-binary").textContent = binary ? fmtSize(binary) : pending;
  $("stat-download").textContent = asset ? fmtSize(asset.size) : log?.download_bytes ? fmtSize(log.download_bytes) : "—";
  const script = "scripts/bench-" + os + (os === "windows" ? ".ps1" : ".sh");
  $("hardware").textContent = [platform, log ? [
    t("Measured on the maintainer’s hardware"), log.os_version !== "Unknown" && log.os_version,
    log.cpu_model !== "Unknown" && log.cpu_model,
    log.gpu_model !== "Unknown" && log.gpu_model !== log.cpu_model && log.gpu_model,
    log.ram_total_gb && log.ram_total_gb.toFixed(2) + " GiB",
    "release v" + log.lowlvl_version, log.measured_date_utc + " UTC"
  ].filter(Boolean).join(" · ") : pending + " · " + script].join(" · ");
  document.querySelectorAll("[data-platform]").forEach(b =>
    b.setAttribute("aria-pressed", String(b.dataset.platform === os)));
  $("bench-title").textContent = t("Download size for {os}").replace("{os}", platform);
  const [suffix, y] = catalog.arduino?.[os] || [];
  const x = asset?.size || log?.download_bytes;
  $("bench-src").textContent = [asset?.name || pending,
    suffix && "arduino-ide_" + catalog.arduino_version + "_" + suffix].filter(Boolean).join(" / ");
  $("bench-factor").textContent = x && y ? t("About {n}× smaller").replace("{n}", Math.round(y / x)) : "";
  // Keep both archives on the same linear byte scale across all targets.
  const maxBytes = Math.max(1, ...Object.values(catalog.arduino || {}).map(pair => pair[1]),
    ...Object.values(catalog.releases || {}).map(asset => asset.size));
  for (const [id, size] of [["b-ours",x],["b-ide",y]]) {
    $(id+"-v").textContent = size ? fmtSize(size) : "–";
    $(id).style.setProperty("--w", (size ? size / maxBytes * 100 : 0) + "%");
  }
}

function sweepBench() {
  for (const track of document.querySelectorAll(".bars .track")) {
    track.classList.remove("sweep");
    void track.offsetWidth;
    track.classList.add("sweep");
  }
}

async function setupBench() {
  document.querySelectorAll("[data-platform]").forEach(b => b.addEventListener("click", () => {
    // Compare the published desktop targets even on Intel Macs and ARM Linux.
    state.os = b.dataset.platform;
    state.target = TARGETS[state.os][0][0];
    renderDownload();
    sweepBench();
  }));
  if ("IntersectionObserver" in window) {
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) sweepBench();
    });
    observer.observe($("bench-track"));
  } else {
    sweepBench();
  }
  document.addEventListener("lowlvl:languagechange", paintBench);
  try {
    const response = await fetch("assets/benchmarks.json");
    if (!response.ok) return;
    catalog = await response.json();
    const assets = Object.values(catalog.releases).map(a => ({
      ...a, url: GH + "/releases/download/v" + a.version + "/" + a.name
    }));
    if (assets.length) {
      const version = assets[0].version;
      state.release = {version, assets};
      $("version-text").textContent = "v" + version;
      $("foot-sums").href = GH + "/releases/download/v" + version + "/checksums.txt";
    }
    renderDownload();
  } catch (_) { /* Direct release links still work offline or without metadata. */ }
}

/* ---------- screenshot lightbox ---------- */

function setupLightbox() {
  const box = $("lightbox");
  if (!box || typeof box.showModal !== "function") return;
  for (const shot of document.querySelectorAll(".showcase .shot")) {
    shot.addEventListener("click", () => {
      const small = shot.querySelector("img");
      // Made on demand: an image without a source never sits in the page.
      const img = document.createElement("img");
      img.src = shot.dataset.full;
      img.alt = small ? small.alt : "";
      box.append(img);
      box.showModal();
    });
  }
  // Click anywhere (picture, backdrop or ×) or press Esc to close.
  box.addEventListener("click", () => box.close());
  box.addEventListener("close", () => box.querySelectorAll("img").forEach((img) => img.remove()));
}

/* ---------- boot ---------- */

(async function main() {
  fillLinks();
  setupTheme();
  setupVerify();
  setupCopy();
  setupNav();
  setupDownload();
  setupLightbox();
  state.detected = await detectPlatform();
  state.os = state.detected.os;
  state.target = (TARGETS[state.os].find(([t]) => t.startsWith(state.detected.arch)) || TARGETS[state.os][0])[0];
  renderDownload();
  setupBench();
})();
