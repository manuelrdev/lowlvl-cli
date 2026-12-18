/* SPDX-License-Identifier: Apache-2.0 */
/* In-browser Arduino playground: a small interpreter for a subset of Arduino
   C++ (no eval, no compiler, nothing leaves the page), a virtual board with
   LEDs, a button and a potentiometer, a Serial Monitor and a plotter. */
"use strict";

(function () {
  /* ---------------- examples ---------------- */
  const EXAMPLES = {
    blink: {
      title: "Blink",
      hint: "The classic: the built-in LED on pin 13 toggles every 500 ms.",
      code: `// Blink the built-in LED
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  Serial.println("on");
  delay(500);
  digitalWrite(LED_BUILTIN, LOW);
  Serial.println("off");
  delay(500);
}
`,
    },
    fade: {
      title: "Fade (PWM)",
      hint: "analogWrite() dims the LED on pin 9; the brightness is plotted.",
      code: `// Fade an LED with PWM
const int LED = 9;
int brightness = 0;
int step = 5;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  analogWrite(LED, brightness);
  Serial.println(brightness);
  brightness += step;
  if (brightness <= 0 || brightness >= 255) {
    step = -step;
  }
  delay(30);
}
`,
    },
    button: {
      title: "Button + debounce",
      hint: "Click the button on pin 2. Each clean press toggles the LED.",
      code: `// Debounced button toggles an LED
const int BUTTON = 2;
const int LED = 13;
bool ledOn = false;
int lastReading = HIGH;
int stableState = HIGH;
unsigned long lastChange = 0;

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  int reading = digitalRead(BUTTON);
  if (reading != lastReading) {
    lastChange = millis();
  }
  if (millis() - lastChange > 30 && reading != stableState) {
    stableState = reading;
    if (stableState == LOW) {
      ledOn = !ledOn;
      digitalWrite(LED, ledOn ? HIGH : LOW);
      Serial.print("pressed, LED is ");
      Serial.println(ledOn ? "on" : "off");
    }
  }
  lastReading = reading;
  delay(5);
}
`,
    },
    sensor: {
      title: "Sensor → plotter",
      hint: "Turn the A0 knob. Raw value and a smoothed average are plotted.",
      code: `// Read a potentiometer, smooth it, plot both
const int SENSOR = A0;
float smooth = 0;

void setup() {
  Serial.begin(115200);
}

void loop() {
  int raw = analogRead(SENSOR);
  smooth = smooth * 0.9 + raw * 0.1;
  Serial.print("raw:");
  Serial.print(raw);
  Serial.print(" avg:");
  Serial.println(smooth);
  delay(50);
}
`,
    },
    traffic: {
      title: "Traffic light",
      hint: "A state machine with millis() instead of long delays.",
      code: `// Traffic light state machine (no blocking delays)
const int RED = 4;
const int YELLOW = 5;
const int GREEN = 6;
int state = 0;
unsigned long since = 0;
const unsigned long durations[] = {3000, 1000, 3000};

void show(int r, int y, int g) {
  digitalWrite(RED, r);
  digitalWrite(YELLOW, y);
  digitalWrite(GREEN, g);
}

void setup() {
  pinMode(RED, OUTPUT);
  pinMode(YELLOW, OUTPUT);
  pinMode(GREEN, OUTPUT);
  Serial.begin(115200);
  show(HIGH, LOW, LOW);
}

void loop() {
  if (millis() - since >= durations[state]) {
    since = millis();
    state = (state + 1) % 3;
    if (state == 0) show(HIGH, LOW, LOW);
    if (state == 1) show(LOW, LOW, HIGH);
    if (state == 2) show(LOW, HIGH, LOW);
    Serial.print("state ");
    Serial.println(state);
  }
}
`,
    },
    sos: {
      title: "Morse SOS",
      hint: "Functions, arrays and for-loops: blinks ... --- ... forever.",
      code: `// Morse code SOS with a helper function
const int LED = LED_BUILTIN;
const int UNIT = 150;

void pulse(int units) {
  digitalWrite(LED, HIGH);
  delay(units * UNIT);
  digitalWrite(LED, LOW);
  delay(UNIT);
}

void letter(const char* code) {
  for (int i = 0; code[i] != 0; i++) {
    pulse(code[i] == '-' ? 3 : 1);
  }
  delay(2 * UNIT);
}

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  letter("...");
  letter("---");
  letter("...");
  Serial.println("SOS sent");
  delay(7 * UNIT);
}
`,
    },
    broken: {
      title: "Compile error",
      hint: "See how errors are reported: line, column and a jump-to-line banner.",
      code: `// This one has a typo on purpose
void setup() {
  Serial.begin(115200);
  pinMode(LED_BUILTIN, OUTPUT)
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(250);
}
`,
    },
  };

  /* ---------------- lexer ---------------- */
  class CompileError extends Error {
    constructor(msg, line, col) {
      super(msg);
      this.line = line;
      this.col = col;
    }
  }

  const PUNCT = ["<<=", ">>=", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "==", "!=", "<=", ">=",
    "&&", "||", "<<", ">>", "->", "::", "+", "-", "*", "/", "%", "=", "<", ">", "!", "~", "&", "|", "^", "?", ":",
    ";", ",", ".", "(", ")", "{", "}", "[", "]"];

  function lex(src) {
    const toks = [];
    let i = 0, line = 1, col = 1;
    const adv = (n) => {
      for (let k = 0; k < n; k++) {
        if (src[i] === "\n") { line++; col = 1; } else col++;
        i++;
      }
    };
    while (i < src.length) {
      const c = src[i];
      if (c === "\n" || c === " " || c === "\t" || c === "\r") { adv(1); continue; }
      if (src.startsWith("//", i)) { while (i < src.length && src[i] !== "\n") adv(1); continue; }
      if (src.startsWith("/*", i)) {
        const end = src.indexOf("*/", i + 2);
        if (end < 0) throw new CompileError("unterminated comment", line, col);
        adv(end + 2 - i);
        continue;
      }
      const at = { line, col };
      if (c === "#") {
        let j = i;
        while (j < src.length && src[j] !== "\n") j++;
        toks.push({ k: "pp", v: src.slice(i, j), ...at });
        adv(j - i);
        continue;
      }
      let m = /^(0x[0-9a-fA-F]+|0b[01]+|\d+\.\d*(?:[eE][-+]?\d+)?|\.\d+(?:[eE][-+]?\d+)?|\d+(?:[eE][-+]?\d+)?)([fFuUlL]*)/.exec(src.slice(i, i + 40));
      if (m) {
        const t = m[1];
        let v;
        if (/^0x/i.test(t)) v = parseInt(t.slice(2), 16);
        else if (/^0b/i.test(t)) v = parseInt(t.slice(2), 2);
        else v = Number(t);
        const isFloat = /[.eE]/.test(t) && !/^0x/i.test(t) || /f/i.test(m[2]);
        toks.push({ k: "num", v, f: isFloat, ...at });
        adv(m[0].length);
        continue;
      }
      m = /^[A-Za-z_]\w*/.exec(src.slice(i, i + 64));
      if (m) { toks.push({ k: "id", v: m[0], ...at }); adv(m[0].length); continue; }
      if (c === '"' || c === "'") {
        let j = i + 1, s = "";
        while (j < src.length && src[j] !== c) {
          if (src[j] === "\n") throw new CompileError("missing terminating " + c + " character", line, col);
          if (src[j] === "\\") {
            const e = src[j + 1];
            s += { n: "\n", t: "\t", r: "\r", "0": "\0", "\\": "\\", '"': '"', "'": "'" }[e] ?? e;
            j += 2;
          } else s += src[j++];
        }
        if (j >= src.length) throw new CompileError("missing terminating " + c + " character", line, col);
        toks.push(c === '"' ? { k: "str", v: s, ...at } : { k: "num", v: s.charCodeAt(0) || 0, ch: true, ...at });
        adv(j + 1 - i);
        continue;
      }
      const p = PUNCT.find((x) => src.startsWith(x, i));
      if (!p) throw new CompileError(`stray '${c}' in program`, line, col);
      toks.push({ k: "p", v: p, ...at });
      adv(p.length);
    }
    toks.push({ k: "eof", v: "end of file", line, col });
    return toks;
  }

  /* ---------------- parser ---------------- */
  const TYPES = new Set(["void", "int", "long", "short", "char", "bool", "boolean", "float", "double", "byte", "word",
    "unsigned", "signed", "uint8_t", "int8_t", "uint16_t", "int16_t", "uint32_t", "int32_t", "size_t", "String",
    "auto"]);
  const QUALS = new Set(["const", "static", "volatile", "unsigned", "signed", "constexpr"]);

  // binary operators, lowest precedence first
  const LEVELS = [["||"], ["&&"], ["|"], ["^"], ["&"], ["==", "!="], ["<", ">", "<=", ">="], ["<<", ">>"], ["+", "-"], ["*", "/", "%"]];

  function parse(toks) {
    let p = 0;
    const peek = (o = 0) => toks[p + o];
    const is = (v, o = 0) => { const t = toks[p + o]; return (t.k === "p" || t.k === "id") && t.v === v; };
    const err = (msg, t = peek()) => { throw new CompileError(msg, t.line, t.col); };
    const expect = (v) => {
      if (!is(v)) {
        const t = peek();
        if (v === ";" ) {
          // GCC reports a missing ';' at the end of the previous token
          const prev = toks[p - 1] || t;
          const len = prev.k === "str" ? prev.v.length + 2 : String(prev.v).length;
          throw new CompileError(`expected ';' before '${t.v}'`, prev.line, prev.col + (prev.k === "num" && prev.ch ? 3 : len));
        }
        err(`expected '${v}' before '${t.v}'`);
      }
      return toks[p++];
    };
    const isTypeStart = (o = 0) => {
      let k = o;
      while (toks[p + k].k === "id" && QUALS.has(toks[p + k].v) && !TYPES.has(toks[p + k].v)) k++;
      const t = toks[p + k];
      if (t.k === "id" && TYPES.has(t.v)) return true;
      if (t.k === "id" && (toks[p + k].v === "unsigned" || toks[p + k].v === "signed")) return true;
      return k > o && t.k === "id";
    };
    function parseType() {
      const words = [];
      let isConst = false;
      while (peek().k === "id" && (QUALS.has(peek().v) || TYPES.has(peek().v))) {
        const w = toks[p++].v;
        if (w === "const" || w === "constexpr") isConst = true;
        else if (w !== "static" && w !== "volatile") words.push(w);
      }
      if (!words.length) err(`expected a type before '${peek().v}'`);
      let ptr = false;
      while (is("*") || is("&")) { p++; ptr = true; }
      const w = words.join(" ");
      const kind = /float|double/.test(w) ? "float" : /bool/.test(w) ? "bool" : /String/.test(w) ? "string"
        : /char/.test(w) && ptr ? "string" : w === "void" ? "void" : "int";
      return { kind, isConst, ptr, name: w };
    }

    const program = { globals: [], funcs: new Map(), defines: [] };
    while (peek().k !== "eof") {
      const t = peek();
      if (t.k === "pp") {
        p++;
        const m = /^#\s*define\s+([A-Za-z_]\w*)\s+(.+)$/.exec(t.v.trim());
        if (m) {
          const sub = lex(m[2]);
          sub.forEach((x) => { x.line = t.line; x.col = t.col; });
          const e = withTokens(sub, () => parseExpr());
          program.defines.push({ name: m[1], expr: e, line: t.line });
        } else if (!/^#\s*(include|pragma|ifndef|ifdef|endif|if|else|undef)\b/.test(t.v.trim())) {
          err(`invalid preprocessing directive ${t.v.split(/\s/)[0]}`, t);
        }
        continue;
      }
      if (!isTypeStart()) err(`'${t.v}' does not name a type`, t);
      const type = parseType();
      const nameTok = peek();
      if (nameTok.k !== "id") err(`expected identifier before '${nameTok.v}'`);
      p++;
      if (is("(")) {
        p++;
        const params = [];
        if (!is(")")) {
          if (is("void") && is(")", 1)) p++;
          else {
            do {
              const pt = parseType();
              const pn = peek();
              if (pn.k !== "id") err(`expected identifier before '${pn.v}'`);
              p++;
              let arr = false;
              if (is("[")) { p++; expect("]"); arr = true; }
              // `int* v` / `int v[]`: arrays are passed by reference
              params.push({ name: pn.v, type: pt, arr: arr || (pt.ptr && pt.kind !== "string") });
            } while (is(",") && ++p);
          }
        }
        expect(")");
        if (is(";")) { p++; continue; } // prototype
        const body = parseBlock();
        program.funcs.set(nameTok.v, { name: nameTok.v, type, params, body, line: nameTok.line });
      } else {
        p--;
        program.globals.push(...parseDeclRest(type));
      }
    }
    return program;

    function withTokens(sub, fn) {
      const oldT = toks, oldP = p;
      toks = sub; p = 0;
      try {
        const r = fn();
        if (peek().k !== "eof") err(`unexpected '${peek().v}' in #define`);
        return r;
      } finally { toks = oldT; p = oldP; }
    }

    function parseDeclRest(type) {
      const decls = [];
      do {
        const n = peek();
        if (n.k !== "id") err(`expected identifier before '${n.v}'`);
        p++;
        let size = null, arr = false, init = null;
        if (is("[")) {
          p++;
          arr = true;
          if (!is("]")) size = parseExpr();
          expect("]");
        }
        if (is("=")) {
          p++;
          if (is("{")) {
            p++;
            const items = [];
            if (!is("}")) do { items.push(parseAssign()); } while (is(",") && ++p && !is("}"));
            expect("}");
            init = { k: "list", items, line: n.line, col: n.col };
          } else init = parseAssign();
        } else if (is("(")) {
          // constructor-style init: int x(5);
          p++;
          init = parseAssign();
          expect(")");
        }
        decls.push({ k: "decl", name: n.v, type, arr, size, init, line: n.line, col: n.col });
      } while (is(",") && ++p);
      expect(";");
      return decls;
    }

    function parseBlock() {
      expect("{");
      const body = [];
      while (!is("}")) {
        if (peek().k === "eof") err("expected '}' at end of input");
        body.push(parseStmt());
      }
      p++;
      return { k: "block", body };
    }

    function parseStmt() {
      const t = peek();
      if (t.k === "pp") err("preprocessor directives belong at the top of the file", t);
      if (is("{")) return parseBlock();
      if (is(";")) { p++; return { k: "empty" }; }
      if (is("if")) {
        p++; expect("(");
        const cond = parseExpr(); expect(")");
        const then = parseStmt();
        let els = null;
        if (is("else")) { p++; els = parseStmt(); }
        return { k: "if", cond, then, els, line: t.line };
      }
      if (is("while")) {
        p++; expect("(");
        const cond = parseExpr(); expect(")");
        return { k: "while", cond, body: parseStmt(), line: t.line };
      }
      if (is("do")) {
        p++;
        const body = parseStmt();
        if (!is("while")) err(`expected 'while' before '${peek().v}'`);
        p++; expect("(");
        const cond = parseExpr(); expect(")"); expect(";");
        return { k: "do", cond, body, line: t.line };
      }
      if (is("for")) {
        p++; expect("(");
        let init = null;
        if (!is(";")) {
          if (isTypeStart()) init = { k: "decls", decls: parseDeclRest(parseType()) };
          else { init = { k: "expr", e: parseExpr() }; expect(";"); }
        } else p++;
        const cond = is(";") ? null : parseExpr(); expect(";");
        const step = is(")") ? null : parseExpr(); expect(")");
        return { k: "for", init, cond, step, body: parseStmt(), line: t.line };
      }
      if (is("switch")) {
        p++; expect("(");
        const disc = parseExpr(); expect(")"); expect("{");
        const cases = [];
        while (!is("}")) {
          if (is("case")) { p++; const v = parseCond(); expect(":"); cases.push({ test: v, body: [] }); }
          else if (is("default")) { p++; expect(":"); cases.push({ test: null, body: [] }); }
          else if (!cases.length) err(`expected 'case' before '${peek().v}'`);
          else cases[cases.length - 1].body.push(parseStmt());
        }
        p++;
        return { k: "switch", disc, cases, line: t.line };
      }
      if (is("return")) {
        p++;
        const e = is(";") ? null : parseExpr();
        expect(";");
        return { k: "return", e, line: t.line };
      }
      if (is("break")) { p++; expect(";"); return { k: "break" }; }
      if (is("continue")) { p++; expect(";"); return { k: "continue" }; }
      if (isTypeStart() && !(peek(1).k === "p" && peek(1).v === "(" && !TYPES.has(t.v))) {
        return { k: "decls", decls: parseDeclRest(parseType()) };
      }
      const e = parseExpr();
      expect(";");
      return { k: "expr", e, line: t.line };
    }

    // expressions, by precedence
    function parseExpr() {
      let e = parseAssign();
      while (is(",")) { const t = toks[p++]; e = { k: "comma", a: e, b: parseAssign(), line: t.line, col: t.col }; }
      return e;
    }
    function parseAssign() {
      const left = parseCond();
      const t = peek();
      if (t.k === "p" && ["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>="].includes(t.v)) {
        if (left.k !== "var" && left.k !== "index") err("lvalue required as left operand of assignment", t);
        p++;
        return { k: "assign", op: t.v, target: left, value: parseAssign(), line: t.line, col: t.col };
      }
      return left;
    }
    function parseCond() {
      const c = parseBin(0);
      if (is("?")) {
        const t = toks[p++];
        const a = parseAssign(); expect(":");
        const b = parseCond();
        return { k: "cond", c, a, b, line: t.line, col: t.col };
      }
      return c;
    }
    function parseBin(lvl) {
      if (lvl >= LEVELS.length) return parseUnary();
      let e = parseBin(lvl + 1);
      while (peek().k === "p" && LEVELS[lvl].includes(peek().v)) {
        const t = toks[p++];
        e = { k: "bin", op: t.v, a: e, b: parseBin(lvl + 1), line: t.line, col: t.col };
      }
      return e;
    }
    function parseUnary() {
      const t = peek();
      if (t.k === "p" && ["-", "+", "!", "~"].includes(t.v)) { p++; return { k: "un", op: t.v, e: parseUnary(), line: t.line, col: t.col }; }
      if (t.k === "p" && (t.v === "++" || t.v === "--")) {
        p++;
        const e = parseUnary();
        if (e.k !== "var" && e.k !== "index") err(`lvalue required as ${t.v === "++" ? "increment" : "decrement"} operand`, t);
        return { k: "pre", op: t.v, e, line: t.line, col: t.col };
      }
      // casts: (int) x, (float)(a + b)
      if (is("(") && peek(1).k === "id" && TYPES.has(peek(1).v)) {
        let k = 1;
        while (peek(k).k === "id" && (TYPES.has(peek(k).v) || QUALS.has(peek(k).v))) k++;
        while (peek(k).k === "p" && peek(k).v === "*") k++;
        if (peek(k).k === "p" && peek(k).v === ")") {
          p++;
          const type = parseType();
          expect(")");
          return { k: "cast", type, e: parseUnary(), line: t.line, col: t.col };
        }
      }
      return parsePostfix();
    }
    function parsePostfix() {
      let e = parsePrimary();
      for (;;) {
        const t = peek();
        if (is("(")) {
          p++;
          const args = [];
          if (!is(")")) do { args.push(parseAssign()); } while (is(",") && ++p);
          expect(")");
          e = { k: "call", callee: e, args, line: t.line, col: t.col };
        } else if (is("[")) {
          p++;
          const i = parseExpr(); expect("]");
          e = { k: "index", e, i, line: t.line, col: t.col };
        } else if (is(".") || is("->")) {
          p++;
          const n = peek();
          if (n.k !== "id") err(`expected member name before '${n.v}'`);
          p++;
          e = { k: "member", e, name: n.v, line: n.line, col: n.col };
        } else if (is("++") || is("--")) {
          p++;
          if (e.k !== "var" && e.k !== "index") err(`lvalue required as ${t.v === "++" ? "increment" : "decrement"} operand`, t);
          e = { k: "post", op: t.v, e, line: t.line, col: t.col };
        } else return e;
      }
    }
    function parsePrimary() {
      const t = peek();
      if (t.k === "num") { p++; return { k: "num", v: t.v, f: t.f, line: t.line, col: t.col }; }
      if (t.k === "str") {
        p++;
        let v = t.v;
        while (peek().k === "str") v += toks[p++].v; // "a" "b"
        return { k: "str", v, line: t.line, col: t.col };
      }
      if (t.k === "id") {
        p++;
        if (t.v === "true" || t.v === "false") return { k: "num", v: t.v === "true" ? 1 : 0, b: true, line: t.line, col: t.col };
        if (TYPES.has(t.v) && is("(")) return { k: "var", name: t.v, line: t.line, col: t.col }; // String(x), int(x)
        return { k: "var", name: t.v, line: t.line, col: t.col };
      }
      if (is("(")) { p++; const e = parseExpr(); expect(")"); return e; }
      err(t.k === "eof" ? "expected expression at end of input" : `expected primary-expression before '${t.v}'`);
    }
  }

  /* ---------------- interpreter ---------------- */
  class Halt { constructor(kind, value) { this.kind = kind; this.value = value; } }
  class RuntimeError extends Error {
    constructor(msg, node) { super(msg); this.line = node && node.line; this.col = node && node.col; }
  }

  const CONSTS = { HIGH: 1, LOW: 0, INPUT: 0, OUTPUT: 1, INPUT_PULLUP: 2, LED_BUILTIN: 13, A0: 14, A1: 15, A2: 16,
    A3: 17, A4: 18, A5: 19, PI: Math.PI, HALF_PI: Math.PI / 2, TWO_PI: Math.PI * 2, DEC: 10, HEX: 16, BIN: 2, OCT: 8,
    NULL: 0, true: 1, false: 0 };

  function toInt(v) { return typeof v === "string" ? 0 : Math.trunc(Number(v)) | 0; }
  function coerce(type, v) {
    if (!type) return v;
    if (type.kind === "float") return typeof v === "string" ? Number(v) || 0 : Number(v);
    if (type.kind === "bool") return v ? 1 : 0;
    if (type.kind === "string") return typeof v === "string" ? v : String(v);
    if (type.kind === "int") {
      if (typeof v === "string") return v;
      let n = Math.trunc(Number(v));
      if (/uint8_t|byte|unsigned char/.test(type.name)) n &= 0xff;
      else if (/unsigned|uint/.test(type.name)) n = n >>> 0;
      else n |= 0;
      return n;
    }
    return v;
  }
  function fmtNum(v, isFloat, base, digits) {
    if (typeof v === "string") return v;
    if (base === 16) return (toInt(v) >>> 0).toString(16).toUpperCase();
    if (base === 2) return (toInt(v) >>> 0).toString(2);
    if (base === 8) return (toInt(v) >>> 0).toString(8);
    if (isFloat) return Number(v).toFixed(digits ?? 2);
    return String(v);
  }

  function makeVM(program, board) {
    const globals = new Map();
    let steps = 0;

    function* evalE(e, env) {
      if (++steps % 5000 === 0) yield 0; // keep the page responsive
      switch (e.k) {
        case "num": return e.v;
        case "str": return e.v;
        case "var": {
          const v = lookup(e.name, env);
          if (v) return v.value;
          if (e.name in CONSTS) return CONSTS[e.name];
          throw new RuntimeError(`'${e.name}' was not declared in this scope`, e);
        }
        case "cast": return coerce(e.type, yield* evalE(e.e, env));
        case "comma": yield* evalE(e.a, env); return yield* evalE(e.b, env);
        case "cond": return (yield* evalE(e.c, env)) ? yield* evalE(e.a, env) : yield* evalE(e.b, env);
        case "un": {
          const v = yield* evalE(e.e, env);
          if (e.op === "-") return -v;
          if (e.op === "+") return +v;
          if (e.op === "!") return v ? 0 : 1;
          return ~toInt(v);
        }
        case "pre": case "post": {
          const ref = yield* lref(e.e, env);
          const old = ref.get();
          const nv = coerce(ref.type, e.op === "++" ? old + 1 : old - 1);
          ref.set(nv);
          return e.k === "pre" ? nv : old;
        }
        case "bin": {
          if (e.op === "&&") return (yield* evalE(e.a, env)) && (yield* evalE(e.b, env)) ? 1 : 0;
          if (e.op === "||") return (yield* evalE(e.a, env)) || (yield* evalE(e.b, env)) ? 1 : 0;
          const a = yield* evalE(e.a, env), b = yield* evalE(e.b, env);
          return binop(e.op, a, b, isFloatExpr(e.a, env) || isFloatExpr(e.b, env), e);
        }
        case "assign": {
          const ref = yield* lref(e.target, env);
          let v = yield* evalE(e.value, env);
          if (e.op !== "=") v = binop(e.op.slice(0, -1), ref.get(), v, ref.isFloat || isFloatExpr(e.value, env), e);
          v = coerce(ref.type, v);
          ref.set(v);
          return v;
        }
        case "index": {
          const ref = yield* lref(e, env);
          return ref.get();
        }
        case "member": throw new RuntimeError(`'${e.name}' is not supported here`, e);
        case "call": return yield* call(e, env);
      }
      throw new RuntimeError("unsupported expression", e);
    }

    function isFloatExpr(e, env) {
      if (e.k === "num") return e.f;
      if (e.k === "var") { const v = lookup(e.name, env); return !!(v && v.type && v.type.kind === "float") || e.name === "PI"; }
      if (e.k === "cast") return e.type.kind === "float";
      if (e.k === "bin") return isFloatExpr(e.a, env) || isFloatExpr(e.b, env);
      if (e.k === "un") return isFloatExpr(e.e, env);
      if (e.k === "cond") return isFloatExpr(e.a, env) || isFloatExpr(e.b, env);
      if (e.k === "call" && e.callee.k === "var") {
        const f = program.funcs.get(e.callee.name);
        if (f) return f.type.kind === "float";
        return ["sqrt", "pow", "sin", "cos", "tan", "atan2", "float", "log", "exp", "fabs"].includes(e.callee.name);
      }
      return false;
    }

    function binop(op, a, b, flt, node) {
      if (op === "+" && (typeof a === "string" || typeof b === "string")) {
        return String(typeof a === "number" && !Number.isInteger(a) ? a.toFixed(2) : a) +
          String(typeof b === "number" && !Number.isInteger(b) ? b.toFixed(2) : b);
      }
      switch (op) {
        case "+": return flt ? a + b : (a + b) | 0;
        case "-": return flt ? a - b : (a - b) | 0;
        case "*": return flt ? a * b : Math.imul(a, b);
        case "/":
          if (!flt && toInt(b) === 0) throw new RuntimeError("division by zero", node);
          return flt ? a / b : Math.trunc(a / b) | 0;
        case "%":
          if (toInt(b) === 0) throw new RuntimeError("division by zero", node);
          return toInt(a) % toInt(b);
        case "==": return a === b || Number(a) === Number(b) ? 1 : 0;
        case "!=": return a === b || Number(a) === Number(b) ? 0 : 1;
        case "<": return a < b ? 1 : 0;
        case ">": return a > b ? 1 : 0;
        case "<=": return a <= b ? 1 : 0;
        case ">=": return a >= b ? 1 : 0;
        case "&": return toInt(a) & toInt(b);
        case "|": return toInt(a) | toInt(b);
        case "^": return toInt(a) ^ toInt(b);
        case "<<": return toInt(a) << toInt(b);
        case ">>": return toInt(a) >> toInt(b);
      }
      throw new RuntimeError(`unsupported operator ${op}`, node);
    }

    function lookup(name, env) {
      for (let s = env; s; s = s.parent) if (s.vars.has(name)) return s.vars.get(name);
      return globals.get(name);
    }

    function* lref(e, env) {
      if (e.k === "var") {
        const v = lookup(e.name, env);
        if (!v) throw new RuntimeError(`'${e.name}' was not declared in this scope`, e);
        if (v.type && v.type.isConst && v.ready) throw new RuntimeError(`assignment of read-only variable '${e.name}'`, e);
        return { get: () => v.value, set: (x) => { v.value = x; }, type: v.type, isFloat: v.type && v.type.kind === "float" };
      }
      if (e.k === "index") {
        const base = yield* evalE(e.e, env);
        const i = toInt(yield* evalE(e.i, env));
        if (typeof base === "string") {
          return { get: () => (i < base.length ? base.charCodeAt(i) : 0), set: () => { throw new RuntimeError("string literals are read-only", e); }, type: null };
        }
        if (!Array.isArray(base)) throw new RuntimeError("subscripted value is not an array", e);
        if (i < 0 || i >= base.length) throw new RuntimeError(`array index ${i} is out of bounds (size ${base.length})`, e);
        const elType = base.elType;
        return { get: () => base[i], set: (x) => { base[i] = x; }, type: elType, isFloat: elType && elType.kind === "float" };
      }
      throw new RuntimeError("lvalue required", e);
    }

    function* declare(d, scope) {
      let value;
      if (d.arr) {
        const items = d.init && d.init.k === "list" ? d.init.items : null;
        let size = d.size ? toInt(yield* evalE(d.size, scope)) : items ? items.length : 0;
        if (d.init && d.init.k === "str") {
          value = d.init.v;
        } else {
          if (items && items.length > size) throw new RuntimeError("too many initializers", d);
          if (size > 4096) throw new RuntimeError("array too large for this playground", d);
          value = new Array(size).fill(d.type.kind === "string" ? "" : 0);
          if (items) for (let k = 0; k < items.length; k++) value[k] = coerce(d.type, yield* evalE(items[k], scope));
          value.elType = d.type;
        }
      } else if (d.init) {
        if (d.init.k === "list") throw new RuntimeError("braced initializer needs an array", d);
        value = coerce(d.type, yield* evalE(d.init, scope));
      } else value = d.type.kind === "string" ? "" : 0;
      const target = scope ? scope.vars : globals;
      target.set(d.name, { value, type: d.type, ready: true });
    }

    function* exec(s, env) {
      if (++steps % 5000 === 0) yield 0;
      switch (s.k) {
        case "empty": return;
        case "expr": yield* evalE(s.e, env); return;
        case "decls": for (const d of s.decls) yield* declare(d, env); return;
        case "block": {
          const scope = { vars: new Map(), parent: env };
          for (const x of s.body) yield* exec(x, scope);
          return;
        }
        case "if":
          if (yield* evalE(s.cond, env)) yield* exec(s.then, env);
          else if (s.els) yield* exec(s.els, env);
          return;
        case "while":
          while (yield* evalE(s.cond, env)) {
            try { yield* exec(s.body, env); } catch (h) { if (!(h instanceof Halt)) throw h; if (h.kind === "break") break; if (h.kind !== "continue") throw h; }
            yield 0;
          }
          return;
        case "do":
          do {
            try { yield* exec(s.body, env); } catch (h) { if (!(h instanceof Halt)) throw h; if (h.kind === "break") break; if (h.kind !== "continue") throw h; }
            yield 0;
          } while (yield* evalE(s.cond, env));
          return;
        case "for": {
          const scope = { vars: new Map(), parent: env };
          if (s.init) yield* exec(s.init, scope);
          while (!s.cond || (yield* evalE(s.cond, scope))) {
            try { yield* exec(s.body, scope); } catch (h) { if (!(h instanceof Halt)) throw h; if (h.kind === "break") break; if (h.kind !== "continue") throw h; }
            if (s.step) yield* evalE(s.step, scope);
            yield 0;
          }
          return;
        }
        case "switch": {
          const v = yield* evalE(s.disc, env);
          let start = -1;
          for (let k = 0; k < s.cases.length && start < 0; k++) {
            const c = s.cases[k];
            if (c.test && (yield* evalE(c.test, env)) === v) start = k;
          }
          if (start < 0) start = s.cases.findIndex((c) => !c.test);
          if (start < 0) return;
          const scope = { vars: new Map(), parent: env };
          try {
            for (let k = start; k < s.cases.length; k++) for (const x of s.cases[k].body) yield* exec(x, scope);
          } catch (h) { if (!(h instanceof Halt) || h.kind !== "break") throw h; }
          return;
        }
        case "return": throw new Halt("return", s.e ? yield* evalE(s.e, env) : undefined);
        case "break": throw new Halt("break");
        case "continue": throw new Halt("continue");
      }
    }

    let depth = 0;
    function* callUser(f, args, node) {
      if (args.length !== f.params.length) {
        throw new RuntimeError(`${args.length < f.params.length ? "too few" : "too many"} arguments to function '${f.name}'`, node);
      }
      if (++depth > 200) { depth = 0; throw new RuntimeError("stack overflow (recursion too deep)", node); }
      const scope = { vars: new Map(), parent: null };
      f.params.forEach((pr, k) => scope.vars.set(pr.name, { value: pr.arr ? args[k] : coerce(pr.type, args[k]), type: pr.type, ready: true }));
      try {
        yield* exec(f.body, scope);
        return undefined;
      } catch (h) {
        if (h instanceof Halt && h.kind === "return") return h.value === undefined ? undefined : coerce(f.type, h.value);
        if (h instanceof Halt) throw new RuntimeError(`'${h.kind}' outside a loop`, node);
        throw h;
      } finally { depth--; }
    }

    function* call(e, env) {
      const args = [];
      for (const a of e.args) args.push(yield* evalE(a, env));
      if (e.callee.k === "member") {
        const obj = e.callee.e.k === "var" ? e.callee.e.name : "";
        if (obj === "Serial") return yield* serialCall(e.callee.name, args, e, env);
        if (obj === "Wire") return 0;
        throw new RuntimeError(`'${obj}' has no member named '${e.callee.name}' in this playground`, e.callee);
      }
      if (e.callee.k !== "var") throw new RuntimeError("expression cannot be used as a function", e);
      const name = e.callee.name;
      const f = program.funcs.get(name);
      if (f) return yield* callUser(f, args, e);
      const need = (n) => { if (args.length < n) throw new RuntimeError(`too few arguments to function '${name}'`, e); };
      switch (name) {
        case "pinMode": need(2); board.pinMode(toInt(args[0]), toInt(args[1])); return;
        case "digitalWrite": need(2); board.digitalWrite(toInt(args[0]), args[1] ? 1 : 0); return;
        case "digitalRead": need(1); return board.digitalRead(toInt(args[0]));
        case "analogWrite": need(2); board.analogWrite(toInt(args[0]), Math.max(0, Math.min(255, toInt(args[1])))); return;
        case "analogRead": need(1); return board.analogRead(toInt(args[0]));
        case "delay": need(1); { const ms = Math.max(0, Number(args[0])); if (ms > 0) yield ms; } return;
        case "delayMicroseconds": need(1); yield Math.max(0, Number(args[0])) / 1000; return;
        case "millis": return Math.floor(board.now()) >>> 0;
        case "micros": return Math.floor(board.now() * 1000) >>> 0;
        case "random": {
          if (args.length === 0) throw new RuntimeError("too few arguments to function 'random'", e);
          const [lo, hi] = args.length === 1 ? [0, toInt(args[0])] : [toInt(args[0]), toInt(args[1])];
          return hi <= lo ? lo : lo + Math.floor(Math.random() * (hi - lo));
        }
        case "randomSeed": return;
        case "map": need(5); {
          const [x, a, b, c, d] = args.map(toInt);
          if (b === a) throw new RuntimeError("map(): input range is empty", e);
          return Math.trunc((x - a) * (d - c) / (b - a) + c);
        }
        case "constrain": need(3); return Math.min(Math.max(args[0], args[1]), args[2]);
        case "min": need(2); return Math.min(args[0], args[1]);
        case "max": need(2); return Math.max(args[0], args[1]);
        case "abs": case "fabs": need(1); return Math.abs(args[0]);
        case "sqrt": need(1); return Math.sqrt(args[0]);
        case "pow": need(2); return Math.pow(args[0], args[1]);
        case "sin": case "cos": case "tan": case "log": case "exp": case "floor": case "ceil": case "round":
          need(1); return Math[name](args[0]);
        case "atan2": need(2); return Math.atan2(args[0], args[1]);
        case "tone": need(2); board.tone(toInt(args[0]), toInt(args[1])); return;
        case "noTone": need(1); board.tone(toInt(args[0]), 0); return;
        case "String": return args.length ? (typeof args[0] === "string" ? args[0] : fmtNum(args[0], isFloatExpr(e.args[0], env), args[1])) : "";
        case "int": case "long": case "byte": return toInt(args[0]);
        case "float": case "double": return Number(args[0]);
        case "bool": return args[0] ? 1 : 0;
        case "strlen": need(1); return String(args[0]).length;
      }
      throw new RuntimeError(`'${name}' was not declared in this scope`, e.callee);
    }

    function* serialCall(name, args, e, env) {
      const fmt = (k) => {
        if (!args.length) return "";
        const v = args[0];
        if (typeof v === "string") return v;
        const isF = isFloatExpr(e.args[0], env) || !Number.isInteger(v);
        if (args.length > 1 && !isF) return fmtNum(v, false, toInt(args[1]));
        return fmtNum(v, isF, 10, args.length > 1 ? toInt(args[1]) : 2);
      };
      switch (name) {
        case "begin": board.serialBegin(toInt(args[0] || 9600)); return;
        case "print": board.serialWrite(fmt()); return;
        case "println": board.serialWrite(fmt() + "\n"); return;
        case "write": board.serialWrite(typeof args[0] === "string" ? args[0] : String.fromCharCode(toInt(args[0]))); return;
        case "available": return 0;
        case "read": return -1;
        case "flush": case "end": return;
      }
      throw new RuntimeError(`'Serial' has no member named '${name}'`, e.callee);
    }

    function* run() {
      for (const d of program.defines) globals.set(d.name, { value: yield* evalE(d.expr, null), type: null, ready: true });
      for (const g of program.globals) yield* declare(g, null);
      const setup = program.funcs.get("setup");
      const loop = program.funcs.get("loop");
      if (!setup) throw new CompileError("undefined reference to 'setup'", 1, 1);
      if (!loop) throw new CompileError("undefined reference to 'loop'", 1, 1);
      yield* callUser(setup, [], { line: setup.line });
      for (;;) {
        yield* callUser(loop, [], { line: loop.line });
        yield 0;
      }
    }
    return run();
  }

  /* ---------------- UI ---------------- */
  const $ = (id) => document.getElementById(id);

  function init() {
    const root = $("playground");
    if (!root) return;
    const code = $("pg-code"), hl = $("pg-hl"), gutter = $("pg-gutter");
    const out = $("pg-serial"), banner = $("pg-banner"), statusEl = $("pg-status");
    const leds = $("pg-leds"), btn = $("pg-button"), pot = $("pg-pot"), potVal = $("pg-pot-val");
    const plot = $("pg-plot"), select = $("pg-example"), hint = $("pg-hint");
    const runBtn = $("pg-run"), stopBtn = $("pg-stop"), speed = $("pg-speed");
    const ctx = plot.getContext("2d");

    for (const [id, ex] of Object.entries(EXAMPLES)) {
      const o = document.createElement("option");
      o.value = id;
      o.textContent = ex.title;
      select.append(o);
    }

    /* editor: textarea over a highlighted <pre> */
    const KW = new Set("if else for while do return break continue switch case default const static void unsigned signed volatile".split(" "));
    const TY = new Set([...TYPES].filter((t) => !KW.has(t)));
    const BI = new Set(Object.keys(CONSTS).concat(["Serial", "pinMode", "digitalWrite", "digitalRead", "analogRead", "analogWrite", "delay", "millis", "micros", "map", "constrain", "random", "tone", "noTone"]));
    function paint() {
      const src = code.value;
      const frag = document.createDocumentFragment();
      const re = /(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')|(^[ \t]*#[^\n]*)|(\b0x[0-9a-fA-F]+\b|\b\d+(?:\.\d+)?f?\b)|([A-Za-z_]\w*)/gm;
      let last = 0, m;
      const add = (t, cls) => {
        if (!t) return;
        if (!cls) { frag.append(t); return; }
        const s = document.createElement("span");
        s.className = cls;
        s.textContent = t;
        frag.append(s);
      };
      while ((m = re.exec(src))) {
        add(src.slice(last, m.index));
        const [t, com, str, pp, num, id] = m;
        add(t, com ? "c-com" : str ? "c-str" : pp ? "c-pp" : num ? "c-num" : id ? (KW.has(id) ? "c-kw" : TY.has(id) ? "c-ty" : BI.has(id) ? "c-bi" : "") : "");
        last = m.index + t.length;
      }
      add(src.slice(last) + "\n");
      hl.replaceChildren(frag);
      const n = src.split("\n").length;
      gutter.textContent = Array.from({ length: n }, (_, i) => String(i + 1)).join("\n");
      markError(currentError);
    }
    function syncScroll() {
      hl.scrollTop = code.scrollTop;
      hl.scrollLeft = code.scrollLeft;
      gutter.scrollTop = code.scrollTop;
    }
    code.addEventListener("input", () => { paint(); clearError(); });
    code.addEventListener("scroll", syncScroll);
    code.addEventListener("keydown", (ev) => {
      if (ev.key === "Tab" && !ev.shiftKey && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
        ev.preventDefault();
        const { selectionStart: a, selectionEnd: b } = code;
        code.setRangeText("  ", a, b, "end");
        paint();
      } else if ((ev.ctrlKey || ev.metaKey) && ev.key === "Enter") {
        ev.preventDefault();
        start();
      } else if (ev.key === "Escape") {
        code.blur(); // let keyboard users leave the editor
      }
    });

    /* errors */
    let currentError = null;
    function clearError() {
      currentError = null;
      banner.hidden = true;
      banner.textContent = "";
      markError(null);
    }
    function showError(kind, e) {
      currentError = e.line ? { line: e.line, col: e.col || 1 } : null;
      banner.hidden = false;
      banner.textContent = "";
      const msg = document.createElement("span");
      msg.textContent = `✖ ${kind} ${e.line ? `[sketch.ino:${e.line}:${e.col || 1}] ` : ""}${e.message}`;
      banner.append(msg);
      if (e.line) {
        const jump = document.createElement("button");
        jump.type = "button";
        jump.textContent = "Jump to line";
        jump.addEventListener("click", () => jumpTo(e.line, e.col || 1));
        banner.append(jump);
      }
      markError(currentError);
    }
    function markError(err) {
      gutter.querySelectorAll("mark").forEach((m) => m.replaceWith(m.textContent));
      if (!err) return;
      const lines = gutter.textContent.split("\n");
      if (err.line > lines.length) return;
      const frag = document.createDocumentFragment();
      lines.forEach((l, i) => {
        if (i) frag.append("\n");
        if (i + 1 === err.line) {
          const m = document.createElement("mark");
          m.textContent = l;
          frag.append(m);
        } else frag.append(l);
      });
      gutter.replaceChildren(frag);
    }
    function jumpTo(line, col) {
      const lines = code.value.split("\n");
      let pos = 0;
      for (let i = 0; i < line - 1 && i < lines.length; i++) pos += lines[i].length + 1;
      pos += Math.min(col - 1, (lines[line - 1] || "").length);
      code.closest(".pg-editor-wrap").scrollIntoView({ block: "nearest", behavior: "smooth" });
      code.focus({ preventScroll: true });
      code.setSelectionRange(pos, pos);
      const lh = parseFloat(getComputedStyle(code).lineHeight) || 20;
      code.scrollTop = Math.max(0, (line - 4) * lh);
      syncScroll();
    }

    /* board */
    const pins = new Map(); // pin -> {mode, value, pwm}
    let buttonDown = false, potValue = Number(pot.value);
    let simTime = 0, serialText = "", baud = 0;
    const series = new Map(); // label -> number[]
    const MAX_POINTS = 240;

    const board = {
      now: () => simTime,
      pinMode(pin, mode) { const p = pins.get(pin) || { value: 0, pwm: null }; p.mode = mode; pins.set(pin, p); drawLeds(); },
      digitalWrite(pin, v) { const p = pins.get(pin) || { mode: 1 }; p.value = v; p.pwm = null; pins.set(pin, p); drawLeds(); },
      analogWrite(pin, v) { const p = pins.get(pin) || { mode: 1 }; p.pwm = v; p.value = v > 0 ? 1 : 0; pins.set(pin, p); drawLeds(); },
      digitalRead(pin) {
        if (pin === 2) {
          const p = pins.get(2);
          const pullup = p && p.mode === 2;
          return buttonDown ? 0 : pullup ? 1 : 0;
        }
        const p = pins.get(pin);
        return p ? p.value : 0;
      },
      analogRead(pin) {
        if (pin === 14 || pin === 0) return Math.round(potValue + (Math.random() - 0.5) * 6);
        return Math.floor(Math.random() * 8);
      },
      tone(pin, f) { const p = pins.get(pin) || { mode: 1 }; p.value = f > 0 ? 1 : 0; p.pwm = null; p.tone = f; pins.set(pin, p); drawLeds(); },
      serialBegin(b) { baud = b; statusLine(); },
      serialWrite(t) {
        serialText += t;
        if (serialText.length > 20000) serialText = serialText.slice(-15000);
        scheduleSerial();
        pending += t;
        let nl;
        while ((nl = pending.indexOf("\n")) >= 0) {
          plotLine(pending.slice(0, nl));
          pending = pending.slice(nl + 1);
        }
      },
    };
    let pending = "";

    function drawLeds() {
      const outPins = [...pins.entries()].filter(([, p]) => p.mode === 1).sort((a, b) => a[0] - b[0]);
      if (!outPins.length) outPins.push([13, { value: 0, pwm: null, mode: 1 }]);
      leds.replaceChildren(...outPins.map(([pin, p]) => {
        const d = document.createElement("div");
        d.className = "pg-led";
        const dot = document.createElement("span");
        dot.className = "dot";
        const level = p.pwm != null ? p.pwm / 255 : p.value ? 1 : 0;
        dot.style.opacity = String(0.15 + 0.85 * level);
        if (level > 0) dot.classList.add("on");
        const label = document.createElement("span");
        label.textContent = pin === 13 ? "13 (LED_BUILTIN)" : `pin ${pin}`;
        const val = document.createElement("small");
        val.textContent = p.tone ? `${p.tone} Hz` : p.pwm != null ? `PWM ${p.pwm}` : p.value ? "HIGH" : "LOW";
        d.append(dot, label, val);
        return d;
      }));
    }

    let serialQueued = false;
    function scheduleSerial() {
      if (serialQueued) return;
      serialQueued = true;
      requestAnimationFrame(() => {
        serialQueued = false;
        const lines = serialText.split("\n");
        out.textContent = lines.slice(-200).join("\n");
        out.scrollTop = out.scrollHeight;
      });
    }

    const COLORS = ["#2ec4b6", "#ffb454", "#5aa9ff", "#ff5c6c", "#b48cff", "#9be564"];
    function plotLine(line) {
      // "a:1 b:2", "1,2,3" or "42": the Arduino IDE plotter formats
      const parts = line.trim().split(/[\s,\t]+/).filter(Boolean);
      let idx = 0;
      for (const part of parts) {
        const m = /^(?:([A-Za-z_][\w-]*):)?(-?\d+(?:\.\d+)?)$/.exec(part);
        if (!m) continue;
        const key = m[1] || `value ${++idx}`;
        if (!series.has(key)) { if (series.size >= 6) continue; series.set(key, []); }
        const arr = series.get(key);
        arr.push(Number(m[2]));
        if (arr.length > MAX_POINTS) arr.shift();
      }
      drawPlot();
    }
    let plotQueued = false;
    function drawPlot() {
      if (plotQueued) return;
      plotQueued = true;
      requestAnimationFrame(() => {
        plotQueued = false;
        const dpr = window.devicePixelRatio || 1;
        const w = plot.clientWidth, h = plot.clientHeight;
        if (plot.width !== Math.round(w * dpr)) { plot.width = Math.round(w * dpr); plot.height = Math.round(h * dpr); }
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, w, h);
        const all = [...series.values()].flat();
        if (!all.length) {
          ctx.fillStyle = getComputedStyle(plot).color;
          ctx.font = "12px system-ui, sans-serif";
          ctx.fillText("Print numbers with Serial.println() to plot them", 10, h / 2);
          return;
        }
        let lo = Math.min(...all), hi = Math.max(...all);
        if (hi === lo) { hi += 1; lo -= 1; }
        const pad = 18;
        ctx.strokeStyle = "rgba(128,128,128,.25)";
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(0, pad); ctx.lineTo(w, pad); ctx.moveTo(0, h - 6); ctx.lineTo(w, h - 6);
        ctx.stroke();
        ctx.fillStyle = getComputedStyle(plot).color;
        ctx.font = "11px ui-monospace, monospace";
        ctx.fillText(String(+hi.toFixed(2)), 4, pad - 4);
        ctx.fillText(String(+lo.toFixed(2)), 4, h - 9);
        let i = 0, lx = 60;
        for (const [key, arr] of series) {
          const color = COLORS[i++ % COLORS.length];
          ctx.strokeStyle = color;
          ctx.lineWidth = 1.6;
          ctx.beginPath();
          arr.forEach((v, k) => {
            const x = (k / (MAX_POINTS - 1)) * w;
            const y = pad + (1 - (v - lo) / (hi - lo)) * (h - pad - 6);
            if (k) ctx.lineTo(x, y); else ctx.moveTo(x, y);
          });
          ctx.stroke();
          ctx.fillStyle = color;
          ctx.fillText(`● ${key}`, lx, pad - 4);
          lx += ctx.measureText(`● ${key}`).width + 14;
        }
      });
    }

    btn.addEventListener("pointerdown", () => { buttonDown = true; btn.classList.add("down"); });
    for (const ev of ["pointerup", "pointerleave", "pointercancel"]) btn.addEventListener(ev, () => { buttonDown = false; btn.classList.remove("down"); });
    btn.addEventListener("keydown", (ev) => { if (ev.key === " " || ev.key === "Enter") { ev.preventDefault(); buttonDown = true; btn.classList.add("down"); } });
    btn.addEventListener("keyup", () => { buttonDown = false; btn.classList.remove("down"); });
    pot.addEventListener("input", () => { potValue = Number(pot.value); potVal.textContent = pot.value; });

    /* run loop: virtual time, scaled by the speed select */
    let gen = null, timer = 0, running = false;
    // Busy loops (no delay()) follow the wall clock, so millis() keeps real pace.
    let anchorSim = 0, anchorReal = 0;
    function statusLine(text) {
      statusEl.textContent = text || (running ? `running · t = ${(simTime / 1000).toFixed(1)} s${baud ? ` · ${baud} baud` : ""}` : "stopped");
    }
    function stop(text) {
      running = false;
      clearTimeout(timer);
      gen = null;
      runBtn.textContent = "▶ Run";
      stopBtn.disabled = true;
      statusLine(text);
    }
    function reset() {
      pins.clear();
      series.clear();
      serialText = ""; pending = "";
      out.textContent = "";
      simTime = 0; baud = 0;
      drawLeds(); drawPlot();
    }
    function start() {
      stop();
      clearError();
      reset();
      let program;
      try {
        program = parse(lex(code.value));
      } catch (e) {
        if (e instanceof CompileError) { showError("ERROR", e); statusLine("compile error"); return; }
        throw e;
      }
      gen = makeVM(program, board);
      running = true;
      runBtn.textContent = "↻ Restart";
      stopBtn.disabled = false;
      tick();
    }
    function tick() {
      if (!running || !gen) return;
      const factor = Number(speed.value) || 1;
      anchorSim = simTime;
      anchorReal = performance.now();
      const sliceEnd = performance.now() + 12;
      try {
        while (performance.now() < sliceEnd) {
          const r = gen.next();
          if (r.done) { stop("finished"); return; }
          const ms = r.value || 0;
          if (ms > 0) {
            simTime += ms;
            statusLine();
            timer = setTimeout(tick, ms / factor);
            return;
          }
          simTime = Math.max(simTime + 0.001, anchorSim + (performance.now() - anchorReal) * factor);
        }
      } catch (e) {
        if (e instanceof RuntimeError || e instanceof CompileError) {
          showError(e instanceof CompileError ? "ERROR" : "RUNTIME", e);
          stop("stopped on an error");
          return;
        }
        stop("stopped");
        throw e;
      }
      statusLine();
      timer = setTimeout(tick, 0);
    }
    runBtn.addEventListener("click", start);
    stopBtn.addEventListener("click", () => stop());
    $("pg-clear").addEventListener("click", () => { serialText = ""; out.textContent = ""; series.clear(); drawPlot(); });
    $("pg-copy").addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(code.value); $("pg-copy").textContent = "Copied"; } catch (_) { $("pg-copy").textContent = "Copy failed"; }
      setTimeout(() => { $("pg-copy").textContent = "Copy sketch"; }, 1400);
    });
    function load(id) {
      const ex = EXAMPLES[id] || EXAMPLES.blink;
      stop();
      reset();
      clearError();
      code.value = ex.code;
      hint.textContent = ex.hint;
      paint();
      code.scrollTop = 0;
      syncScroll();
    }
    select.addEventListener("change", () => load(select.value));
    document.addEventListener("visibilitychange", () => {
      if (document.hidden && running) { clearTimeout(timer); }
      else if (!document.hidden && running) tick();
    });
    window.addEventListener("resize", drawPlot);

    load("blink");
    statusLine();
    // run on first sight, so the board is alive without a click
    const io = "IntersectionObserver" in window ? new IntersectionObserver((entries) => {
      if (entries.some((x) => x.isIntersecting)) { io.disconnect(); if (!gen && !currentError) start(); }
    }, { threshold: 0.3 }) : null;
    if (io) io.observe(root);
  }

  // exposed for the self-test page/console only
  window.lowlvlPlayground = { lex, parse, makeVM, CompileError, RuntimeError, EXAMPLES };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
