// SPDX-License-Identifier: Apache-2.0
// Guided labs: a wiki lesson opens the playground with
//   ?example=blink&lesson=5-blink&return=wiki/roadmap/level-5/#playground
// The bar above the playground shows the task and the way back. Goals are
// judged by what the running sketch does, never by its text. Progress stays in
// this browser (localStorage "lowlvl_learn_v1").
"use strict";

window.lowlvlLab = (function () {
  const KEY = "lowlvl_learn_v1";
  const LED = 13;

  // Each goal() gets the events of one run and returns true once it is reached.
  // `at` is the sketch's own clock in ms, so the Speed control does not matter.
  const LABS = {
    "5-blink": {
      example: "blink", page: "wiki/roadmap/level-5/",
      title: "Guided Lab · Level 5: Blink",
      mission: "Make the LED blink at least twice as fast: change delay(), then press Upload / Run.",
      goal() {
        let level = null, last = null, quick = 0;
        return ({ type, pin, value, at }) => {
          if (type !== "pin" || pin !== LED || value === level) return false;
          quick = last !== null && at - last <= 260 ? quick + 1 : 0;
          level = value; last = at;
          return quick >= 6;
        };
      },
    },
    "5-button": {
      example: "button", page: "wiki/roadmap/level-5/",
      title: "Guided Lab · Level 5: Button",
      mission: "Run the sketch, then press pin 2 on the virtual board to switch the LED on and off again.",
      goal() {
        let pressed = false, level = 0, changes = 0;
        return ({ type, pin, value }) => {
          if (type === "button" && value) pressed = true;
          if (type !== "pin" || pin !== LED || value === level) return false;
          level = value;
          if (pressed) changes++;
          pressed = false;
          return changes >= 2;
        };
      },
    },
    "5-knob": {
      example: "potentiometer", page: "wiki/roadmap/level-5/",
      title: "Guided Lab · Level 5: Analog input",
      mission: "Run the sketch, open the Serial Plotter (4) and turn the A0 knob from one end to the other.",
      goal() {
        let low = false, high = false;
        return ({ type, value, plotter }) => {
          if (type !== "analog" || !plotter) return false;
          low ||= value < 100;
          high ||= value > 900;
          return low && high;
        };
      },
    },
  };

  const site = new URL("./", location.href);
  const query = new URLSearchParams(location.search);
  const id = Object.hasOwn(LABS, query.get("lesson") || "") ? query.get("lesson") : "";
  const lab = id ? LABS[id] : null;

  // Only a page of this wiki is a valid way back. Anything else in the address
  // is ignored, so a crafted link cannot send a reader to another site.
  function returnTo() {
    const fallback = new URL(lab.page, site);
    try {
      const url = new URL(query.get("return") || lab.page, site);
      const wiki = new URL("wiki/", site);
      return url.origin === wiki.origin && url.pathname.startsWith(wiki.pathname) ? url : fallback;
    } catch (_) { return fallback; }
  }

  function progress() {
    try {
      const saved = JSON.parse(localStorage.getItem(KEY) || "null");
      if (saved && typeof saved === "object" && saved.labs && typeof saved.labs === "object") return saved;
    } catch (_) { /* storage off or unreadable */ }
    return { version: 1, labs: {} };
  }

  const $ = (name) => document.getElementById(name);
  let check = null, done = false;
  function complete() {
    done = true;
    $("lab-done").hidden = false;
    const saved = progress();
    saved.labs[id] ||= new Date().toISOString();
    try { localStorage.setItem(KEY, JSON.stringify(saved)); } catch (_) { /* storage off */ }
  }

  if (lab) {
    $("lab-title").textContent = lab.title;
    $("lab-mission").textContent = lab.mission;
    $("lab-return").href = returnTo().href;
    done = Boolean(progress().labs[id]);
    $("lab-done").hidden = !done;
    $("lab-bar").hidden = false;
  }
  return {
    ids: Object.keys(LABS),
    // The example to open: the lab's own, or the one named in the address.
    example: lab ? lab.example : query.get("example"),
    start(example) { check = lab && !done && example === lab.example ? lab.goal() : null; },
    event(event) { if (check && check(event)) { check = null; complete(); } },
  };
})();
