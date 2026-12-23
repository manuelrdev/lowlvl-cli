/* SPDX-License-Identifier: Apache-2.0 */
/* lowlvl-cli wiki: search (Ctrl/⌘ K), color theme, sidebar, "On this page",
   copy buttons and tabs. Page text is never inserted as HTML. */
"use strict";

(function () {
  const $ = (id) => document.getElementById(id);
  const root = (document.querySelector('meta[name="wiki-root"]') || {}).content || "./";
  const site = new URL("../", new URL(root, location.href)).href;
  for (const el of document.querySelectorAll("code")) {
    if (el.textContent.includes("$SITE/")) el.textContent = el.textContent.replaceAll("$SITE/", () => site);
  }
  const isMac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
  for (const k of document.querySelectorAll("#search-key, .home-search .k")) k.textContent = isMac ? "⌘ K" : "Ctrl K";

  /* ---------- color theme: auto → light → dark ---------- */
  const themeSelect = $("theme-select");
  const ORDER = ["auto", "light", "dark"];
  function showTheme(t) {
    document.documentElement.setAttribute("data-theme", t);
    if (themeSelect) themeSelect.value = t;
  }
  showTheme(document.documentElement.getAttribute("data-theme") || "auto");
  if (themeSelect) themeSelect.addEventListener("change", () => {
    const next = ORDER.includes(themeSelect.value) ? themeSelect.value : "auto";
    try { localStorage.setItem("lowlvl-wiki-theme", next); } catch (_) { /* storage off */ }
    showTheme(next);
  });

  /* ---------- sidebar (mobile drawer) ---------- */
  const side = $("sidebar");
  const toggle = document.querySelector(".side-toggle");
  if (toggle && side) {
    const set = (open) => { side.classList.toggle("open", open); toggle.setAttribute("aria-expanded", String(open)); };
    toggle.addEventListener("click", (e) => { e.stopPropagation(); set(!side.classList.contains("open")); });
    document.addEventListener("click", (e) => { if (side.classList.contains("open") && !side.contains(e.target)) set(false); });
    document.addEventListener("keydown", (e) => { if (e.key === "Escape") set(false); });
    const act = side.querySelector("a.active");
    if (act) side.scrollTop = Math.max(0, act.offsetTop - side.clientHeight / 2);
  }

  /* ---------- copy buttons ---------- */
  async function copy(text) {
    try { await navigator.clipboard.writeText(text); return true; } catch (_) {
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
  }
  document.addEventListener("click", async (e) => {
    const b = e.target.closest(".copy");
    if (!b) return;
    const pre = b.closest(".code").querySelector("pre");
    const ok = await copy(pre.textContent.replace(/\n$/, ""));
    b.textContent = ok ? "Copied!" : "Press Ctrl+C";
    b.classList.toggle("done", ok);
    clearTimeout(b._t);
    b._t = setTimeout(() => { b.textContent = "Copy"; b.classList.remove("done"); }, 1600);
  });

  /* ---------- tabs (remembered, and OS tabs follow your OS) ---------- */
  const ua = navigator.userAgent;
  const os = /Windows/.test(ua) ? "windows" : /Mac/.test(ua) ? "macos" : /Linux|X11|CrOS/.test(ua) ? "linux" : "";
  // Lesson tabs (browser, simulator, board) remember their choice on their own.
  const storeOf = (tabs) => tabs.dataset.store || "lowlvl-wiki-tab";
  const stored = (key) => { try { return localStorage.getItem(key) || ""; } catch (_) { return ""; } };
  function selectTab(tabs, key) {
    const btn = tabs.querySelector(`[role="tab"][data-tab="${CSS.escape(key)}"]`);
    if (!btn) return false;
    for (const b of tabs.querySelectorAll('[role="tab"]')) {
      const on = b === btn;
      b.setAttribute("aria-selected", String(on));
      b.tabIndex = on ? 0 : -1;
      $(b.getAttribute("aria-controls")).hidden = !on;
    }
    return true;
  }
  const allTabs = [...document.querySelectorAll(".tabs")];
  for (const tabs of allTabs) {
    const keys = [...tabs.querySelectorAll('[role="tab"]')].map((b) => b.dataset.tab);
    const pick = [stored(storeOf(tabs)), os].find((k) => k && keys.some((x) => x === k || x.startsWith(k)));
    if (pick) selectTab(tabs, keys.find((x) => x === pick || x.startsWith(pick)));
    tabs.querySelector(".tab-list").addEventListener("click", (e) => {
      const b = e.target.closest('[role="tab"]');
      if (!b) return;
      const key = b.dataset.tab;
      // switch every tab group on the page that has the same choice
      for (const t of allTabs) if (storeOf(t) === storeOf(tabs)) selectTab(t, key);
      try { localStorage.setItem(storeOf(tabs), key); } catch (_) { /* storage off */ }
      if (tabs.dataset.store) window.dispatchEvent(new CustomEvent("lowlvl:mode", { detail: key }));
      b.focus();
    });
    tabs.querySelector(".tab-list").addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      const bs = [...tabs.querySelectorAll('[role="tab"]')];
      const i = bs.indexOf(document.activeElement);
      if (i < 0) return;
      e.preventDefault();
      bs[(i + (e.key === "ArrowRight" ? 1 : bs.length - 1)) % bs.length].click();
    });
  }

  window.addEventListener("lowlvl:mode", (e) => {
    for (const t of allTabs) if (t.dataset.store) selectTab(t, e.detail);
  });

  /* ---------- "On this page" follows the scroll ---------- */
  const tocLinks = [...document.querySelectorAll(".toc a")];
  if (tocLinks.length && "IntersectionObserver" in window) {
    const heads = tocLinks.map((a) => document.getElementById(decodeURIComponent(a.hash.slice(1)))).filter(Boolean);
    const visible = new Set();
    const mark = () => {
      let cur = heads.find((h) => visible.has(h));
      if (!cur) {
        // between headings: the last one above the viewport
        for (const h of heads) if (h.getBoundingClientRect().top < 120) cur = h;
      }
      if (window.innerHeight + window.scrollY >= document.body.scrollHeight - 4) cur = heads[heads.length - 1];
      for (const a of tocLinks) a.classList.toggle("active", cur && a.hash === `#${cur.id}`);
    };
    const io = new IntersectionObserver((es) => {
      for (const e of es) (e.isIntersecting ? visible.add(e.target) : visible.delete(e.target));
      mark();
    }, { rootMargin: "-60px 0px -65% 0px" });
    heads.forEach((h) => io.observe(h));
    window.addEventListener("scroll", () => { if (!visible.size) mark(); }, { passive: true });
    mark();
  }

  /* ---------- search ---------- */
  const modal = $("search-modal");
  const input = $("search-q");
  const list = $("search-results");
  let index = null;
  let results = [];
  let sel = 0;
  let kind = ""; // the chosen filter: "" (all), lesson, reference, howto (with support)
  const kinds = [...document.querySelectorAll(".search-kinds button")];
  let lastFocus = null;

  async function loadIndex() {
    if (index) return index;
    try {
      const r = await fetch(`${root}search-index.json`);
      index = (await r.json()).map((e) => ({ ...e, lp: e.p.toLowerCase(), ls: e.s.toLowerCase(), lx: e.x.toLowerCase() }));
    } catch (_) { index = []; }
    return index;
  }
  function open() {
    lastFocus = document.activeElement;
    modal.hidden = false;
    document.body.style.overflow = "hidden";
    input.focus();
    input.select();
    loadIndex().then(run);
  }
  function close() {
    modal.hidden = true;
    document.body.style.overflow = "";
    if (lastFocus && lastFocus.focus) lastFocus.focus();
  }
  function score(e, terms) {
    let s = 0;
    for (const t of terms) {
      let w = 0;
      if (e.lp.includes(t)) w += e.lp.startsWith(t) ? 14 : 10;
      if (e.ls.includes(t)) w += e.ls.startsWith(t) ? 9 : 7;
      if (e.lx.includes(t)) w += 2 + Math.min(3, e.lx.split(t).length - 2);
      if (!w) return 0;
      s += w;
    }
    if (!e.s) s += 1;
    return s;
  }
  function highlight(el, text, terms) {
    const lower = text.toLowerCase();
    let i = 0;
    while (i < text.length) {
      let best = -1, len = 0;
      for (const t of terms) {
        const k = lower.indexOf(t, i);
        if (k >= 0 && (best < 0 || k < best)) { best = k; len = t.length; }
      }
      if (best < 0) { el.append(text.slice(i)); break; }
      el.append(text.slice(i, best));
      const m = document.createElement("mark");
      m.textContent = text.slice(best, best + len);
      el.append(m);
      i = best + len;
    }
  }
  function snippet(text, terms) {
    const lower = text.toLowerCase();
    let at = -1;
    for (const t of terms) { const k = lower.indexOf(t); if (k >= 0 && (at < 0 || k < at)) at = k; }
    if (at < 0) return text.slice(0, 140);
    const start = Math.max(0, at - 40);
    return (start ? "…" : "") + text.slice(start, start + 150);
  }
  function run() {
    const q = input.value.trim().toLowerCase();
    const terms = q.split(/\s+/).filter(Boolean);
    list.textContent = "";
    if (!index) return;
    const pages = index.filter((e) => !kind || e.t === kind || (kind === "howto" && e.t === "support"));
    if (!terms.length) {
      const seen = new Set();
      results = pages.filter((e) => !e.s && !seen.has(e.u) && seen.add(e.u)).slice(0, 16);
    } else {
      const seen = new Set();
      results = pages.map((e) => ({ e, s: score(e, terms) })).filter((r) => r.s > 0)
        .sort((a, b) => b.s - a.s).map((r) => r.e).filter((e) => !seen.has(e.u) && seen.add(e.u)).slice(0, 12);
    }
    sel = 0;
    if (!results.length) {
      const li = document.createElement("li");
      li.className = "empty";
      li.textContent = `No results for “${input.value.trim()}”`;
      list.append(li);
      return;
    }
    results.forEach((e, i) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.id = `sr-${i}`;
      const a = document.createElement("a");
      a.href = root + e.u;
      const path = document.createElement("span");
      path.className = "r-path";
      path.textContent = e.s ? `${e.g} › ${e.p}` : e.g;
      const title = document.createElement("span");
      title.className = "r-title";
      highlight(title, e.s || e.p, terms);
      const text = document.createElement("span");
      text.className = "r-text";
      highlight(text, snippet(e.x, terms), terms);
      const tag = document.createElement("span");
      tag.className = "r-kind";
      tag.textContent = document.querySelector(`#kind-names [data-name="${e.t}"]`).textContent;
      a.append(tag, path, title, text);
      a.addEventListener("click", () => { if (a.pathname === location.pathname) close(); });
      li.append(a);
      list.append(li);
    });
    mark();
  }
  function mark() {
    [...list.children].forEach((li, i) => li.setAttribute("aria-selected", String(i === sel)));
    const cur = list.children[sel];
    if (cur) { cur.scrollIntoView({ block: "nearest" }); input.setAttribute("aria-activedescendant", cur.id || ""); }
  }
  if (modal) {
    for (const b of document.querySelectorAll("#search-open, [data-open-search]")) b.addEventListener("click", open);
    modal.addEventListener("click", (e) => { if (e.target === modal) close(); });
    input.addEventListener("input", run);
    for (const b of kinds) b.addEventListener("click", () => {
      kind = b.dataset.kind;
      for (const x of kinds) x.setAttribute("aria-pressed", String(x === b));
      run();
    });
    // Tab stays in the dialog: the search field, then the filters.
    modal.addEventListener("keydown", (e) => {
      if (e.key !== "Tab") return;
      e.preventDefault();
      const stops = [input, ...kinds], at = stops.indexOf(document.activeElement);
      stops[(at + (e.shiftKey ? stops.length - 1 : 1)) % stops.length].focus();
    });
    input.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(results.length - 1, sel + 1); mark(); }
      else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(0, sel - 1); mark(); }
      else if (e.key === "Enter") {
        e.preventDefault();
        const a = list.children[sel] && list.children[sel].querySelector("a");
        if (a) a.click();
      }
    });
    document.addEventListener("keydown", (e) => {
      const k = e.key.toLowerCase();
      if ((e.metaKey || e.ctrlKey) && k === "k") { e.preventDefault(); modal.hidden ? open() : close(); }
      else if (k === "/" && modal.hidden && !/input|textarea|select/i.test(document.activeElement.tagName)) { e.preventDefault(); open(); }
      else if (e.key === "Escape" && !modal.hidden) { e.preventDefault(); close(); }
    });
  }
})();
