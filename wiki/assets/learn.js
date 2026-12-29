/* SPDX-License-Identifier: Apache-2.0 */
/* Guided Learning: progress, checklists, quizzes and the preferred way to work.
   Everything stays in this browser (localStorage). The playground's labs
   (assets/labs.js) store their results under the same key. */
"use strict";

(function () {
  const KEY = "lowlvl_learn_v1", MODE = "lowlvl_learn_mode";
  const $ = (id) => document.getElementById(id);
  const all = (query) => [...document.querySelectorAll(query)];
  const plain = (x) => (x && typeof x === "object" && !Array.isArray(x) ? x : {});
  const read = (key) => { try { return localStorage.getItem(key); } catch (_) { return null; } };
  const write = (key, value) => {
    try { value === null ? localStorage.removeItem(key) : localStorage.setItem(key, value); } catch (_) { /* storage off */ }
  };
  // Lessons in course order, from the sidebar that every wiki page has.
  const lessons = all(".sidebar a[data-lesson]");
  const ids = lessons.map((a) => a.dataset.lesson);
  if (!ids.length) return;

  // Keeps only what this page understands, so a damaged entry cannot break it.
  function clean(raw) {
    const from = plain(raw), out = { ...from, version: 1, labs: {}, lessons: {}, checks: {} };
    for (const [id, at] of Object.entries(plain(from.labs))) {
      if (/^[\w-]{1,40}$/.test(id) && typeof at === "string") out.labs[id] = at.slice(0, 30);
    }
    for (const id of ids) {
      const at = plain(from.lessons)[id], checks = plain(from.checks)[id];
      if (typeof at === "string") out.lessons[id] = at.slice(0, 30);
      if (Array.isArray(checks)) out.checks[id] = [...new Set(checks)].filter((n) => Number.isInteger(n) && n >= 0 && n < 100);
    }
    return out;
  }
  function load() { try { return clean(JSON.parse(read(KEY))); } catch (_) { return clean(null); } }
  const save = (state) => write(KEY, JSON.stringify(state));

  const page = document.querySelector("[data-lesson-page]");
  const id = page && page.dataset.lessonPage;

  function show() {
    const state = load(), done = ids.filter((x) => state.lessons[x]).length;
    for (const a of all("a[data-lesson]")) {
      const tick = a.querySelector(".tick");
      if (tick) tick.hidden = !state.lessons[a.dataset.lesson];
    }
    for (const box of all(".side-progress, .resume")) {
      box.querySelector("progress").value = done;
      box.querySelector("[data-done]").textContent = done;
    }
    for (const card of all(".module-card")) {
      const n = [...card.querySelectorAll("a[data-lesson]")].filter((a) => state.lessons[a.dataset.lesson]).length;
      card.querySelector("progress").value = n;
      card.querySelector("[data-done]").textContent = n;
    }
    const resume = $("learn-resume");
    if (resume) {
      const next = lessons.find((a) => !state.lessons[a.dataset.lesson]);
      $("learn-start").hidden = done > 0;
      resume.hidden = !done || !next;
      $("learn-finished").hidden = Boolean(next);
      if (next) {
        resume.href = next.href;
        resume.querySelector("span").textContent = next.querySelector(".num").textContent;
      }
    }
    if (page) {
      const complete = Boolean(state.lessons[id]);
      page.querySelector(".lesson-done").hidden = complete;
      page.querySelector(".lesson-next").hidden = !complete;
      page.querySelector(".lesson-undo").hidden = !complete;
      for (const box of page.querySelectorAll("[data-check]")) {
        box.checked = (state.checks[id] || []).includes(Number(box.dataset.check));
      }
    }
  }
  function mark(complete) {
    const state = load();
    if (complete) state.lessons[id] ||= new Date().toISOString();
    else delete state.lessons[id];
    save(state);
    show();
  }

  if (page) {
    // A link: it marks the lesson, then the browser follows it as usual.
    page.querySelector(".lesson-done").addEventListener("click", () => mark(true));
    page.querySelector(".lesson-undo").addEventListener("click", () => {
      mark(false);
      page.querySelector(".lesson-done").focus();
    });
    page.addEventListener("change", (e) => {
      if (e.target.matches("[data-check]")) {
        const state = load();
        state.checks[id] = [...page.querySelectorAll("[data-check]:checked")].map((box) => Number(box.dataset.check));
        save(state);
      } else if (e.target.closest(".quiz")) {
        for (const why of e.target.closest(".quiz").querySelectorAll(".why")) {
          why.hidden = why !== e.target.closest("label").nextElementSibling;
        }
      }
    });
  }

  /* ---------- how the learner works: browser, simulator or board ---------- */
  const radios = all('[name="learn-mode"]');
  const showMode = () => { for (const r of radios) r.checked = r.value === read(MODE); };
  for (const r of radios) {
    r.addEventListener("change", () => {
      write(MODE, r.value);
      window.dispatchEvent(new CustomEvent("lowlvl:mode", { detail: r.value })); // wiki.js switches the tabs
    });
  }
  window.addEventListener("lowlvl:mode", (e) => { for (const r of radios) r.checked = r.value === e.detail; });

  /* ---------- export, import, reset ---------- */
  if ($("learn-export")) {
    const say = (name) => { for (const s of all("#learn-status [data-say]")) s.hidden = s.dataset.say !== name; };
    $("learn-export").addEventListener("click", () => {
      const a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([JSON.stringify(load(), null, 2)], { type: "application/json" }));
      a.download = "lowlvl-learn-progress.json";
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
      say("");
    });
    $("learn-import").addEventListener("click", () => $("learn-file").click());
    $("learn-file").addEventListener("change", async () => {
      const file = $("learn-file").files[0];
      $("learn-file").value = "";
      if (!file) return;
      let raw = null;
      try { if (file.size < 1e6) raw = JSON.parse(await file.text()); } catch (_) { /* not JSON */ }
      if (plain(raw).version !== 1 || !(raw.lessons || raw.labs)) { say("bad"); return; }
      // Adds to what is here: importing never removes progress.
      const now = load(), more = clean(raw);
      for (const part of ["labs", "lessons"]) now[part] = { ...more[part], ...now[part] };
      for (const x of ids) {
        const checks = [...new Set([...(now.checks[x] || []), ...(more.checks[x] || [])])];
        if (checks.length) now.checks[x] = checks;
      }
      save(now);
      show();
      say("imported");
    });
    const ask = (open) => { $("learn-confirm").hidden = !open; $("learn-reset").hidden = open; say(""); };
    $("learn-reset").addEventListener("click", () => { ask(true); $("learn-reset-no").focus(); });
    $("learn-reset-no").addEventListener("click", () => { ask(false); $("learn-reset").focus(); });
    $("learn-reset-yes").addEventListener("click", () => {
      write(KEY, null);
      show();
      ask(false);
      say("reset");
      $("learn-reset").focus();
    });
  }

  show();
  showMode();
  window.addEventListener("storage", (e) => { if (e.key === KEY || e.key === null) show(); });
  window.addEventListener("pageshow", (e) => { if (e.persisted) show(); });
})();
