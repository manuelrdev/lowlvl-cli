// SPDX-License-Identifier: Apache-2.0
// Static, same-origin translations, applied in place.
//
// Text is translated a whole block at a time (a paragraph, heading, list item,
// table cell, button...). Inline code, keys, commands and other protected
// elements inside a block become numbered placeholders, so a bundle entry looks
// like  "Run <0/> to <1>open the Doctor</1>."  and the original <code> and <a>
// elements are put back unchanged when it is rendered. Code, commands, file
// paths and editor contents are never touched.
"use strict";

(function () {
  const LANGUAGES = ["en", "es", "pt", "fr", "de", "ja", "zh", "ko"];
  const NAMES = {
    en: "English", es: "Español", pt: "Português", fr: "Français",
    de: "Deutsch", ja: "日本語", zh: "中文", ko: "한국어",
  };
  const ATTRIBUTES = ["aria-label", "placeholder", "title", "alt"];
  // Elements that may sit inside a translated block. Their text is translated
  // together with the block unless they are opaque.
  const INLINE = new Set([
    "A", "ABBR", "B", "BDI", "BDO", "BR", "CITE", "CODE", "DATA", "DFN", "EM", "I", "IMG", "KBD",
    "MARK", "Q", "S", "SAMP", "SMALL", "SPAN", "STRONG", "SUB", "SUP", "TIME", "U", "VAR", "WBR",
  ]);
  // Inline elements kept verbatim: a placeholder <n/> stands in for them.
  const OPAQUE = new Set(["BR", "CODE", "IMG", "KBD", "SAMP", "SVG", "VAR", "WBR"]);
  const PROTECTED =
    "pre, code, script, style, textarea, input, select, kbd, samp, svg, " +
    "[contenteditable='true'], [data-translate], #translate-label";
  const LETTER = /\p{L}/u;
  const TOKEN = /<(\d+)\/>|<(\d+)>|<\/(\d+)>/g;

  const scriptUrl = document.currentScript && document.currentScript.src;
  const bundles = new Map();
  const attrSources = new WeakMap();
  const units = new WeakMap(); // element -> { key, slots }
  const seen = new Set(); // every source string met on this page
  let language = "en";
  let activeBundle = { strings: {}, attributes: {} };
  let observer = null;
  let originalTitle = document.title;

  function sourceLanguage() {
    const query = new URLSearchParams(location.search).get("lang");
    if (LANGUAGES.includes(query)) return query;
    try {
      const saved = localStorage.getItem("lowlvl_lang");
      if (LANGUAGES.includes(saved)) return saved;
    } catch (_) { /* storage unavailable */ }
    return "en";
  }

  function protectedNode(element) {
    for (let node = element; node && node !== document.documentElement; node = node.parentElement) {
      if (node.getAttribute("translate") === "no" || node.matches(PROTECTED)) return true;
    }
    return false;
  }

  function isOpaque(element) {
    return OPAQUE.has(element.tagName) || element.getAttribute("translate") === "no" ||
      element.matches("[contenteditable='true'], [data-translate], #translate-label");
  }

  // True when everything under `element` can be carried by one template.
  function inlineOnly(element) {
    for (const child of element.children) {
      if (!INLINE.has(child.tagName) && !OPAQUE.has(child.tagName)) return false;
      if (!isOpaque(child) && !inlineOnly(child)) return false;
    }
    return true;
  }

  function hasOwnWords(element) {
    for (const child of element.childNodes) {
      if (child.nodeType === Node.TEXT_NODE && LETTER.test(child.nodeValue)) return true;
    }
    return false;
  }

  // Build the template key of a block and remember the elements behind each
  // placeholder number.
  function template(element, slots) {
    let out = "";
    for (const child of element.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) {
        out += child.nodeValue;
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        const n = slots.length;
        slots.push(child);
        out += isOpaque(child) ? `<${n}/>` : `<${n}>${template(child, slots)}</${n}>`;
      }
    }
    return out;
  }

  function normalize(text) {
    return text.replace(/\s+/g, " ").trim();
  }

  function markUnit(element) {
    const slots = [];
    const key = normalize(template(element, slots));
    // Keep each wrapper's own attributes; its children are rebuilt on render.
    units.set(element, { key, slots });
    seen.add(key);
    for (const slot of slots) markAttributes(slot);
    element.setAttribute("data-i18n-unit", "");
    return element;
  }

  // Render a template into `parent`, reusing the original slot elements.
  function render(parent, text, slots) {
    const stack = [parent];
    let last = 0;
    const used = new Set();
    TOKEN.lastIndex = 0;
    const top = () => stack[stack.length - 1];
    let match;
    while ((match = TOKEN.exec(text))) {
      if (match.index > last) top().append(text.slice(last, match.index));
      last = TOKEN.lastIndex;
      const [_, self, open, close] = match;
      if (self !== undefined) {
        const slot = slots[Number(self)];
        if (slot && !used.has(slot)) { used.add(slot); top().append(slot); }
      } else if (open !== undefined) {
        const slot = slots[Number(open)];
        if (slot && !used.has(slot)) {
          used.add(slot);
          slot.textContent = "";
          top().append(slot);
          stack.push(slot);
        } else {
          stack.push(document.createDocumentFragment()); // dropped
        }
      } else if (close !== undefined && stack.length > 1) {
        stack.pop();
      }
    }
    if (last < text.length) top().append(text.slice(last));
  }

  function renderUnit(element) {
    const unit = units.get(element);
    if (!unit) return;
    const value = activeBundle.strings[unit.key] || unit.key;
    if (element.dataset.i18nShown === value) return;
    element.textContent = "";
    render(element, value, unit.slots);
    element.dataset.i18nShown = value;
  }

  // Fallback for text that shares its parent with block children: translate
  // each text run on its own.
  function wrapText(node) {
    const raw = node.nodeValue;
    const text = raw.trim();
    if (!LETTER.test(text)) return null;
    const start = raw.indexOf(text);
    const marker = document.createElement("span");
    marker.dataset.i18n = text;
    seen.add(text);
    marker.dataset.i18nPrefix = raw.slice(0, start);
    marker.dataset.i18nSuffix = raw.slice(start + text.length);
    marker.textContent = text;
    node.replaceWith(marker);
    return marker;
  }

  function markAttributes(element) {
    if (protectedNode(element)) return;
    let sources = attrSources.get(element);
    for (const name of ATTRIBUTES) {
      const value = element.getAttribute(name);
      if (!value) continue;
      if (!sources) {
        sources = {};
        attrSources.set(element, sources);
      }
      if (!(name in sources)) sources[name] = value;
    }
  }

  // Find the translatable pieces under `root` and record their English source.
  function collect(root, found) {
    if (root.nodeType === Node.TEXT_NODE) {
      const parent = root.parentElement;
      if (!parent || protectedNode(parent)) return;
      const unit = parent.closest("[data-i18n-unit]");
      if (unit) { found.add(markUnit(unit)); return; }
      if (parent.closest("[data-i18n]")) return;
      if (inlineOnly(parent) && hasOwnWords(parent) && parent !== document.body) {
        found.add(markUnit(parent));
        return;
      }
      const marker = wrapText(root);
      if (marker) found.add(marker);
      return;
    }
    if (root.nodeType !== Node.ELEMENT_NODE) return;
    // <select> is protected (its value is data) but its option labels are text.
    if (root.tagName === "SELECT" || root.tagName === "OPTION" || root.tagName === "OPTGROUP") {
      if (root.closest("[translate='no']")) return;
      if (root.tagName === "OPTION") {
        if (!root.dataset.i18n && LETTER.test(root.textContent)) root.dataset.i18n = root.textContent.trim();
        if (root.dataset.i18n) { seen.add(root.dataset.i18n); found.add(root); }
      } else {
        for (const option of root.querySelectorAll("option")) collect(option, found);
      }
      return;
    }
    if (protectedNode(root)) return;
    markAttributes(root);
    if (units.has(root)) { found.add(markUnit(root)); return; }
    const enclosing = root.parentElement && root.parentElement.closest("[data-i18n-unit]");
    if (enclosing) { found.add(markUnit(enclosing)); return; }
    if (root !== document.body && inlineOnly(root) && hasOwnWords(root)) {
      found.add(markUnit(root));
      return;
    }
    for (const child of [...root.childNodes]) {
      if (child.nodeType === Node.TEXT_NODE) {
        if (LETTER.test(child.nodeValue) && !root.closest("[data-i18n]")) {
          const marker = wrapText(child);
          if (marker) found.add(marker);
        }
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        collect(child, found);
      }
    }
  }

  function translateAttributes(root) {
    const elements = [root, ...(root.querySelectorAll ? root.querySelectorAll("*") : [])];
    for (const element of elements) {
      const sources = attrSources.get(element);
      if (!sources) continue;
      for (const [name, value] of Object.entries(sources)) {
        const translated = activeBundle.attributes[name] && activeBundle.attributes[name][value];
        const next = translated || value;
        if (element.getAttribute(name) !== next) element.setAttribute(name, next);
      }
    }
  }

  function renderOne(element) {
    if (units.has(element)) { renderUnit(element); return; }
    const key = element.dataset.i18n;
    const value = activeBundle.strings[key] || key;
    const rendered = element.tagName === "OPTION"
      ? value
      : `${element.dataset.i18nPrefix || ""}${value}${element.dataset.i18nSuffix || ""}`;
    if (element.textContent !== rendered) element.textContent = rendered;
  }

  function apply(root) {
    const found = new Set();
    collect(root, found);
    for (const element of found) renderOne(element);
    if (root.nodeType === Node.ELEMENT_NODE) translateAttributes(root);
    else if (root.parentElement) translateAttributes(root.parentElement);
  }

  function applyAll() {
    for (const element of document.querySelectorAll("[data-i18n-unit], [data-i18n]")) renderOne(element);
    translateAttributes(document.body);
    document.title = activeBundle.strings[originalTitle] || originalTitle;
  }

  async function loadBundle(lang) {
    if (bundles.has(lang)) return bundles.get(lang);
    const url = new URL(`i18n/${lang}.json`, scriptUrl);
    const response = await fetch(url);
    if (!response.ok) throw new Error(`Could not load ${lang} translation bundle (${response.status})`);
    const bundle = await response.json();
    bundles.set(lang, bundle);
    return bundle;
  }

  function syncUrl(lang) {
    const url = new URL(location.href);
    if (lang === "en") url.searchParams.delete("lang");
    else url.searchParams.set("lang", lang);
    history.replaceState(history.state, "", `${url.pathname}${url.search}${url.hash}`);
  }

  function syncInternalLinks(root = document) {
    const links = [
      ...(root.matches && root.matches("a[href]") ? [root] : []),
      ...(root.querySelectorAll ? root.querySelectorAll("a[href]") : []),
    ];
    for (const link of links) {
      const url = new URL(link.href, location.href);
      if (url.origin !== location.origin) continue;
      if (language === "en") url.searchParams.delete("lang");
      else url.searchParams.set("lang", language);
      const next = `${url.pathname}${url.search}${url.hash}`;
      if (link.getAttribute("href") !== next) link.setAttribute("href", next);
    }
  }

  // Our own DOM writes must not be read back as new English source text.
  function quiet(fn) {
    fn();
    if (observer) observer.takeRecords();
  }

  async function setLanguage(next, persist = true) {
    if (!LANGUAGES.includes(next)) return;
    const bundle = await loadBundle(next);
    language = next;
    activeBundle = bundle;
    document.documentElement.lang = next;
    if (persist) {
      try { localStorage.setItem("lowlvl_lang", next); } catch (_) { /* storage unavailable */ }
      syncUrl(next);
    }
    quiet(() => {
      syncInternalLinks();
      const label = document.getElementById("translate-label");
      if (label) label.textContent = NAMES[next];
      applyAll();
    });
    document.dispatchEvent(new CustomEvent("lowlvl:languagechange", { detail: { language: next } }));
  }

  function closeMenu(button, menu) {
    menu.hidden = true;
    button.setAttribute("aria-expanded", "false");
  }

  function setupSwitcher() {
    const button = document.getElementById("translate-btn");
    const menu = document.getElementById("translate-menu");
    if (!button || !menu) return;
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      const open = menu.hidden;
      menu.hidden = !open;
      button.setAttribute("aria-expanded", String(open));
    });
    menu.addEventListener("click", (event) => {
      const choice = event.target.closest("[data-translate]");
      if (!choice) return;
      closeMenu(button, menu);
      setLanguage(choice.dataset.translate).catch((error) => console.error(error));
    });
    document.addEventListener("click", (event) => {
      if (!menu.contains(event.target) && !button.contains(event.target)) closeMenu(button, menu);
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape") closeMenu(button, menu);
    });
  }

  // Page scripts write English text at run time (status lines, dialogs). Read
  // it as new source text and translate it.
  function onMutations(records) {
    const roots = new Set();
    for (const record of records) {
      const target = record.target.nodeType === Node.ELEMENT_NODE ? record.target : record.target.parentElement;
      if (!target || protectedNode(target)) continue;
      const unit = target.closest("[data-i18n-unit]");
      if (unit) {
        delete unit.dataset.i18nShown;
        units.delete(unit);
        roots.add(unit);
        continue;
      }
      if (record.type === "characterData") { roots.add(target); continue; }
      for (const node of record.addedNodes) {
        if (node.isConnected && (node.nodeType === Node.ELEMENT_NODE || node.nodeType === Node.TEXT_NODE)) roots.add(node);
      }
    }
    if (!roots.size) return;
    quiet(() => {
      for (const root of roots) {
        if (!root.isConnected) continue;
        apply(root);
        syncInternalLinks(root.nodeType === Node.ELEMENT_NODE ? root : root.parentElement || document);
      }
    });
  }

  function init() {
    setupSwitcher();
    originalTitle = document.title;
    quiet(() => collect(document.body, new Set()));
    observer = new MutationObserver(onMutations);
    observer.observe(document.body, { childList: true, characterData: true, subtree: true });
    window.addEventListener("popstate", () => setLanguage(sourceLanguage(), true).catch((error) => console.error(error)));
    setLanguage(sourceLanguage()).catch((error) => console.error(error));
    window.lowlvlI18n = {
      languages: LANGUAGES,
      // Controls rendered inside the simulated terminal keep code and filenames literal.
      label: key => activeBundle?.studio?.[key] || activeBundle?.strings?.[key] || key,
      setLanguage: (lang) => setLanguage(lang),
      // Source strings on this page, for the bundle completeness check.
      keys: () => [
        ...new Set([
          ...[...document.querySelectorAll("[data-i18n-unit]")].map((el) => units.get(el) && units.get(el).key),
          ...[...document.querySelectorAll("[data-i18n]")].map((el) => el.dataset.i18n),
          originalTitle,
        ].filter((key) => key && LETTER.test(key))),
      ],
      seen: () => [...seen].filter((key) => LETTER.test(key)),
      attributeKeys: () => {
        const out = [];
        for (const element of document.querySelectorAll("*")) {
          const sources = attrSources.get(element);
          if (sources) for (const [name, value] of Object.entries(sources)) out.push([name, value]);
        }
        return out;
      },
    };
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init, { once: true });
  else init();
})();
