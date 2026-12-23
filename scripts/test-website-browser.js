#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Headless regression checks for the website, Wiki, and shared offline translator.
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const path = require("node:path");
const { chromium } = require("playwright");

const WEB_ROOT = path.resolve(__dirname, "..", "website");
const LANGUAGES = ["en", "es", "pt", "fr", "de", "ja", "zh", "ko"];
const NAMES = {
  en: "English", es: "Español", pt: "Português", fr: "Français",
  de: "Deutsch", ja: "日本語", zh: "中文", ko: "한국어",
};
const TRANSLATED = {
  es: { main: "Pruébalo en tu navegador", wiki: "Te damos la bienvenida a la wiki de lowlvl-cli" },
  pt: { main: "Experimente no navegador", wiki: "Bem-vindo à wiki do lowlvl-cli" },
  fr: { main: "Essayez-le dans votre navigateur", wiki: "Bienvenue sur le wiki lowlvl-cli" },
  de: { main: "Im Browser ausprobieren", wiki: "Willkommen im lowlvl-cli-Wiki" },
  ja: { main: "ブラウザーで試す", wiki: "lowlvl-cli Wiki へようこそ" },
  zh: { main: "在浏览器中试用", wiki: "欢迎访问 lowlvl-cli Wiki" },
  ko: { main: "브라우저에서 사용해 보기", wiki: "lowlvl-cli 위키에 오신 것을 환영합니다" },
};

function contentType(file) {
  return ({
    ".css": "text/css; charset=utf-8",
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".png":"image/png",
    ".svg": "image/svg+xml",
  })[path.extname(file)] || "application/octet-stream";
}

function startServer() {
  const server = http.createServer((request, response) => {
    let pathname;
    try { pathname = decodeURIComponent(new URL(request.url, "http://localhost").pathname); }
    catch (_) { response.writeHead(400).end(); return; }
    if (pathname === "/lowlvl-cli" || pathname.startsWith("/lowlvl-cli/")) {
      pathname = pathname.slice("/lowlvl-cli".length) || "/";
    }
    const relative = pathname.replace(/^\/+/, "");
    const target = pathname.endsWith("/") ? path.join(relative, "index.html") : relative || "index.html";
    const file = path.resolve(WEB_ROOT, target);
    if (!file.startsWith(`${WEB_ROOT}${path.sep}`) && file !== path.join(WEB_ROOT, "index.html")) {
      response.writeHead(403).end();
      return;
    }
    fs.readFile(file, (error, data) => {
      if (error) { response.writeHead(error.code === "ENOENT" ? 404 : 500).end(); return; }
      response.writeHead(200, { "Content-Type": contentType(file), "Cache-Control": "no-store" });
      response.end(data);
    });
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => {
    resolve({ server, origin: `http://127.0.0.1:${server.address().port}` });
  }));
}

async function setLanguage(page, lang) {
  await page.locator("#translate-btn").click();
  await page.locator(`[data-translate="${lang}"]`).click();
  await page.waitForFunction((code) => document.documentElement.lang === code, lang);
}

async function checkImages(page) {
  // Lazy images may not have started yet: ask for them all and wait.
  const broken = await page.locator("img").evaluateAll(async (images) => {
    const loaded = (image) => new Promise((resolve) => {
      image.loading = "eager";
      const done = () => resolve(image.naturalWidth > 0);
      if (image.complete) return done();
      image.addEventListener("load", done, { once: true });
      image.addEventListener("error", done, { once: true });
      setTimeout(done, 15000);
    });
    const ok = await Promise.all(images.map(loaded));
    return images.filter((_, i) => !ok[i]).map((image) => image.src);
  });
  assert.deepEqual(broken, [], "screenshots and icons must load");
}

async function verifyTranslationPage(browser, origin, prefix, pageName, viewport) {
  const isWiki = pageName === "wiki";
  const page = await browser.newPage({ viewport });
  const errors = watchErrors(page);
  page.on("request", r => {
    if (/^https?:/.test(r.url()) && new URL(r.url()).origin !== origin) errors.push("external request");
  });
  const route = isWiki ? `${prefix}/wiki/` : `${prefix}/`;
  await page.goto(`${origin}${route}`);
  await page.waitForFunction(() => window.lowlvlI18n && document.getElementById("translate-btn"));
  const codeBefore = isWiki ? "" : await page.locator("#st-code").inputValue();
  const snippetBefore = isWiki ? "" : await page.locator("#ex-toml").innerText();

  for (const lang of LANGUAGES) {
    await setLanguage(page, lang);
    await checkWidth(page);
    assert.equal(await page.locator("#translate-label").innerText(), NAMES[lang]);
    assert.equal(await page.evaluate(() => document.documentElement.lang), lang);
    assert.equal(await page.evaluate(() => localStorage.getItem("lowlvl_lang")), lang);
    const url = new URL(page.url());
    assert.equal(url.origin, origin);
    assert.equal(url.pathname, route);
    assert.equal(url.searchParams.get("lang"), lang === "en" ? null : lang);
    if (lang !== "en") {
      const selector = isWiki ? "#content h1" : "#playground h2";
      assert.equal((await page.locator(selector).innerText()).trim(), TRANSLATED[lang][pageName]);
    }
    if (isWiki) {
      const groups = page.locator(".sidebar details");
      const bundle = JSON.parse(fs.readFileSync(path.join(WEB_ROOT,"assets","i18n",lang+".json")));
      const labels = ["Start Here","Installation","Guided Learning","Ready to Build","First Signals (Digital I/O)","Sensing & Live Telemetry","Real-World Embedded Workflows","Signals, Memory & Hardware Design","Advanced Systems","Learning Roadmap","Electronics Foundations & Bench Mastery","Digital Logic & Embedded C/C++","Microcontrollers & Arduino","Interfacing & Protocols","Processors & RISC-V","Firmware Architecture & Capstone","Reference & Extra Labs","Using lowlvl-cli","Editions & Interface","Boards & Hardware","Packages & Storage","Diagnostics & Benchmarks","C/C++ & RTOS","Support","Policy"];
      assert.equal(await groups.count(), labels.length);
      await groups.evaluateAll(nodes => nodes.forEach(node => { node.open = true; }));
      assert.deepEqual(await page.locator(".sidebar summary").allTextContents(), labels.map(s => bundle.strings[s]));
      await checkWidth(page);
    }
    if (!isWiki) {
      const {studio} = JSON.parse(fs.readFileSync(path.join(WEB_ROOT,"assets","i18n",lang+".json"),"utf8"));
      assert.equal(await page.locator("#rgb-9").textContent(),studio.Red);
      assert.equal(await page.locator("#st-home [data-tile='2']").textContent(),studio["Preferences"]);
      assert.equal(await page.locator("#st-code").inputValue(), codeBefore, "editor contents changed during language selection");
      assert.equal(await page.locator("#ex-toml").innerText(), snippetBefore, "a code example was translated");
      assert.equal(await page.locator("#st-code").evaluate((el) => el.getAttribute("translate")), "no");
    }
  }
  await checkImages(page);
  assert.deepEqual(errors, [], `${pageName} page emitted browser errors`);
  await page.close();
}

// Every source string on a Wiki page has a translation in every bundle, code
// blocks and commands stay byte-for-byte, and the page still loads cleanly.
async function verifyWikiCoverage(browser, origin, prefix, route, viewport) {
  const page = await browser.newPage({ viewport });
  const errors = watchErrors(page);
  const url = `${origin}${prefix}${route}`;
  // Sorted: translations may reorder inline <code> within a sentence, never change it.
  const codeText = () => page.$$eval("pre, code, kbd", (els) => els.map((el) => el.textContent).sort());
  await page.goto(url);
  await page.waitForFunction(() => window.lowlvlI18n && document.documentElement.lang === "en");
  const codeBefore = await codeText();
  const titleBefore = await page.title();
  const h1Before = (await page.locator("#content h1").innerText()).trim();
  const keys = await page.evaluate(() => window.lowlvlI18n.keys());
  assert.ok(keys.length > 10, `${route}: expected translatable text, found ${keys.length} strings`);
  assert.ok(codeBefore.length > 0, `${route}: expected code blocks`);
  // Lessons stay in English in every language.
  const prose = () => page.locator("#content [lang=en]").evaluateAll((els) => els.map((el) => el.textContent));
  const lesson = /roadmap\/level-|learn\/\d/.test(route) ? await prose() : null;

  for (const lang of LANGUAGES.filter((code) => code !== "en")) {
    const bundle = JSON.parse(fs.readFileSync(path.join(WEB_ROOT, "assets", "i18n", `${lang}.json`), "utf8"));
    const missing = keys.filter((key) => !(key in bundle.strings));
    assert.deepEqual(missing, [], `${route}: ${lang} bundle lacks strings`);
    await page.goto(`${url}?lang=${lang}`);
    await page.waitForFunction((code) => document.documentElement.lang === code, lang);
    await page.waitForFunction((h1) => document.querySelector("#content h1").innerText.trim() !== h1, h1Before);
    await checkWidth(page);
    await checkImages(page);
    assert.equal(await page.title(), bundle.strings[titleBefore], `${route}: ${lang} title not translated`);
    assert.deepEqual(await codeText(), codeBefore, `${route}: ${lang} changed a code block`);
    if (lesson !== null) {
      assert.ok(lesson.length);
      assert.deepEqual(await prose(), lesson, `${route}: ${lang} changed an English-only lesson`);
      assert.ok(await page.locator(".english-only").isVisible(), `${route}: ${lang} does not say that the lesson is in English`);
    }
  }
  await checkImages(page);
  assert.deepEqual(errors, [], `${route} emitted browser errors`);
  await page.close();
}

function watchErrors(page) {
  const errors = [];
  page.on("pageerror", (error) => errors.push(`uncaught: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(`console: ${message.text()}`);
  });
  return errors;
}

async function checkWidth(page) {
  const extra = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  assert.ok(extra <= 0, `${page.url()} overflows by ${extra}px at ${page.viewportSize().width}`);
}

async function verifyImages(browser, origin) {
  const page = await browser.newPage();
  await page.goto(`${origin}/`);
  for(const width of [390,1440]) {
    await page.setViewportSize({width,height:900});
    for(const colorScheme of ["light","dark"]) {
      await page.emulateMedia({colorScheme});
      const fits=await page.locator(".brand-card .arduino-mark").first().evaluate(svg=>{
        const box=svg.querySelector("path").getBBox(), margin=parseFloat(getComputedStyle(svg).strokeWidth)/2;
        return svg.clientWidth>0 && svg.clientHeight>0 && svg.getAttribute("viewBox")==="0 0 48 28" &&
          margin>=1.1 && margin<=1.25 && box.x>=margin && box.y>=margin &&
          box.x+box.width+margin<=48 && box.y+box.height+margin<=28;
      });
      assert.ok(fits,`Arduino logo clipping at ${width}px (${colorScheme})`);
    }
  }
  const files = new Set();
  for (const name of fs.readdirSync(WEB_ROOT,{recursive:true})) {
    if(!name.endsWith(".html"))continue;
    const html=fs.readFileSync(path.join(WEB_ROOT,name),"utf8");
    for(const [,src] of html.matchAll(/<img\b[^>]*\bsrc="([^"]+)"/g))
      files.add(path.resolve(WEB_ROOT,path.dirname(name),src));
  }
  const readme=fs.readFileSync(path.join(WEB_ROOT,"../README.md"),"utf8");
  for (const match of readme.matchAll(/<img\b[^>]*\bsrc="([^"]+)"|!\[[^\]]*\]\(([^)]+)\)/g))
    files.add(path.resolve(WEB_ROOT,"..",match[1]||match[2]));
  for(const file of files){
    assert.ok(fs.existsSync(file),file);
    // Screenshots are crisp 2× PNG captures: a stretched SVG or a broken image fails the build.
    if(/[\\/]screenshots[\\/]/.test(file))assert.ok(file.endsWith(".png"),"screenshot must be a PNG: "+file);
    const png=file.endsWith(".png");
    const src=`data:image/${png?"png":"svg+xml"};base64,${fs.readFileSync(file).toString("base64")}`;
    const [w,h]=await page.evaluate(async url=>{
      const img=new Image();img.src=url;await img.decode();return [img.naturalWidth,img.naturalHeight];
    },src);
    assert.ok(w>0&&h>0,file);
    // lowlvl-desktop renders: 152×42 cells of its own 2× CPU font grid.
    // lowlvl-sim captures: a 1360×840 window rendered headlessly at 2×.
    if(png)assert.deepEqual([w,h],/[\\/]desktop[\\/]/.test(file)?[2736,1470]:/[\\/]sim[\\/]/.test(file)?[2720,1680]:[3080,1552],file);
  }
  for(const route of ["/","/wiki/hardware/boards-drivers/"]){
    await page.goto(origin+route);
    for(const width of [375,768,1440,3440]) {
      await page.setViewportSize({width,height:920});
      const cards=page.locator(".brand-card");
      assert.equal(await cards.count(),7);
      assert.ok(await cards.evaluateAll(nodes=>nodes.every(n=>n.querySelector("svg path")&&n.querySelector("li")&&n.scrollWidth<=n.clientWidth+1)));
      await checkWidth(page);
    }
  }
  await page.close();
}

async function verifyModules(page) {
  const click=selector=>page.locator(selector).click({timeout:5000});
  const tab=n=>click(`#st-tabs [data-win="${n}"]`);
  const act=id=>click(`.t-win:not([hidden]) [data-do="${id}"]`);
  await tab(1);
  const m=await page.evaluate(()=>window.lowlvlManifest);
  assert.ok((await page.locator("#st-home").innerText()).includes("v"+m.version));
  assert.deepEqual(await page.locator(".dash-grid section:first-child button").allTextContents(),m.quick);
  assert.deepEqual((await page.locator(".dash-grid section:last-child button").allTextContents()).slice(-3),["Import .ini","Shortcuts","Env Doctor"]);
  assert.equal(await page.locator('[data-tile="8"]').innerText(),"Library & Pkg Mgr");
  assert.ok(await page.evaluate(()=>[2,8].every(i=>getComputedStyle(document.querySelector(`[data-tile="${i}"]`)).color===getComputedStyle(document.querySelector('[data-tile="0"]')).color)));
  await click('[data-tile="7"]');
  // The Boards Manager opens on My Boards; [A] browses every platform board.
  assert.equal(await page.locator("#st-modal .mb-title").innerText(),"My Boards (4)");
  assert.equal(await page.locator("#st-modal .catalog button").count(),4);
  assert.match(await page.locator("#st-modal section").innerText(),/XIAO-ESP32-S3[\s\S]*Connected/);
  await click("#mb-all");
  assert.equal(await page.locator("#st-modal .catalog button").count(),12);
  await click("#mb-all");
  assert.equal(await page.locator("#st-modal .catalog button").count(),4);
  // Storage & Cleanup: toggle a category, then Clean asks [Y] / [N] first.
  await click("#mb-clean");
  assert.match(await page.locator("#st-total").innerText(),/Selected: 8\.9 GB/);
  await click('[data-cat="2"]');
  await click("#st-clean");
  assert.match(await page.locator("#st-total").innerText(),/This cannot be undone/);
  await click("#st-no");
  await click("#local-close");
  await page.fill("#st-modal input","ESP32");
  // 4 built-in boards plus the matching 3rd-party platforms (lookup only, from the shared catalog).
  const thirdParty=await page.locator("#st-modal .catalog button").allTextContents();
  assert.ok(thirdParty.length>4&&thirdParty.includes("Espressif ESP32 (esp32)"),thirdParty.join());
  await page.locator('#st-modal .catalog button',{hasText:"Espressif ESP32 (esp32)"}).click();
  assert.match(await page.locator("#st-modal section").innerText(),/\[3RD-PARTY\][\s\S]*esp32:esp32/);
  await page.locator("#st-modal input").focus();
  await page.keyboard.press("Escape");
  assert.ok(await page.locator("#st-modal").isVisible());
  await page.keyboard.press("Escape");
  await tab(2);
  await act("examples");
  await page.fill(".local-preview input","SineAndCosinePlot");
  await page.keyboard.press("Enter");
  const current=page.locator('#files [data-do^="file-"][aria-pressed="true"]');
  assert.match(await current.innerText(),/SineAndCosinePlot\.ino \[Example\]$/);
  await act("verify");
  await page.keyboard.press("Enter");
  assert.match(await page.locator("#console").textContent(),/SineAndCosinePlot\.ino/);
  await act("save");
  await page.fill(".local-preview input","waves");
  await page.keyboard.press("Enter");
  assert.match(await page.locator("#files").textContent(),/waves\.ino/);
  // The [Mode: …] badge switches Arduino / C/C++ / RTOS, like Code Studio.
  assert.match(await page.locator('[data-do="mode"]').innerText(),/\[Mode: Arduino\]/);
  await act("mode");
  assert.equal(await page.locator("#st-modal [data-choice]").count(),7);
  await page.keyboard.press("2");
  assert.match(await page.locator('[data-do="mode"]').innerText(),/\[Mode: C\+\+17 · CMake\]/);
  await act("mode");await click('#st-modal [data-choice="6"]');
  assert.match(await page.locator('[data-do="mode"]').innerText(),/\[Mode: Arduino\]/);
  await act("file-blink");
  await page.keyboard.press("Alt+n");
  await page.keyboard.press("Alt+w");
  assert.equal(await page.locator('#st-tabs [data-win="2"]').getAttribute("aria-selected"),"true");
  await act("file-blink");
  await act("select-board");
  await page.fill("#st-modal input","esp32:esp32:esp32s3");
  assert.equal(await page.locator("#st-modal .catalog button").count(),1);
  await page.keyboard.press("Enter");
  assert.match(await page.locator("#st-status").textContent(),/ESP32S3 Dev Module/);
  await page.keyboard.press("Alt+p");
  await page.waitForSelector("[data-choice]");
  await page.keyboard.press("1");
  assert.ok(await page.locator("#studio-plot").isVisible());
  await page.keyboard.press("Alt+s");
  assert.ok(await page.locator("#studio-plot").isHidden());
  await act("verify"); await page.keyboard.press("Enter");
  assert.match(await page.locator("#console").textContent(),/Blink.ino/i);
  assert.match(await page.locator("#files").textContent(),/Ctrl\+S|Cmd\+S/);
  await tab(6);
  assert.ok(await page.locator("#panel-6 aside button:focus").count());
  await page.keyboard.press("ArrowDown");
  const preview=await page.locator("#panel-6 section").innerText();
  await page.keyboard.press("ArrowRight");
  assert.ok(await page.locator("#panel-6 section button:focus").count());
  await page.keyboard.press("ArrowLeft");
  assert.equal(await page.locator("#panel-6 section").innerText(),preview);
  await page.keyboard.press("ArrowUp");
  await act("group-2");
  await act("plot");
  for(const n of [6,6,2,1]){
    await page.waitForTimeout(420);
    await page.keyboard.press("Escape");
    assert.equal(await page.locator(`#st-tabs [data-win="${n}"]`).getAttribute("aria-selected"),"true");
  }
  // Env Doctor card → Preferences › Environment; Library & Pkg Mgr card → tab 5.
  await click('[data-tile="14"]');
  assert.equal(await page.locator('#st-tabs [data-win="6"]').getAttribute("aria-selected"),"true");
  assert.match(await page.locator("#panel-6 section").innerText(),/Environment Doctor/);
  await act("group-0");
  await tab(1);await click('[data-tile="8"]');
  assert.match(await page.locator("#st-tools").innerText(),/Libs & Pkgs/);
  assert.match(await page.locator("#tool-panel").innerText(),/\[1: Libraries\][\s\S]*ArduinoJson[\s\S]*\[ARDUINO INDEX\]/);
  // Search the starter catalog, inspect the Details grid, then cancel and confirm the [Y]/[N] prompt.
  await page.fill("#tool-panel input","fastled");
  assert.equal(await page.locator('#tool-panel aside [data-do^="lib-"]').count(),1);
  assert.match(await page.locator("#tool-panel section").innerText(),/Daniel Garcia[\s\S]*#include <FastLED\.h>/);
  await act("lib-install");await page.waitForSelector("#yn-no");
  await page.keyboard.press("n");
  assert.match(await page.locator("#console").textContent(),/Nothing was downloaded/);
  assert.doesNotMatch(await page.locator("#tool-panel aside").innerText(),/✓/);
  await act("lib-install");await click("#yn-yes");
  assert.match(await page.locator("#tool-panel aside").innerText(),/FastLED · ✓/);
  await page.fill("#tool-panel input","");
  await page.locator("#st-term").focus();
  await page.keyboard.press("Tab");
  assert.equal(await page.locator('[data-do="section-packages"]').getAttribute("aria-pressed"),"true");
  assert.equal(await page.locator('#tool-panel aside [data-do^="pkg-"]').count(),m.packages.length+m.boards.length);
  await act("section-libraries");await act("section-packages");
  // [3: RTOS]: the bundled board catalog, MMU rule and New RTOS Project.
  await act("section-rtos");
  assert.equal(await page.locator('[data-do="section-rtos"]').getAttribute("aria-pressed"),"true");
  assert.equal(await page.locator('#tool-panel [data-do^="rtos-"]:not([data-do="rtos-filter"]):not([data-do="rtos-new"])').count(),m.rtos.length);
  await act("rtos-0");
  assert.match(await page.locator("#tool-panel").innerText(),/XIAO ESP32-C6[\s\S]*✕ QNX[\s\S]*memory management unit/);
  await act("rtos-filter");
  assert.match(await page.locator('[data-do="rtos-filter"]').innerText(),/RTOS: FreeRTOS/);
  await act("rtos-new");
  assert.match(await page.locator("#console").textContent(),/\[Mode: (FreeRTOS|Zephyr) · /);
  await act("rtos-filter");await act("rtos-filter");await act("rtos-filter");await act("rtos-filter");
  assert.match(await page.locator('[data-do="rtos-filter"]').innerText(),/RTOS: all/);
  await act("section-packages");
  for (let i=0;i<2;i++) {
    const unlocked=page.locator(`#st-tabs [data-win="${i+7}"]`);
    assert.ok(await unlocked.isHidden());
    await act("pkg-"+i);
    const ram=async()=> (await page.locator("#st-meter").innerText()).split("RAM").at(-1);
    assert.match(await ram(),/\[█░░░░\] 9\.\d MB/,"the RAM bar uses the app's 64 MB scale");
    const before=await ram();
    await act("install");assert.ok(await unlocked.isHidden(),"nothing installs before [Y]");
    await click("#yn-yes");assert.ok(await unlocked.isVisible());assert.notEqual(await ram(),before);
    await tab(i+7);await act(i?"bit-3":"step");await tab(5);
    await act("install");assert.ok(await unlocked.isHidden());
  }
  // Third-party board platforms are listed after the packages and install through the same prompt.
  await page.fill("#tool-panel input","xiao nrf52");
  assert.match(await page.locator("#tool-panel aside").innerText(),/Seeed nRF52 Boards · \[3RD-PARTY\]/);
  await act("pkg-0");assert.match(await page.locator("#tool-panel section").innerText(),/Seeeduino:nrf52/);
  await act("board-install");await page.keyboard.press("Escape");
  await page.fill("#tool-panel input","");
  await tab(6);
  for(const [i,label] of [[4,"Environment Doctor"],[5,"Check Update"],[2,"Braille Plotter"]]){
    await act("group-"+i);assert.ok((await page.locator("#panel-6 section").innerText()).includes(label));
  }
  await act("group-5");
  assert.match(await page.locator("#panel-6 section").innerText(),/Show update changelog on restart[\s\S]*Create Desktop Icon/);
  await act("whats-new");
  assert.match(await page.locator("#st-modal").innerText(),/Updated to lowlvl-cli v\d+\.\d+\.\d+ — What's New\n\S[\s\S]*\n• /);
  await page.keyboard.press("d");
  assert.equal(await page.locator('[data-do="changelog-pref"]').getAttribute("aria-pressed"),"false");
  await act("changelog-pref");
  await act("group-4");
  await act("board-interval");
  assert.match(await page.locator('[data-do="board-interval"]').innerText(),/24 h/);
  await act("board-now");
  await page.waitForSelector("#fw-h");
  await page.keyboard.press("n");
  assert.match(await page.locator("#panel-6").innerText(),/update available/);
  await act("board-auto");
  await page.waitForSelector("#fw-h");
  await page.keyboard.press("y");
  await page.waitForSelector("#st-modal pre");
  await page.waitForSelector('.board-state[data-current="true"]');
  await tab(6);
  await act("group-2");
  await act("advanced");await act("plot");
  await tab(2);await act("file-sensor");await act("split");
  assert.ok((await page.locator("#other-file").innerText()).includes("#pragma once"));
  await click("#st-run"); await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.getElementById("console").textContent.includes("2 tests · exit 0"), null, {timeout:8000});
  await tab(2);
  await page.fill("#st-code","int main() {return 0;}");
  assert.match(await page.locator("#files").innerText(),/●/);
  await page.keyboard.press("Control+s");
  assert.doesNotMatch(await page.locator("#files").innerText(),/●/);
  await act("split");await tab(1);
}


async function checkStudio(page) {
  const click = selector => page.locator(selector).click();
  const key = name => page.keyboard.press(name);
  const tab = n => click(`#st-tabs [data-win="${n}"]`);
  const tile = n => `#st-home [data-tile="${n}"]`;
  await page.locator("#bench-switch").scrollIntoViewIfNeeded();
  assert.equal(await page.getByRole("button", { name: /replay animation/i }).count(), 0);
  const sizes = new Set(), widths = new Set(), sources = new Set();
  for (const [os, target, suffix] of [["macos","apple-darwin","macOS_arm64.dmg"],
    ["windows","pc-windows-msvc","Windows_64bit.exe"],["linux","linux-musl","Linux_64bit.AppImage"]]) {
    await click(`button[data-os="${os}"]`);
    const hardware = await page.locator("#hardware").textContent();
    assert.ok(hardware.includes("bench-"+os));
    assert.equal(await page.locator("#stat-frame").textContent(), "Pending local run");
    assert.equal(await page.locator("#stat-download").textContent(), await page.locator("#b-ours-v").textContent());
    await click('button[data-os="cargo"]');
    assert.equal(await page.locator("#hardware").textContent(), hardware);
    await click(`[data-platform="${os}"]`);
    assert.equal(await page.locator(`button[data-os="${os}"]`).getAttribute("aria-selected"), "true");
    await page.waitForFunction(() => document.querySelector("#b-ours").style.getPropertyValue("--w"));
    const source = await page.locator("#bench-src").textContent();
    assert.ok(source.includes(target) && source.includes(suffix),source);
    assert.match(await page.locator("#bench-factor").textContent(), /\d+×/);
    sources.add(source);
    sizes.add(await page.locator("#b-ours-v").textContent());
    widths.add(await page.locator("#b-ours").evaluate(el => el.style.getPropertyValue("--w")));
    assert.match(await page.locator("#b-ide-v").textContent(), /MB/);
  }
  for (const set of [sizes,widths,sources]) assert.equal(set.size,3);
  await tab(1);
  await page.locator(tile(7)).focus();
  for (const [direction,id] of [["Down",9],["Down",11],["Down",12],["Right",13],["Right",14],
    ["Up",16],["Left",15],["Up",10],["Up",8],["Left",7]]) {
    await key("Arrow"+direction);
    assert.equal(await page.evaluate(() => document.activeElement.dataset.tile), String(id));
  }
  // the Circuit Simulator tile shows how a linked lowlvl-sim appears
  await click(tile(16));
  const sim = await page.locator("#st-modal").textContent();
  assert.ok(sim.includes("[SIM] Arduino Uno") && sim.includes("sim://127.0.0.1"), sim);
  await click("#local-close");
  assert.equal(await page.locator("#st-modal").isHidden(), true);
  await click(tile(9));
  await tab(4);
  for (const n of [3,1]) {
    await page.waitForTimeout(420);
    await key("Escape");
    assert.equal(await page.locator(`#st-tabs [data-win="${n}"]`).getAttribute("aria-selected"),"true");
  }
  const bg = () => page.locator("#st-term").evaluate(el => getComputedStyle(el).backgroundColor);
  const initial = await bg();
  await click(tile(2));
  await click('[data-do="group-1"]');
  await click('[data-do="theme"]');
  assert.equal(await page.locator("#picker [data-theme-index]").count(),JSON.parse(fs.readFileSync(path.join(WEB_ROOT,"assets","themes.json"),"utf8")).length);
  await key("ArrowDown");
  assert.notEqual(await bg(),initial);
  await key("Escape");
  assert.equal(await bg(),initial);
  await key("F1"); await key("Enter"); await key("ArrowDown"); await key("Enter");
  assert.notEqual(await bg(),initial);
  for (const mode of ["numbers","off","bar"]) {
    await click("#st-meter");
    assert.equal(await page.locator("#st-meter").getAttribute("data-mode"),mode);
  }
  if (await page.locator("#st-stop").isEnabled()) await click("#st-stop");
  await page.locator("#st-example").selectOption("rgb");
  await click("#st-run"); await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.querySelector("#st-serial").textContent.includes("red:1"),null,{timeout:12000});
  await click("#st-stop");
  const send = async command => {
    await page.fill("#tx-command",command);
    await page.press("#tx-command","Enter");
    assert.ok((await page.locator("#st-serial").textContent()).includes("✓ "+command));
  };
  await send("RGB OFF");
  for (const [color,pin] of [["RED",9],["GREEN",10],["BLUE",11]]) {
    const led = page.locator(`#st-leds [data-pin="${pin}"]`);
    for (const on of [true,false]) {
      await click("#rgb-"+pin);
      assert.equal(await led.evaluate(el => el.classList.contains("on")),on);
    }
    for (const on of [true,false]) {
      await send(color + (on ? " ON" : " OFF"));
      assert.ok((await led.textContent()).includes(on ? "HIGH" : "LOW"));
    }
  }
  await send("RGB ON");
  assert.equal(await page.locator('#st-leds .on').count(),3);
  await send("RGB OFF");
  await checkWidth(page);
}

async function verifyPlayground(browser, origin, viewport) {
  const page = await browser.newPage({ viewport });
  const errors = watchErrors(page);
  // Test-only release metadata. Never simulate a hardware measurement.
  const fixture = JSON.parse(fs.readFileSync(path.join(WEB_ROOT,"assets/benchmarks.json")));
  fixture.measurements = {};
  const release = Object.values(fixture.releases)[0].version;
  await page.route("**/assets/benchmarks.json", r => r.fulfill({json:fixture}));
  await page.goto(`${origin}/`);
  await page.waitForFunction(v => document.querySelector("#version-text").textContent === "v"+v, release);
  await page.waitForFunction(() => window.lowlvlPlayground && window.lowlvlI18n);
  await page.waitForFunction(() => document.querySelectorAll("#st-theme option").length >= 14);

  await verifyModules(page);
  await checkStudio(page);
  for (const id of ["blink", "xiao", "fft"]) {
    await page.locator("#st-example").selectOption(id);
    const code = await page.locator("#st-code").inputValue();
    assert.ok(code.length > 30, `${id} example did not load`);
    if (id === "blink") assert.match(code, /LED_BUILTIN/);
    if (id === "xiao") assert.match(code, /SENSOR/);
    if (id === "fft") assert.match(code, /#include <cmath>/);
  }

  await page.locator("#st-example").selectOption("blink");
  const editor = page.locator("#st-code");
  const original = await editor.inputValue();
  await editor.fill(`${original}\n// keep this edit across language changes`);
  const edited = await editor.inputValue();
  await setLanguage(page, "de");
  assert.equal(await editor.inputValue(), edited);
  await setLanguage(page, "en");

  for (const style of ["banner", "inline", "toast", "drawer"]) {
    await page.locator("#st-errstyle").selectOption(style);
    assert.equal(await page.locator("#st-errstyle").inputValue(), style);
  }
  const themeOptions = await page.locator("#st-theme option").evaluateAll((options) => options.map((o) => o.value));
  assert.ok(themeOptions.length >= 14, `expected fourteen themes; found ${themeOptions.length}`);
  for (const theme of themeOptions) {
    await page.locator("#st-theme").selectOption(theme);
    assert.equal(await page.locator("#st-theme").inputValue(), theme);
  }

  await page.locator("#st-example").selectOption("blink");
  await page.locator("#st-errstyle").selectOption("banner");
  await page.locator("#st-example").selectOption("xiao");
  await page.locator("#st-example").selectOption("blink");
  await page.locator("#st-bug").click();
  assert.notEqual(await editor.inputValue(), original, "Inject Bug did not change the sketch");
  await page.locator("#st-verify").click(); await page.keyboard.press("Enter");
  await page.waitForFunction(() => {
    const banner = document.getElementById("st-banner");
    return !banner.hidden && /ERROR/.test(banner.textContent);
  });

  await page.locator("#st-example").selectOption("xiao");
  await page.locator("#st-example").selectOption("blink");
  await page.locator("#st-run").click(); await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.getElementById("st-serial").textContent.includes("led:"), null, { timeout: 10000 });
  await page.locator('#st-tabs [data-win="4"]').click();
  await page.waitForFunction(() => /[\u2800-\u28ff]/u.test(document.getElementById("st-plot").textContent), null, { timeout: 10000 });

  await page.keyboard.press("1");
  assert.equal(await page.locator("#st-plot [data-trace='1']").getAttribute("aria-pressed"), "false");
  await page.keyboard.press("1");
  await page.keyboard.press("Space");
  const plot = page.locator("#st-plot");
  assert.match(await plot.textContent(), /Resume/);
  assert.match(await plot.textContent(), /Δt [0-9.]+ ms/);
  const cursor = plot.locator(".scope-cursor").first();
  await cursor.hover();
  await page.mouse.wheel(0,-120);
  // Three 1.15x steps (40 px each), the app's wheel step.
  await page.waitForFunction(() => document.querySelector("#st-plot").textContent.includes("1.52×"));
  const box = await cursor.boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + 55, box.y + box.height / 2, {steps:4});
  await page.mouse.up();
  assert.ok((await cursor.boundingBox()).x > box.x + 30);
  // A wheel storm stays clamped at 40x and never blanks the trace.
  for (let i = 0; i < 80; i++) await page.mouse.wheel(0, -400);
  await page.waitForFunction(() => document.querySelector("#st-plot").textContent.includes("40.00×"));
  assert.match(await plot.textContent(), /[\u2800-\u28ff]/u);
  for (let i = 0; i < 80; i++) await page.mouse.wheel(0, 400);
  await page.waitForFunction(() => document.querySelector("#st-plot").textContent.includes("1.00×"));
  await page.keyboard.press("r");
  await page.keyboard.press("Space");
  for (const win of [1, 2, 3, 4, 5]) {
    await page.locator(`#st-tabs [data-win="${win}"]`).click();
    assert.equal(await page.locator(`#st-tabs [data-win="${win}"]`).getAttribute("aria-selected"), "true");
  }
  await page.locator('#st-tabs [data-win="2"]').click();
  await editor.focus();
  for (const win of [1, 2, 3, 4]) {
    await page.keyboard.press(`Alt+${win}`);
    assert.equal(await page.locator('#st-tabs [data-win="2"]').getAttribute("aria-selected"),"true");
    assert.equal(await page.locator('#files .code-tabs [data-do^="file-"]').nth(win-1).getAttribute("aria-pressed"),"true");
  }
  for (const win of [1, 2, 3, 4]) {
    await page.keyboard.press(`Control+${win}`);
    assert.equal(await page.locator(`#st-tabs [data-win="${win}"]`).getAttribute("aria-selected"), "true");
  }
  assert.deepEqual(errors, [], "playground emitted browser errors");
  await page.close();
}

async function verifyCrossNavigation(browser, origin, prefix) {
  const page = await browser.newPage({ viewport: {width:1440,height:900} });
  const errors = watchErrors(page);
  await page.goto(`${origin}${prefix}/`);
  await page.waitForFunction(() => window.lowlvlI18n);
  await setLanguage(page, "pt");
  await page.locator(`a[href*="${prefix}/wiki/"]`).first().click();
  await page.waitForURL((url) => url.pathname === `${prefix}/wiki/` && url.searchParams.get("lang") === "pt");
  await page.waitForFunction(() => document.documentElement.lang === "pt");
  assert.match(await page.locator("#content h1").innerText(), /Bem-vindo/);
  await page.locator('a[href*="#playground"]').first().click();
  await page.waitForURL((url) => url.pathname === `${prefix}/` && url.searchParams.get("lang") === "pt");
  await page.waitForFunction(() => document.documentElement.lang === "pt");
  assert.equal(await page.locator("#playground h2").innerText(), TRANSLATED.pt.main);
  assert.deepEqual(errors, []);
  await page.close();
}

// One Auto/Dark/Light choice for the website and the wiki, set before first paint.
async function verifyThemeSwitch(browser, origin, prefix) {
  const page = await browser.newPage({ colorScheme: "dark" });
  const errors = watchErrors(page);
  const look = () => page.evaluate(() => [document.documentElement.dataset.theme, document.getElementById("theme-select").value,
    getComputedStyle(document.body).backgroundColor]);
  await page.goto(`${origin}${prefix}/`);
  const [auto, , dark] = await look();
  assert.equal(auto, "auto");
  await page.locator("#theme-select").selectOption("light");
  const [, , light] = await look();
  assert.notEqual(light, dark);
  await page.reload();
  assert.deepEqual(await look(), ["light", "light", light]);
  await page.goto(`${origin}${prefix}/wiki/`);
  assert.deepEqual((await look()).slice(0, 2), ["light", "light"]);
  await page.locator("#theme-select").selectOption("dark");
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto(`${origin}${prefix}/`);
  assert.deepEqual(await look(), ["dark", "dark", dark]);
  await page.locator("#theme-select").selectOption("auto");
  assert.deepEqual(await look(), ["auto", "auto", light]);
  assert.deepEqual(errors, []);
  await page.close();
}

async function verifyInstallCard(browser, origin, prefix) {
  const page = await browser.newPage();
  await page.goto(`${origin}${prefix}/`);
  await page.waitForFunction(() => window.lowlvlI18n);
  for (const width of [320, 390, 700]) {
    await page.setViewportSize({ width, height: 800 });
    await checkWidth(page);
  }
  await page.setViewportSize({ width: 1280, height: 800 });
  const cpu = page.locator("#dl-arch");
  for (const [os, command] of [["macos", /install\.sh/], ["linux", /install\.sh/], ["windows", /install\.ps1/]]) {
    await page.locator(`#os-${os}`).click();
    assert.match(await page.locator("#dl-cmd").textContent(), command);
    assert.equal(await cpu.isVisible(), os !== "windows", `${os}: CPU choice`); // Windows has one build
  }
  assert.ok(await page.locator("#dl-wintip").isVisible());
  await page.locator("#dl-wintip a").click();
  assert.ok(await page.locator("#verify-downloads code").first().isVisible(), "the tip opens the download help");
  await page.locator(".dl-card .tabs button").last().click();
  assert.match(await page.locator("#dl-cmd").textContent(), /cargo/);
  assert.ok(!await cpu.isVisible() && !await page.locator("#dl-sha").isVisible(), "Cargo has no CPU choice or archive checksum");
  await page.close();
}

async function verifyLabs(browser, origin, prefix) {
  const open = async (path) => {
    const page = await browser.newPage();
    page.failures = watchErrors(page);
    await page.goto(`${origin}${prefix}/${path}`);
    await page.waitForFunction(() => window.lowlvlI18n);
    return page;
  };
  const running = page => page.waitForFunction(() => /running/.test(document.getElementById("st-step").textContent), null, { timeout: 15000 });
  const run = async page => { await page.locator("#st-run").click(); await page.keyboard.press("Enter"); await running(page); };
  const reached = page => page.locator("#lab-done").waitFor({ state: "visible", timeout: 10000 });
  const back = page => page.locator("#lab-return").evaluate(a => a.href);
  const lesson = `${origin}${prefix}/wiki/roadmap/level-5/`;

  await Promise.all([
    (async () => { // From the lesson to the playground, and back.
      const page = await open("wiki/roadmap/level-5/");
      await page.locator('a[href*="lesson=5-blink"]').click();
      await page.locator("#lab-bar").waitFor();
      await page.waitForFunction(() => window.lowlvlI18n);
      assert.equal(await back(page), lesson);
      await run(page);
      await page.waitForTimeout(2500);
      assert.ok(!await page.locator("#lab-done").isVisible(), "the unchanged sketch must not pass");
      await page.locator('#st-tabs [data-win="2"]').click();
      const code = page.locator("#st-code");
      await code.fill((await code.inputValue()).replace("delay(500)", "delay(100)"));
      await run(page);
      await reached(page);
      assert.ok(await page.evaluate(() => JSON.parse(localStorage.getItem("lowlvl_learn_v1")).labs["5-blink"]));
      await page.reload();
      await reached(page);
      await page.locator("#lab-return").click();
      await page.waitForURL(lesson);
      assert.deepEqual(page.failures, []);
      await page.close();
    })(),
    (async () => {
      const page = await open("?lesson=5-button");
      assert.equal(await page.locator("#st-example").inputValue(), "button");
      await setLanguage(page, "de"); // the task names the button as it is shown
      assert.ok((await page.locator("#st-run").textContent()).includes("Hochladen / Ausführen"));
      assert.match(await page.locator("#lab-title").textContent(), /Geführte Übung/);
      await setLanguage(page, "en");
      await run(page);
      for (let i = 0; i < 2; i++) await page.locator("#st-button").click({ delay: 250 });
      await reached(page);
      assert.deepEqual(page.failures, []);
      await page.close();
    })(),
    (async () => {
      const page = await open("?lesson=5-knob");
      assert.equal(await page.locator("#st-example").inputValue(), "potentiometer");
      await run(page);
      await page.waitForFunction(() => document.getElementById("st-serial").textContent.includes("avg:"));
      await page.locator('#st-tabs [data-win="4"]').click();
      for (const value of ["0", "1023"]) { await page.locator("#st-pot").fill(value); await page.waitForTimeout(400); }
      await reached(page);
      assert.deepEqual(page.failures, []);
      await page.close();
    })(),
    (async () => { // The address never supplies text, and never a way off this wiki.
      for (const bad of ["javascript:alert(1)", "https://example.com/wiki/", "//example.com/wiki/", "wiki/../index.html", "wikipedia/"]) {
        const page = await open(`?lesson=5-blink&return=${encodeURIComponent(bad)}`);
        assert.equal(await back(page), lesson, `unsafe return ${bad}`);
        await page.close();
      }
      for (const query of ["?lesson=constructor", "?lesson=%3Cb%3Ex%3C/b%3E&example=nope", "?example=fade"]) {
        const page = await open(query);
        assert.ok(!await page.locator("#lab-bar").isVisible(), query);
        assert.equal(await page.locator("#st-example").inputValue(), query === "?example=fade" ? "fade" : "blink");
        assert.deepEqual(page.failures, []);
        await page.close();
      }
    })(),
  ]);
}

async function verifyLearn(browser, origin, prefix) {
  const hub = `${origin}${prefix}/wiki/learn/`;
  const open = async (url) => {
    const page = await browser.newPage();
    page.failures = watchErrors(page);
    await page.goto(url);
    await page.waitForFunction(() => window.lowlvlI18n);
    return page;
  };
  const saved = page => page.evaluate(() => JSON.parse(localStorage.getItem("lowlvl_learn_v1")));

  await Promise.all([
    (async () => { // Progress: complete, continue, undo, resume, export, reset, import.
      const page = await open(hub);
      assert.equal(await page.locator("#learn-start").evaluate(a => a.href), `${hub}0-1-choose-your-lab/`);
      assert.ok(!await page.locator("#learn-resume").isVisible());
      await page.locator("#learn-start").click();
      await page.waitForURL(`${hub}0-1-choose-your-lab/`);
      await page.locator("[data-check]").first().check();
      await page.getByLabel("Circuit Simulator").check();
      await page.reload();
      assert.ok(await page.locator("[data-check]").first().isChecked(), "the checklist is remembered");
      assert.ok(await page.locator('[name="learn-mode"][value="sim"]').isChecked());
      assert.equal(await page.locator('[role=tab][aria-selected="true"]').textContent(), "Simulator");
      await page.locator(".lesson-done").click();
      await page.waitForURL(`${hub}0-2-install-and-doctor/`);
      const mode = page.locator('[data-store] > .tab-list [aria-selected="true"]');
      assert.equal(await mode.textContent(), "Simulator", "the next lesson opens with the same choice");
      await page.locator('[data-store] > .tab-list [data-tab="hardware"]').click();
      assert.equal(await page.evaluate(() => localStorage.getItem("lowlvl-wiki-tab")), null, "the OS tabs have their own memory");
      assert.ok(await page.locator('.sidebar a[data-lesson="0-1-choose-your-lab"] .tick').evaluate(el => !el.hidden));
      assert.ok(await page.locator('.sidebar a[data-lesson="0-2-install-and-doctor"] .tick').evaluate(el => el.hidden));

      await page.goto(hub);
      assert.ok(!await page.locator("#learn-start").isVisible());
      assert.match(await page.locator("#learn-resume").textContent(), /0\.2/);
      assert.equal(await page.locator(".resume progress").evaluate(el => el.value), 1);
      assert.equal(await page.locator('[data-module="0"] progress').evaluate(el => el.value), 1);
      assert.ok(await page.locator('[name="learn-mode"][value="hardware"]').isChecked());
      const [download] = await Promise.all([page.waitForEvent("download"), page.locator("#learn-export").click()]);
      const file = fs.readFileSync(await download.path());
      await page.locator("#learn-reset").click();
      await page.locator("#learn-reset-no").click();
      assert.ok((await saved(page)).lessons["0-1-choose-your-lab"], "Keep it keeps it");
      await page.locator("#learn-reset").click();
      await page.locator("#learn-reset-yes").click();
      assert.equal(await saved(page), null);
      assert.ok(await page.locator("#learn-start").isVisible());
      const load = buffer => page.locator("#learn-file").setInputFiles({ name: "p.json", mimeType: "application/json", buffer });
      await load(Buffer.from('{"version":1,"lessons":"x","checks":[1]}'));
      await page.locator('[data-say="imported"]').waitFor();
      assert.deepEqual((await saved(page)).lessons, {}, "a damaged file adds nothing");
      await load(Buffer.from("<b>no</b>"));
      await page.locator('[data-say="bad"]').waitFor();
      await load(file);
      await page.locator("#learn-resume").waitFor();
      assert.ok((await saved(page)).lessons["0-1-choose-your-lab"]);

      // lowlvl-cli's own progress file (crates/lowlvl-tui/src/learn.rs) adds to it
      await load(Buffer.from('{"version":1,"lessons":{"4-2-memory":"2026-12-23T10:00:05Z"},"active":{"lesson":"4-2-memory","dir":"/x"}}'));
      await page.waitForFunction(() => document.querySelector(".resume progress").value === 2);
      assert.deepEqual(Object.keys((await saved(page)).lessons).sort(), ["0-1-choose-your-lab", "4-2-memory"]);
      await page.evaluate(() => { const s = JSON.parse(localStorage.lowlvl_learn_v1); delete s.lessons["4-2-memory"]; localStorage.lowlvl_learn_v1 = JSON.stringify(s); });

      await page.goto(`${hub}0-1-choose-your-lab/`);
      assert.ok(!await page.locator(".lesson-done").isVisible());
      await page.locator(".lesson-undo").click();
      assert.ok(await page.locator(".lesson-done").isVisible());
      assert.deepEqual((await saved(page)).lessons, {});
      assert.deepEqual(page.failures, []);
      await page.close();
    })(),
    (async () => { // Quiz feedback, predictions, and damaged storage.
      const page = await open(`${hub}1-1-blink/`);
      await page.evaluate(() => localStorage.setItem("lowlvl_learn_v1", '{"labs":null,"lessons":[7],"checks":{"1-1-blink":"x"}}'));
      await page.reload();
      const answers = page.locator(".quiz input");
      for (let i = 0; i < await answers.count(); i++) {
        await answers.nth(i).check();
        const why = page.locator(".quiz .why:visible");
        assert.equal(await why.count(), 1);
        assert.match(await why.textContent(), i === 0 ? /Correct/ : /Not quite/);
      }
      const answer = page.locator(".predict details > div");
      assert.ok(!await answer.isVisible());
      await page.getByText("Check your prediction").click();
      assert.ok(await answer.isVisible());
      assert.deepEqual(page.failures, []);
      await page.close();
    })(),
    (async () => { // The hub in every language.
      const page = await open(hub);
      const keys = await page.evaluate(() => window.lowlvlI18n.keys());
      for (const lang of LANGUAGES.filter(code => code !== "en")) {
        const { strings } = JSON.parse(fs.readFileSync(path.join(WEB_ROOT, "assets", "i18n", `${lang}.json`), "utf8"));
        assert.deepEqual(keys.filter(key => !(key in strings)), []);
        await setLanguage(page, lang);
        for (const width of [375, 1280]) { await page.setViewportSize({ width, height: 900 }); await checkWidth(page); }
        assert.equal(await page.title(), strings["Guided Learning · lowlvl-cli Wiki"]);
      }
      assert.deepEqual(page.failures, []);
      await page.close();
    })(),
    (async () => { // Search: kinds, filters and the keyboard.
      const page = await open(`${origin}${prefix}/wiki/`);
      await page.locator("#search-open").click();
      await page.locator("#search-q").fill("serial");
      await page.locator(".r-kind").first().waitFor();
      for (const [button, wanted] of [["lesson", /^Lesson$/], ["reference", /^Reference$/], ["howto", /^(How-To|Support)$/]]) {
        await page.locator(`.search-kinds [data-kind="${button}"]`).click();
        const tags = await page.locator(".r-kind").allTextContents();
        assert.ok(tags.length > 0 && tags.every(tag => wanted.test(tag)), `${button}: ${tags}`);
      }
      await page.locator("#search-q").focus();
      await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      assert.equal(await page.locator('.search-kinds [aria-pressed="true"]').textContent(), "All");
      await page.keyboard.press("Shift+Tab");
      assert.ok(await page.locator("#search-q").evaluate(el => el === document.activeElement));
      assert.deepEqual(page.failures, []);
      await page.close();
    })(),
    (async () => { // The labs that work without a running sketch.
      const lab = async (id, act) => {
        const page = await open(`${hub}${id}/`);
        await page.locator('a[href*="lesson="]').click();
        await page.locator("#lab-bar").waitFor();
        await page.waitForFunction(() => window.lowlvlI18n);
        assert.ok(!await page.locator("#lab-done").isVisible());
        await act(page);
        await page.locator("#lab-done").waitFor({ state: "visible", timeout: 10000 });
        assert.equal(await page.locator("#lab-return").evaluate(a => a.href), `${hub}${id}/`);
        assert.deepEqual(page.failures, []);
        await page.close();
      };
      const tab = (page, n) => page.locator(`#st-tabs [data-win="${n}"]`).click();
      await Promise.all([
        lab("0-3-navigation", async page => { for (const n of [2, 3, 4, 5, 6, 1]) await tab(page, n); }),
        lab("3-2-diagnostics", async page => {
          const verify = async () => { await page.locator("#st-verify").click(); await page.keyboard.press("Enter"); };
          await verify();
          const code = page.locator("#st-code");
          await code.fill((await code.inputValue()).replace("pinMode(LED_BUILTIN, OUTPUT)", "pinMode(LED_BUILTIN, OUTPUT);"));
          await verify();
        }),
        lab("3-4-backtrace", async page => { await tab(page, 3); await page.locator("#st-panic").click(); }),
      ]);
    })(),
  ]);
}

async function checkComparison(page, measurements) {
  const track = page.locator("#bench-track");
  const section = page.locator("#benchmarks");
  await page.waitForSelector('#b-ours[style*="--w"]', { state: "attached" });
  assert.equal(await section.getAttribute("data-os"),
    await page.getAttribute("[data-platform][aria-pressed=true]", "data-platform"));
  await track.evaluate(el => {
    el.dataset.starts = "0";
    el.addEventListener("animationstart", event => {
      if (event.animationName === "sweep") el.dataset.starts = String(Number(el.dataset.starts) + 1);
    });
  });
  const waitForSweep = count => page.waitForFunction(n =>
    Number(document.querySelector("#bench-track.sweep")?.dataset.starts) > n, count, {timeout:3000});
  await track.scrollIntoViewIfNeeded();
  await waitForSweep(0);
  const sizes=[new Set(),new Set()],inks=[new Set(),new Set()];
  const colors = new Set(), glows = new Set(), streaks = new Set();
  for (const os of ["macos", "macos", "windows", "windows", "linux", "linux"]) {
    const before = Number(await track.getAttribute("data-starts"));
    await page.click(`[data-platform="${os}"]`);
    await waitForSweep(before);
    assert.equal(await section.getAttribute("data-os"), os);
    const [color, glow, streak, width] = await track.evaluate(el => {
      const fill = getComputedStyle(el.firstElementChild);
      return [fill.backgroundColor, fill.boxShadow, getComputedStyle(el, "::after").backgroundImage,
        el.firstElementChild.offsetWidth];
    });
    await page.locator(".bars .fill").evaluateAll(async els=>{
      await Promise.all(els.flatMap(el=>el.getAnimations().map(a=>a.finished)));
    });
    const fills=await page.locator(".bars .fill").evaluateAll(els=>els.map(el=>[el.getBoundingClientRect().width,getComputedStyle(el).backgroundColor]));
    fills.forEach(([w,c],i)=>{assert.ok(w>0);sizes[i].add(w);inks[i].add(c);});
    assert.ok(width > 0 && glow !== "none" && streak !== "none");
    colors.add(color);
    glows.add(glow);
    streaks.add(streak);
    const ram = page.locator("#stat-ram");
    const log = measurements[os + (os === "macos" ? "-arm64" : "-x64")];
    assert.ok(await ram.isVisible() && log.ram_monitor_open_mb.median > 0);
    assert.equal(await ram.innerText(), log.ram_monitor_open_mb.median.toFixed(2) + " MB");
    assert.doesNotMatch(await page.locator(".stats").innerText(), /undefined|NaN/);
  }
  for (const set of [colors, glows, streaks,...sizes,...inks]) assert.equal(set.size, 3);
  await page.emulateMedia({reducedMotion:"reduce"});
  await page.click('[data-platform="macos"]');
  assert.equal(await track.evaluate(el => getComputedStyle(el, "::after").animationName), "none");
  assert.equal(await page.locator("#b-ours").evaluate(el => getComputedStyle(el).boxShadow), [...glows][0]);
  await page.emulateMedia({reducedMotion:"no-preference"});
}

// The showcase: exactly four pictures in a 2x2 grid (one column below 640px),
// none broken, each opening full size in the lightbox.
async function verifyGallery(browser, origin) {
  const page = await browser.newPage();
  const errors = watchErrors(page);
  await page.goto(`${origin}/`);
  const shots = page.locator(".showcase-grid > figure");
  assert.equal(await shots.count(), 4, "the showcase has exactly four pictures");
  assert.equal(await page.locator(".showcase-grid img").count(), 4);
  for (const [width, columns] of [[1440, 2], [768, 2], [640, 2], [639, 1], [375, 1]]) {
    await page.setViewportSize({ width, height: 900 });
    await page.locator(".showcase").scrollIntoViewIfNeeded();
    await page.locator(".showcase-grid img").evaluateAll((imgs) => Promise.all(imgs.map((i) => (i.loading = "eager", i.decode()))));
    const boxes = await shots.evaluateAll((figs) => figs.map((f) => { const r = f.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top), Math.round(r.width)]; }));
    const lefts = new Set(boxes.map(([x]) => x));
    const tops = new Set(boxes.map(([, y]) => y));
    assert.equal(lefts.size, columns, `${columns} column(s) at ${width}px: ${JSON.stringify(boxes)}`);
    assert.equal(tops.size, 4 / columns, `${4 / columns} row(s) at ${width}px`);
    assert.equal(new Set(boxes.map(([, , w]) => w)).size, 1, "uniform card width");
    await checkWidth(page);
  }
  const broken = await page.locator(".showcase-grid img").evaluateAll((imgs) =>
    imgs.filter((i) => !i.complete || !i.naturalWidth).map((i) => i.src));
  assert.deepEqual(broken, [], "showcase pictures must load");
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.locator(".showcase .shot").nth(2).click();
  await page.waitForFunction(() => document.getElementById("lightbox").open);
  const full = await page.locator("#lightbox img").evaluate(async (i) => { await i.decode(); return [i.naturalWidth, i.getAttribute("src")]; });
  assert.deepEqual(full, [3080, "assets/screenshots/plotter.png"]);
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.getElementById("lightbox").open);
  assert.deepEqual(errors, []);
  await page.close();
}

// With no argument everything runs, as in CI. A part name runs only that part,
// so the parts can run side by side: "studio" is the translations and the
// playground, "site" the navigation, theme, labs, wiki and layout checks.
const PARTS = ["images", "studio-root", "studio-subpath", "site-root", "site-subpath"];

async function main() {
  const part = process.argv[2];
  if (part && !PARTS.includes(part)) throw new Error(`unknown part ${part}; use one of ${PARTS.join(", ")}`);
  const wants = name => !part || part === name;
  require("node:child_process").execFileSync("python3",[path.join(__dirname,"check-playground-parity.py")]);
  const { server, origin } = await startServer();
  const browser = await chromium.launch({ headless: true }).catch(error => {
    server.close();
    throw error;
  });
  try {
    if (wants("images")) {
      await verifyImages(browser,origin);
      await verifyGallery(browser,origin);
    }
    for (const [prefix, name] of [["", "root"], ["/lowlvl-cli", "subpath"]]) {
      if (wants(`studio-${name}`)) for (const viewport of [{width:1440,height:900},{width:3440,height:1440}]) {
        await verifyTranslationPage(browser, origin, prefix, "main", viewport);
        await verifyTranslationPage(browser, origin, prefix, "wiki", viewport);
        await verifyWikiCoverage(browser, origin, prefix, "/wiki/using/themes/", viewport);
        await verifyWikiCoverage(browser, origin, prefix, "/wiki/support/source/", viewport);
        await verifyPlayground(browser, origin + prefix, viewport);
      }
      if (!wants(`site-${name}`)) continue;
      await verifyCrossNavigation(browser, origin, prefix);
      await verifyThemeSwitch(browser, origin, prefix);
      await verifyInstallCard(browser, origin, prefix);
      await Promise.all([verifyLabs(browser, origin, prefix), verifyLearn(browser, origin, prefix)]);
      for (const route of ["/wiki/", "/wiki/reference/doctor/", "/wiki/using/keybindings/", "/wiki/using/serial/", "/wiki/using/home-screen/", "/wiki/using/preferences/", "/wiki/packages/modules/", "/wiki/packages/creating-packages/", "/wiki/guides/embedded-examples/", "/wiki/reference/folder-structure/", "/wiki/learn/1-2-ohms-law/"]) {
        await verifyWikiCoverage(browser, origin, prefix, route, {width:1440,height:900});
      }
      const page = await browser.newPage();
      const errors = watchErrors(page);
      for (const route of ["/wiki/","/wiki/using/themes/","/wiki/features/updater-benchmarks/","/wiki/learn/","/wiki/learn/1-1-blink/"]) {
        await page.goto(origin+prefix+route);
        for (const width of [375,1023,1024,1199,1200,1280,1440,1920,2560,3440,5120]) {
          await page.setViewportSize({width,height:900});
          await checkWidth(page);
          assert.equal(await page.locator(".toc").isVisible(),width>=1200, `TOC visibility on ${route} at ${width}px`);
          assert.equal(await page.locator(".side-toggle").isVisible(),width<1024);
          if (width >= 1024) assert.ok(Math.abs((await page.locator(".sidebar").boundingBox()).x) <= 10);
          if (width >= 1200) {
            const rail = await page.locator(".toc").boundingBox();
            assert.ok(Math.abs(rail.x + rail.width - width) <= 10);
          }
          if (width === 3440) {
            const search = await page.locator("#search-open").boundingBox();
            assert.ok(Math.abs(search.x + search.width / 2 - width / 2) < 2);
          }
        }
      }
      // phone menu: closed, it takes no focus and casts no shadow
      await page.setViewportSize({width:375,height:800});
      await page.emulateMedia({reducedMotion:"reduce"});
      await page.goto(origin+prefix+"/wiki/learn/");
      const drawer = page.locator("#sidebar"), shadow = () => drawer.evaluate(el => getComputedStyle(el).boxShadow);
      assert.ok(!await drawer.isVisible());
      assert.equal(await shadow(), "none");
      await page.click(".side-toggle");
      assert.ok(await drawer.isVisible());
      assert.notEqual(await shadow(), "none");
      assert.equal(await drawer.evaluate(el => getComputedStyle(el).transitionDuration), "0s");
      await page.keyboard.press("Escape");
      assert.ok(!await drawer.isVisible());
      await page.emulateMedia({reducedMotion:"no-preference"});
      await page.goto(origin+prefix+"/wiki/installation/install/");
      const instructions = (await page.locator("pre code").allTextContents()).join("\n");
      assert.ok(instructions.includes(origin + prefix + "/install.sh"));
      assert.ok(instructions.includes(origin + prefix + "/install.ps1"));
      assert.ok(!instructions.includes("$SITE/"));
      await page.goto(origin+prefix+"/");
      for (const width of [375,1280,1920,3440]) {
        await page.setViewportSize({width,height:width === 3440 ? 1440 : 900});
        await checkWidth(page);
      }
      const real = JSON.parse(fs.readFileSync(path.join(WEB_ROOT,"assets/benchmarks.json")));
      await checkComparison(page, real.measurements);
      for (const log of Object.values(real.measurements)) {
        await page.click("#os-"+log.os_family);
        if (log.os_family !== "windows") {
          const arm = log.arch === "arm64";
          await page.locator("#dl-arch-seg button").nth(Number(arm === (log.os_family === "linux"))).click();
        }
        await page.waitForFunction(cpu => document.querySelector("#hardware").textContent.includes(cpu), log.cpu_model);
        assert.equal(await page.textContent("#stat-frame"),log.first_frame_ms.median.toFixed(2)+" ms");
        assert.equal(await page.textContent("#stat-ram"),log.ram_monitor_open_mb ? log.ram_monitor_open_mb.median.toFixed(2)+" MB" : "—");
      }
      assert.deepEqual(errors, []);
      await page.close();
    }
    console.log(part ? `Browser checks pass: ${part}`
      : "Website and Wiki translations pass at root and /lowlvl-cli/; playground interactions pass with no browser errors.");
  } finally {
    await browser.close();
    await new Promise((resolve) => server.close(resolve));
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
