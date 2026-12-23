#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Headless test of the website playground interpreter: runs every example on a
// fake board with virtual time and checks the output, errors and language features.
// Usage: node scripts/test-playground.js
"use strict";
globalThis.window = globalThis;
globalThis.document = { readyState: "complete", getElementById: () => null };
const fs = require("fs"), path = require("path");
require(require("path").join(__dirname, "..", "website", "assets", "playground.js"));
const { lex, parse, makeVM, CompileError, RuntimeError, EXAMPLES } = window.lowlvlPlayground;
function run(src, simMs, opts = {}) {
  let t = 0, serial = "", writes = [];
  const pins = new Map();
  const board = {
    now: () => t, pinMode(p, m) { pins.set(p, { m, v: 0 }); },
    digitalWrite(p, v) { writes.push([Math.round(t), p, v]); (pins.get(p) || {}).v = v; },
    analogWrite(p, v) { writes.push([Math.round(t), p, "pwm" + v]); },
    digitalRead(p) { return opts.button ? opts.button(t) : 1; },
    analogRead() { return opts.pot ?? 512; }, tone() {}, serialBegin() {}, serialWrite(s) { serial += s; },
  };
  const g = makeVM(parse(lex(src)), board);
  let n = 0;
  while (t < simMs && n++ < 5e6) { const r = g.next(); if (r.done) break; t += r.value > 0 ? r.value : 0.05; }
  return { serial, writes, t };
}
let fail = 0;
const check = (name, ok, info) => { console.log((ok ? "ok   " : "FAIL ") + name + (ok ? "" : " :: " + info)); if (!ok) fail++; };
const rgb = run(`void setup() {
  pinMode(LED_RED, OUTPUT); pinMode(LED_GREEN, OUTPUT); pinMode(LED_BLUE, OUTPUT);
  digitalWrite(LED_RED, HIGH); digitalWrite(LED_GREEN, HIGH); digitalWrite(LED_BLUE, HIGH);
  digitalWrite(9, LOW); digitalWrite(10, LOW); digitalWrite(11, LOW);
}
void loop() { delay(10); }`, 20);
check("RGB aliases match pins 9–11", JSON.stringify(rgb.writes.map(w=>w.slice(1))) === "[[9,1],[10,1],[11,1],[9,0],[10,0],[11,0]]");
let r = run(EXAMPLES.blink.code, 2100);
check("blink toggles every 500 ms", r.serial.startsWith("on\noff\non\noff\n") && r.writes[1][0] === 500, JSON.stringify(r.writes.slice(0, 4)));
r = run(EXAMPLES.fade.code, 2000);
const vals = r.serial.trim().split("\n").map(Number);
check("fade ramps 0..255 and back", vals[0] === 0 && Math.max(...vals) === 255 && vals.includes(250) && vals[vals.length-1] < 255, vals.slice(48, 56).join(","));
r = run(EXAMPLES.button.code, 2000, { button: (t) => (t > 500 && t < 700) || (t > 1000 && t < 1010) || (t > 1500 && t < 1700) ? 0 : 1 });
check("button debounce: 2 clean presses, glitch ignored", (r.serial.match(/pressed/g) || []).length === 2 && r.serial.includes("LED is on") && r.serial.includes("LED is off"), JSON.stringify(r.serial));
r = run(EXAMPLES.sensor.code, 3000, { pot: 800 });
const last = r.serial.trim().split("\n").pop();
check("sensor smoothing converges", /^raw:800 avg:7\d\d\.\d\d$/.test(last), last);
r = run(EXAMPLES.traffic.code, 7500);
check("traffic light cycles states", r.serial.includes("state 1\nstate 2\nstate 0") , JSON.stringify(r.serial));
r = run(EXAMPLES.sos.code, 6000);
const ons = r.writes.filter((w) => w[2] === 1).length;
check("sos sends 9 pulses then message", r.serial.startsWith("SOS sent") && ons >= 9, ons + " " + JSON.stringify(r.serial));
try { parse(lex(EXAMPLES.broken.code)); check("broken example errors", false, "no error"); }
catch (e) { check("missing ';' reported like GCC at 4:31", e instanceof CompileError && e.line === 4 && e.col === 31 && /expected ';' before '}'/.test(e.message), `${e.line}:${e.col} ${e.message}`); }
for (const [src, want] of [
  ["void setup(){ int x = 1/0; } void loop(){}", /division by zero/],
  ["void setup(){ y = 3; } void loop(){}", /'y' was not declared/],
  ["void setup(){} ", /undefined reference to 'loop'/],
  ["int a[3]; void setup(){ a[5] = 1; } void loop(){}", /out of bounds/],
  ["void f(){ f(); } void setup(){ f(); } void loop(){}", /recursion too deep/],
  ["void setup(){ Serial.print(\"x\" } void loop(){}", /expected '\)'/],
  ["const int K = 2; void setup(){ K = 3; } void loop(){}", /read-only/],
]) {
  try { run(src, 10); check("error: " + want, false, "no error"); }
  catch (e) { check("error: " + want, (e instanceof RuntimeError || e instanceof CompileError) && want.test(e.message), e.message); }
}
r = run(`#define N 4
float avg(int* v, int n) { long s = 0; for (int i = 0; i < n; i++) s += v[i]; return (float)s / n; }
int data[N] = {1, 2, 3, 5};
void setup() { Serial.begin(9600); Serial.println(avg(data, N)); Serial.println(7 / 2); Serial.println(7 / 2.0);
  Serial.println(255, HEX); Serial.println(String("t=") + 42); int x = 10; x %= 4; x <<= 2; Serial.println(x);
  switch (x) { case 8: Serial.println("eight"); break; default: Serial.println("other"); }
  byte b = 300; Serial.println(b); Serial.println(map(512, 0, 1023, 0, 255)); Serial.println(constrain(-5, 0, 10)); }
void loop() { delay(1000); }`, 10);
check("language features", r.serial === "2.75\n3\n3.50\nFF\nt=42\n8\neight\n44\n127\n0\n", JSON.stringify(r.serial));
const t0 = Date.now(); r = run("unsigned long n = 0; void setup(){} void loop(){ n++; if (n == 200000) Serial.println(n); }", 1e9);
check("busy loop speed (200k iterations, < 20 s even on slow CI)", r.serial.includes("200000") && Date.now() - t0 < 20000, (Date.now() - t0) + " ms");

// Each lab: its starting sketch must not reach the goal, the lesson's solution must.
const labs = (() => {
  const window = {}, off = { getElementById: () => null };
  new Function("window", "document", "location", "localStorage", "URLSearchParams", "CustomEvent",
    fs.readFileSync(path.join(__dirname, "../website/assets/labs.js"), "utf8"))(
    window, off, { search: "", href: "https://x.test/", origin: "https://x.test", pathname: "/" }, { getItem: () => null }, URLSearchParams, class {});
  return window.lowlvlLab.all;
})();
function reaches(lab, src, { press = null, sweep = false } = {}) {
  const goal = lab.goal();
  let hit = false, t = 0, line = "", held = 0;
  const say = (event) => { hit = goal({ at: t, ...event }) || hit; };
  const pressed = () => (press !== null && t % press[1] >= press[0] && t % press[1] < press[0] + 200 ? 1 : 0);
  const board = {
    now: () => t, pinMode() {}, tone() {}, serialBegin() {},
    digitalWrite(pin, v) { say({ type: "pin", pin, value: v ? 1 : 0 }); },
    analogWrite(pin, value) { say({ type: "pwm", pin, value }); },
    digitalRead(pin) {
      const now = pin === 2 ? pressed() : 0;
      if (now !== held) { held = now; say({ type: "button", value: now }); }
      return pin === 2 ? 1 - now : 1;
    },
    analogRead() { const value = sweep ? Math.min(1023, t / 4) : 600; say({ type: "analog", pin: 0, value, plotter: true }); return value; },
    serialWrite(s) {
      line += s;
      for (let i; (i = line.indexOf("\n")) >= 0; line = line.slice(i + 1)) say({ type: "serial", line: line.slice(0, i) });
    },
  };
  say({ type: "run" });
  const vm = makeVM(parse(lex(src)), board);
  for (let n = 0; t < 20000 && !hit && n < 5e6; n++) { const r = vm.next(); if (r.done) break; t += r.value > 0 ? r.value : 0.05; }
  return hit;
}
// The studio calls the interpreter's "sensor" example "potentiometer".
const starter = (id) => EXAMPLES[labs[id].example.replace("potentiometer", "sensor")].code;
const lessonDir = path.join(__dirname, "../docs/wiki/learn");
for (const [id, how] of Object.entries({
  "1-1-blink": {}, "2-2-serial": {}, "4-1-pwm": {}, "1-4-sos-beacon": { press: [1000, 15000] },
})) {
  const md = fs.readFileSync(path.join(lessonDir, id + ".md"), "utf8");
  const solution = md.match(/```cpp title="Solution"\n([\s\S]*?)```/)[1];
  check(`lab ${id}: starter does not reach the goal`, !reaches(labs[id], starter(id), how));
  check(`lab ${id}: solution reaches the goal`, reaches(labs[id], solution, how));
}
for (const [id, how] of Object.entries({ "1-3-button": { press: [500, 1000] }, "2-1-potentiometer": { sweep: true }, "2-3-plotter": { sweep: true } })) {
  check(`lab ${id}: not reached without the learner`, !reaches(labs[id], starter(id)));
  check(`lab ${id}: reached with the pin or knob`, reaches(labs[id], starter(id), how));
}
check("lab 0-1-choose-your-lab: reached by the first run", reaches(labs["0-1-choose-your-lab"], EXAMPLES.blink.code));
check("lab 3-2-diagnostics: the solution compiles", (() => {
  parse(lex(fs.readFileSync(path.join(lessonDir, "3-2-diagnostics.md"), "utf8").match(/title="Solution"\n([\s\S]*?)```/)[1])); return true;
})());
// The build checks each lesson; this checks that the site offers a lab for each browser lesson.
const course = JSON.parse(fs.readFileSync(path.join(__dirname, "../website/wiki/learn/manifest.json"), "utf8")).modules.flatMap((m) => m.lessons);
check("every browser lesson has a lab", course.filter((x) => x.playground_example).every((x) =>
  labs[x.id] && labs[x.id].example === x.playground_example && labs[x.id].page === `wiki/${x.slug}`));
for (const file of fs.readdirSync(path.join(__dirname, "../learn/starters"))) {
  const id = file.replace(".ino", "");
  check(`learn/starters/${file} matches the playground`, fs.readFileSync(path.join(__dirname, "../learn/starters", file), "utf8") === starter(id));
}
process.exit(fail ? 1 : 0);
