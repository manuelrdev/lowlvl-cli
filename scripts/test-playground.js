#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Headless test of the website playground interpreter: runs every example on a
// fake board with virtual time and checks the output, errors and language features.
// Usage: node scripts/test-playground.js
"use strict";
globalThis.window = globalThis;
globalThis.document = { readyState: "complete", getElementById: () => null };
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
process.exit(fail ? 1 : 0);
