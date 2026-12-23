#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Keep the translation bundles complete.
//
// Loads the website and every Wiki page in headless Chromium, drives the
// playground so run-time text appears, and asks website/assets/i18n.js which
// source strings it met. Those strings are the catalog in
// website/assets/i18n/en.json (each key maps to itself).
//
//   node scripts/i18n-catalog.js           update en.json from the pages
//   node scripts/i18n-catalog.js --check   fail when en.json is stale, or when a
//                                          language misses a key or breaks a
//                                          <n/> / <n>…</n> placeholder
"use strict";

const fs = require("node:fs");
const http = require("node:http");
const path = require("node:path");
const { chromium } = require("playwright");

const ROOT = path.resolve(__dirname, "..");
const WEB_ROOT = path.join(ROOT, "website");
const I18N = path.join(WEB_ROOT, "assets", "i18n");
const LANGUAGES = ["es", "pt", "fr", "de", "ja", "zh", "ko"];
const TYPES = { ".css": "text/css", ".html": "text/html", ".js": "text/javascript", ".json": "application/json", ".svg": "image/svg+xml", ".png":"image/png" };

function wikiPages() {
  const out = [];
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.name === "index.html") out.push(`/${path.relative(WEB_ROOT, dir).split(path.sep).join("/")}/`);
    }
  };
  walk(path.join(WEB_ROOT, "wiki"));
  return out.sort();
}

function serve() {
  const server = http.createServer((request, response) => {
    let pathname = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
    if (pathname.endsWith("/")) pathname += "index.html";
    const file = path.resolve(WEB_ROOT, `.${pathname}`);
    if (!file.startsWith(`${WEB_ROOT}${path.sep}`)) { response.writeHead(403).end(); return; }
    fs.readFile(file, (error, data) => {
      if (error) { response.writeHead(404).end(); return; }
      response.writeHead(200, { "Content-Type": TYPES[path.extname(file)] || "application/octet-stream" });
      response.end(data);
    });
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server)));
}

// Interactions that make the playground and download card write their
// run-time text, so it lands in the catalog too.
async function drive(page) {
  await page.waitForFunction(() => window.lowlvlPlayground);
  for (const os of await page.locator(".dl-card .tabs button").all()) await os.click();
  await page.locator("#st-example").selectOption("blink");
  await page.locator("#st-bug").click();
  await page.locator("#st-verify").click(); await page.keyboard.press("Enter");
  await page.locator("#st-example").selectOption("blink");
  await page.locator("#st-verify").click(); await page.keyboard.press("Enter");
  await page.locator("#st-run").click(); await page.keyboard.press("Enter");
  await page.waitForFunction(() => /running/.test(document.getElementById("st-step").textContent), null, { timeout: 10000 });
  await page.locator("#st-stop").click();
  await page.locator('#st-tabs [data-win="3"]').click();
  await page.locator("#st-fw").click();
  await page.keyboard.press("Escape");
  await page.locator("#st-usb").click();
  await page.locator('#st-tabs [data-win="3"]').click();
  await page.keyboard.press("r");
  await page.keyboard.press("Escape");
  await page.locator("#st-usb").click();
  await page.locator("#st-example").selectOption("fft");
  await page.locator("#st-run").click(); await page.keyboard.press("Enter");
  await page.waitForFunction(() => /finished/.test(document.getElementById("st-step").textContent), null, { timeout: 15000 });
}

async function collect() {
  const server = await serve();
  const origin = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch({ headless: true }).catch(error => {
    server.close();
    throw error;
  });
  const strings = new Set();
  const attributes = new Map();
  try {
    for (const route of ["/", ...wikiPages()]) {
      const page = await browser.newPage({ viewport: { width: 1440, height: 1100 } });
      await page.route("https://api.github.com/**", (r) => r.fulfill({ status: 503, body: "" }));
      await page.goto(`${origin}${route}`);
      await page.waitForFunction(() => window.lowlvlI18n);
      if (route === "/") {
        await drive(page);
        for (const lab of await page.evaluate(() => window.lowlvlLab.ids)) {
          const other = await browser.newPage();
          await other.goto(`${origin}/?lesson=${lab}`);
          await other.waitForFunction(() => window.lowlvlI18n);
          for (const key of await other.evaluate(() => window.lowlvlI18n.seen())) strings.add(key);
          await other.close();
        }
      }
      const found = await page.evaluate(() => ({ seen: window.lowlvlI18n.seen(), keys: window.lowlvlI18n.keys(), attrs: window.lowlvlI18n.attributeKeys() }));
      for (const key of [...found.seen, ...found.keys]) strings.add(key);
      for (const [name, value] of found.attrs) {
        if (!/\p{L}/u.test(value)) continue;
        if (!attributes.has(name)) attributes.set(name, new Set());
        attributes.get(name).add(value);
      }
      await page.close();
    }
  } finally {
    await browser.close();
    server.close();
  }
  // Text that only ever shows a variable value (sizes, versions, ports) has
  // nothing to translate.
  const dynamic = /^(\$ |Download \.|Updating \d|Uploading to |No .* build for this CPU|Sources: .*as listed by GitHub today|[a-f0-9]{64}$|v\d+\.\d+\.\d+$|lowlvl-cli-\d.* · v\d|lowlvl-cli v\d.* — )/;
  const sorted = [...strings].filter((k) => !dynamic.test(k)).sort();
  const attrs = {};
  for (const name of [...attributes.keys()].sort()) {
    attrs[name] = {};
    for (const value of [...attributes.get(name)].sort()) {
      if (/^SHA-256 /.test(value)) continue;
      attrs[name][value] = value;
    }
  }
  return { strings: Object.fromEntries(sorted.map((k) => [k, k])), attributes: attrs };
}

function placeholders(text) {
  return [...text.matchAll(/<\/?\d+\/?>/g)].map((m) => m[0]).sort().join(" ");
}

function read(lang) {
  return JSON.parse(fs.readFileSync(path.join(I18N, `${lang}.json`), "utf8"));
}

async function main() {
  const check = process.argv.includes("--check");
  const catalog = await collect();
  // Interactive UI strings include modal states outside the initial DOM.
  catalog.studio = read("en").studio;
  const file = path.join(I18N, "en.json");
  const text = `${JSON.stringify(catalog, null, 2)}\n`;
  const problems = [];
  if (check) {
    if (fs.readFileSync(file, "utf8") !== text) {
      const current = read("en");
      const added = Object.keys(catalog.strings).filter((k) => !(k in current.strings));
      const removed = Object.keys(current.strings).filter((k) => !(k in catalog.strings));
      console.error(JSON.stringify({added, removed}));
      problems.push(`en.json is out of date (run node scripts/i18n-catalog.js): ${added.length} new, ${removed.length} unused` +
        (added.length ? `\n  new: ${added.map((k) => JSON.stringify(k)).join("\n       ")}` : ""));
    }
  } else {
    fs.writeFileSync(file, text);
    console.log(`wrote ${Object.keys(catalog.strings).length} strings to ${path.relative(ROOT, file)}`);
  }
  for (const lang of LANGUAGES) {
    const bundle = read(lang);
    for (const key of Object.keys(catalog.studio)) {
      const value = bundle.studio?.[key];
      const args = text => (text.match(/\{\w+\}/g) || []).sort().join();
      if (!value?.trim() || args(value) !== args(key)) problems.push(lang + " invalid control translation " + key);
    }
    const missing = Object.keys(catalog.strings).filter((k) => typeof bundle.strings[k] !== "string" || !bundle.strings[k].trim());
    const broken = Object.keys(catalog.strings).filter((k) => typeof bundle.strings[k] === "string" && placeholders(k) !== placeholders(bundle.strings[k]));
    const extra = Object.keys(bundle.strings).filter((k) => !(k in catalog.strings));
    const attrMissing = [];
    for (const [name, values] of Object.entries(catalog.attributes)) {
      for (const value of Object.keys(values)) if (!(bundle.attributes[name] || {})[value]) attrMissing.push(`${name}=${value}`);
    }
    if (missing.length) problems.push(`${lang}: ${missing.length} untranslated, e.g. ${missing.slice(0, 5).map((k) => JSON.stringify(k)).join(", ")}`);
    if (broken.length) problems.push(`${lang}: placeholders differ in ${broken.slice(0, 5).map((k) => JSON.stringify(k)).join(", ")}`);
    if (extra.length) problems.push(`${lang}: ${extra.length} unused keys, e.g. ${extra.slice(0, 3).map((k) => JSON.stringify(k)).join(", ")}`);
    if (attrMissing.length) problems.push(`${lang}: ${attrMissing.length} untranslated attributes, e.g. ${attrMissing.slice(0, 5).join(", ")}`);
  }
  if (problems.length) {
    console.error(problems.join("\n"));
    if (check) process.exitCode = 1;
  } else {
    console.log(`all ${LANGUAGES.length} languages cover ${Object.keys(catalog.strings).length} strings`);
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
