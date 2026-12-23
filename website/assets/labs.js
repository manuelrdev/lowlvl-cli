// SPDX-License-Identifier: Apache-2.0
// Guided labs: a wiki lesson opens the playground with
//   ?example=blink&lesson=1-1-blink&return=wiki/learn/1-1-blink/#playground
// The bar above the playground shows the task and the way back. Goals are
// judged by what the running sketch does, never by its text. Progress stays in
// this browser (localStorage "lowlvl_learn_v1").
"use strict";

window.lowlvlLab = (function () {
  const KEY = "lowlvl_learn_v1";
  const LED = 13;

  // The LED switches at least twice as fast as in the Blink example.
  const fasterBlink = () => {
    let level = null, last = null, quick = 0;
    return ({ type, pin, value, at }) => {
      if (type !== "pin" || pin !== LED || value === level) return false;
      quick = last !== null && at - last <= 260 ? quick + 1 : 0;
      level = value; last = at;
      return quick >= 6;
    };
  };
  // The button on pin 2 switches the LED on and off.
  const buttonToggles = () => {
    let pressed = false, level = 0, changes = 0;
    return ({ type, pin, value }) => {
      if (type === "button" && value) pressed = true;
      if (type !== "pin" || pin !== LED || value === level) return false;
      level = value;
      if (pressed) changes++;
      pressed = false;
      return changes >= 2;
    };
  };
  // The A0 knob goes from one end to the other.
  const knobSweep = (needsPlotter) => () => {
    let low = false, high = false;
    return ({ type, value, plotter }) => {
      if (type !== "analog" || (needsPlotter && !plotter)) return false;
      low ||= value < 100;
      high ||= value > 900;
      return low && high;
    };
  };
  // Dark until pin 2 is pressed, then three short, three long, three short.
  const sosAfterPress = () => {
    let pressed = false, early = false, since = null;
    const pulses = [];
    return ({ type, pin, value, at }) => {
      if (type === "button" && value) pressed = true;
      if (type !== "pin" || pin !== LED) return false;
      if (value) { early ||= !pressed; since ??= at; return false; }
      if (since === null) return false;
      pulses.push(at - since);
      since = null;
      if (early || pulses.length < 9) return false;
      const last = pulses.slice(-9), unit = Math.min(...last);
      return last.every((ms, i) => (i > 2 && i < 6 ? ms > 2 * unit && ms < 4 * unit : ms < 1.5 * unit));
    };
  };
  const seen = (type, key, wanted) => () => {
    const left = new Set(wanted);
    return (event) => { if (event.type === type) left.delete(event[key]); return left.size === 0; };
  };

  // Each goal() gets the events of one run and returns true once it is reached.
  // `at` is the sketch's own clock in ms, so the Speed control does not matter.
  // An `open` lab watches from the start, also without a running sketch.
  const LABS = {
    "0-1-choose-your-lab": {
      example: "blink", page: "wiki/learn/0-1-choose-your-lab/",
      title: "Guided Lab · Lesson 0.1: Your first run",
      mission: "Press Upload / Run and watch the LED on pin 13 blink.",
      goal() {
        let started = false, changes = 0;
        return ({ type, pin }) => {
          if (type === "run") started = true;
          return started && type === "pin" && pin === LED && ++changes >= 4;
        };
      },
    },
    "0-2-install-and-doctor": {
      example: "blink", page: "wiki/learn/0-2-install-and-doctor/", open: true,
      title: "Guided Lab · Lesson 0.2: Environment Doctor",
      mission: "Open Preferences (6) and choose Environment Doctor.",
      goal: seen("doctor", "type", ["doctor"]),
    },
    "0-3-navigation": {
      example: "blink", page: "wiki/learn/0-3-navigation/", open: true,
      title: "Guided Lab · Lesson 0.3: Navigation",
      mission: "Click the terminal, then visit the windows 1 to 6 with the keys 1 to 6.",
      goal: seen("window", "win", [1, 2, 3, 4, 5, 6]),
    },
    "1-1-blink": {
      example: "blink", page: "wiki/learn/1-1-blink/",
      title: "Guided Lab · Lesson 1.1: Blink",
      mission: "Make the LED blink at least twice as fast: change delay(), then press Upload / Run.",
      goal: fasterBlink,
    },
    "1-3-button": {
      example: "button", page: "wiki/learn/1-3-button/",
      title: "Guided Lab · Lesson 1.3: Button",
      mission: "Run the sketch, then press pin 2 on the virtual board to switch the LED on and off again.",
      goal: buttonToggles,
    },
    "1-4-sos-beacon": {
      example: "sos", page: "wiki/learn/1-4-sos-beacon/",
      title: "Guided Lab · Lesson 1.4: SOS Beacon",
      mission: "Change the sketch so that the LED stays dark until you hold pin 2, then sends one SOS.",
      goal: sosAfterPress,
    },
    "2-1-potentiometer": {
      example: "potentiometer", page: "wiki/learn/2-1-potentiometer/",
      title: "Guided Lab · Lesson 2.1: Analog input",
      mission: "Run the sketch, open the Serial window (3) and turn the A0 knob from one end to the other.",
      goal: knobSweep(false),
    },
    "2-2-serial": {
      example: "blink", page: "wiki/learn/2-2-serial/",
      title: "Guided Lab · Lesson 2.2: Serial output",
      mission: "Change the label in Serial.print() so that the sketch prints state:1 and state:0.",
      goal: seen("serial", "line", ["state:1", "state:0"]),
    },
    "2-3-plotter": {
      example: "potentiometer", page: "wiki/learn/2-3-plotter/",
      title: "Guided Lab · Lesson 2.3: Plotter",
      mission: "Run the sketch, open the Serial Plotter (4) and turn the A0 knob from one end to the other.",
      goal: knobSweep(true),
    },
    "3-2-diagnostics": {
      example: "broken", page: "wiki/learn/3-2-diagnostics/", open: true,
      title: "Guided Lab · Lesson 3.2: Compiler errors",
      mission: "Press Verify, read the message, repair the line and verify again.",
      goal() {
        let failed = false;
        return ({ type, ok }) => {
          if (type === "verify" && !ok) failed = true;
          return type === "verify" && ok && failed;
        };
      },
    },
    "3-4-backtrace": {
      example: "xiao", page: "wiki/learn/3-4-backtrace/", open: true,
      title: "Guided Lab · Lesson 3.4: ESP32 crash",
      mission: "Open the Serial window (3) and press Decode ESP32 panic. Which line crashed?",
      goal: seen("panic", "type", ["panic"]),
    },
    "4-1-pwm": {
      example: "fade", page: "wiki/learn/4-1-pwm/",
      title: "Guided Lab · Lesson 4.1: PWM",
      mission: "Set pin 9 to a constant duty cycle of 25 %: call analogWrite(9, 64) in loop().",
      goal() {
        let steady = 0;
        return ({ type, pin, value }) => {
          if (type !== "pwm" || pin !== 9) return false;
          steady = value === 64 ? steady + 1 : 0;
          return steady >= 5;
        };
      },
    },
    "5-blink": {
      example: "blink", page: "wiki/roadmap/level-5/",
      title: "Guided Lab · Level 5: Blink",
      mission: "Make the LED blink at least twice as fast: change delay(), then press Upload / Run.",
      goal: fasterBlink,
    },
    "5-button": {
      example: "button", page: "wiki/roadmap/level-5/",
      title: "Guided Lab · Level 5: Button",
      mission: "Run the sketch, then press pin 2 on the virtual board to switch the LED on and off again.",
      goal: buttonToggles,
    },
    "5-knob": {
      example: "potentiometer", page: "wiki/roadmap/level-5/",
      title: "Guided Lab · Level 5: Analog input",
      mission: "Run the sketch, open the Serial Plotter (4) and turn the A0 knob from one end to the other.",
      goal: knobSweep(true),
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
    if (lab.open && !done) check = lab.goal();
  }
  return {
    ids: Object.keys(LABS),
    all: LABS, // for scripts/test-playground.js
    // The example to open: the lab's own, or the one named in the address.
    example: lab ? lab.example : query.get("example"),
    start(example) { if (!lab || !lab.open) check = lab && !done && example === lab.example ? lab.goal() : null; },
    event(event) { if (check && check(event)) { check = null; complete(); } },
  };
})();
