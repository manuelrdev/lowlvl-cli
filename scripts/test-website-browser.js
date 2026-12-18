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
  const broken = await page.locator("img").evaluateAll((images) =>
    images.filter((image) => !image.complete || !image.naturalWidth).map((image) => image.src));
  assert.deepEqual(broken, [], "screenshots and icons must load");
}

async function verifyTranslationPage(browser, origin, prefix, pageName) {
  const isWiki = pageName === "wiki";
  const page = await browser.newPage({ viewport: { width: 1440, height: 1100 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(`uncaught: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(`console: ${message.text()}`);
  });
  await page.route("https://api.github.com/**", (route) => route.fulfill({
    status: 200,
    contentType: "application/json",
    body: JSON.stringify({ tag_name: "v0.3.0", assets: [], published_at: "2026-01-01T00:00:00Z" }),
  }));
  const route = isWiki ? `${prefix}/wiki/` : `${prefix}/`;
  await page.goto(`${origin}${route}`);
  await page.waitForFunction(() => window.lowlvlI18n && document.getElementById("translate-btn"));
  const codeBefore = isWiki ? "" : await page.locator("#st-code").inputValue();
  const snippetBefore = isWiki ? "" : await page.locator("#ex-toml").innerText();

  for (const lang of LANGUAGES) {
    await setLanguage(page, lang);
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
    if (!isWiki) {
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
async function verifyWikiCoverage(browser, origin, prefix, route) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 1100 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(`uncaught: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(`console: ${message.text()}`);
  });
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

  for (const lang of LANGUAGES.filter((code) => code !== "en")) {
    const bundle = JSON.parse(fs.readFileSync(path.join(WEB_ROOT, "assets", "i18n", `${lang}.json`), "utf8"));
    const missing = keys.filter((key) => !(key in bundle.strings));
    assert.deepEqual(missing, [], `${route}: ${lang} bundle lacks strings`);
    await page.goto(`${url}?lang=${lang}`);
    await page.waitForFunction((code) => document.documentElement.lang === code, lang);
    await page.waitForFunction((h1) => document.querySelector("#content h1").innerText.trim() !== h1, h1Before);
    await checkImages(page);
    assert.equal(await page.title(), bundle.strings[titleBefore], `${route}: ${lang} title not translated`);
    assert.deepEqual(await codeText(), codeBefore, `${route}: ${lang} changed a code block`);
  }
  await checkImages(page);
  assert.deepEqual(errors, [], `${route} emitted browser errors`);
  await page.close();
}

async function verifyPlayground(browser, origin) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 1100 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(`uncaught: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(`console: ${message.text()}`);
  });
  await page.route("https://api.github.com/**", (route) => route.fulfill({
    status: 200,
    contentType: "application/json",
    body: JSON.stringify({ tag_name: "v0.3.0", assets: [], published_at: "2026-01-01T00:00:00Z" }),
  }));
  await page.goto(`${origin}/`);
  await page.waitForFunction(() => window.lowlvlPlayground && window.lowlvlI18n);
  await page.waitForFunction(() => document.querySelectorAll("#st-theme option").length >= 9);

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
  assert.ok(themeOptions.length >= 9, `expected nine themes; found ${themeOptions.length}`);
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
  await page.locator("#st-verify").click();
  await page.waitForFunction(() => {
    const banner = document.getElementById("st-banner");
    return !banner.hidden && /ERROR/.test(banner.textContent);
  });

  await page.locator("#st-example").selectOption("xiao");
  await page.locator("#st-example").selectOption("blink");
  await page.locator("#st-run").click();
  await page.waitForFunction(() => document.getElementById("st-serial").textContent.includes("led:"), null, { timeout: 10000 });
  await page.locator('#st-tabs [data-win="4"]').click();
  await page.waitForFunction(() => /[\u2800-\u28ff]/u.test(document.getElementById("st-plot").textContent), null, { timeout: 10000 });

  for (const win of [1, 2, 3, 4]) {
    await page.locator(`#st-tabs [data-win="${win}"]`).click();
    assert.equal(await page.locator(`#st-tabs [data-win="${win}"]`).getAttribute("aria-selected"), "true");
  }
  await editor.focus();
  for (const win of [1, 2, 3, 4]) {
    await page.keyboard.press(`Alt+${win}`);
    assert.equal(await page.locator(`#st-tabs [data-win="${win}"]`).getAttribute("aria-selected"), "true");
  }
  assert.deepEqual(errors, [], "playground emitted browser errors");
  await page.close();
}

async function verifyCrossNavigation(browser, origin, prefix) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 1100 } });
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
  await page.close();
}

async function main() {
  const { server, origin } = await startServer();
  const browser = await chromium.launch({ headless: true });
  try {
    for (const prefix of ["", "/lowlvl-cli"]) {
      await verifyTranslationPage(browser, origin, prefix, "main");
      await verifyTranslationPage(browser, origin, prefix, "wiki");
      await verifyCrossNavigation(browser, origin, prefix);
      for (const route of ["/wiki/", "/wiki/reference/doctor/", "/wiki/using/keybindings/", "/wiki/using/themes/", "/wiki/using/serial/", "/wiki/using/home-screen/"]) {
        await verifyWikiCoverage(browser, origin, prefix, route);
      }
    }
    await verifyPlayground(browser, origin);
    console.log("Website and Wiki translations pass at root and /lowlvl-cli/; playground interactions pass with no browser errors.");
  } finally {
    await browser.close();
    await new Promise((resolve) => server.close(resolve));
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
