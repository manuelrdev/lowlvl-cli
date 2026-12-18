// SPDX-License-Identifier: Apache-2.0
// Static, same-origin translations. Page text is translated in place; code,
// commands, file paths and editor contents are never touched.
"use strict";

(function () {
  const LANGUAGES = ["en", "es", "pt", "fr", "de", "ja", "zh", "ko"];
  const NAMES = {
    en: "English", es: "Español", pt: "Português", fr: "Français",
    de: "Deutsch", ja: "日本語", zh: "中文", ko: "한국어",
  };
  const ATTRIBUTES = ["aria-label", "placeholder", "title", "alt"];
  const scriptUrl = document.currentScript && document.currentScript.src;
  const bundles = new Map();
  const attrSources = new WeakMap();
  let language = "en";
  let activeBundle = { strings: {}, attributes: {} };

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
    for (let node = element; node && node !== document.body; node = node.parentElement) {
      if (node.getAttribute("translate") === "no" || node.matches(
        "pre, code, script, style, textarea, input, select, option, kbd, samp, svg, " +
        "[contenteditable='true'], [data-translate], #translate-label"
      )) return true;
    }
    return false;
  }

  function wrapText(node) {
    const parent = node.parentElement;
    if (!parent || !node.nodeValue.trim() || protectedNode(parent) || parent.closest("[data-i18n]")) return null;
    const raw = node.nodeValue;
    const text = raw.trim();
    const prefix = raw.slice(0, raw.indexOf(text));
    const suffix = raw.slice(raw.indexOf(text) + text.length);
    const marker = document.createElement("span");
    marker.dataset.i18n = text;
    marker.dataset.i18nPrefix = prefix;
    marker.dataset.i18nSuffix = suffix;
    marker.textContent = text;
    node.replaceWith(marker);
    return marker;
  }

  function markAttributes(element) {
    if (element.tagName === "OPTION" && !element.dataset.i18n) {
      const text = element.textContent.trim();
      if (text) element.dataset.i18n = text;
      return;
    }
    if (protectedNode(element)) return;
    let sources = attrSources.get(element);
    for (const name of ATTRIBUTES) {
      if (!element.hasAttribute(name)) continue;
      const value = element.getAttribute(name);
      if (!value) continue;
      if (!sources) {
        sources = {};
        attrSources.set(element, sources);
      }
      if (!(name in sources)) sources[name] = value;
    }
  }

  function mark(root) {
    if (root && root.nodeType === Node.ELEMENT_NODE && root.tagName === "OPTION") {
      markAttributes(root);
      return root.dataset.i18n ? [root] : [];
    }
    if (!root || protectedNode(root.nodeType === Node.ELEMENT_NODE ? root : root.parentElement)) return [];
    const changed = [];
    if (root.nodeType === Node.TEXT_NODE) {
      const marker = wrapText(root);
      if (marker) changed.push(marker);
      return changed;
    }
    if (root.nodeType === Node.ELEMENT_NODE) {
      markAttributes(root);
      if (root.dataset.i18n) changed.push(root);
    }
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const textNodes = [];
    let node;
    while ((node = walker.nextNode())) textNodes.push(node);
    for (const textNode of textNodes) {
      const marker = wrapText(textNode);
      if (marker) changed.push(marker);
    }
    if (root.querySelectorAll) {
      for (const element of root.querySelectorAll("*")) {
        markAttributes(element);
        if (element.dataset.i18n) changed.push(element);
      }
    }
    return changed;
  }

  function apply(root) {
    const elements = root ? mark(root) : [...document.querySelectorAll("[data-i18n]")];
    for (const element of elements) {
      const key = element.dataset.i18n;
      const value = activeBundle.strings[key] || key;
      const rendered = element.tagName === "OPTION"
        ? value
        : `${element.dataset.i18nPrefix || ""}${value}${element.dataset.i18nSuffix || ""}`;
      if (element.textContent !== rendered) element.textContent = rendered;
    }
    const attrs = root
      ? [root, ...(root.querySelectorAll ? root.querySelectorAll("*") : [])]
      : [...document.querySelectorAll("*")];
    for (const element of attrs) {
      const sources = attrSources.get(element);
      if (!sources) continue;
      for (const [name, value] of Object.entries(sources)) {
        const translated = activeBundle.attributes[name] && activeBundle.attributes[name][value];
        element.setAttribute(name, translated || value);
      }
    }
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
      link.href = `${url.pathname}${url.search}${url.hash}`;
    }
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
    syncInternalLinks();
    const label = document.getElementById("translate-label");
    if (label) label.textContent = NAMES[next];
    apply(document.body);
    document.dispatchEvent(new CustomEvent("lowlvl:languagechange", { detail: { language: next } }));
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
      menu.hidden = true;
      button.setAttribute("aria-expanded", "false");
      setLanguage(choice.dataset.translate);
    });
    document.addEventListener("click", (event) => {
      if (!menu.contains(event.target) && !button.contains(event.target)) {
        menu.hidden = true;
        button.setAttribute("aria-expanded", "false");
      }
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        menu.hidden = true;
        button.setAttribute("aria-expanded", "false");
      }
    });
  }

  function init() {
    setupSwitcher();
    const observer = new MutationObserver((records) => {
      for (const record of records) {
        for (const node of record.addedNodes) {
          if (node.nodeType === Node.ELEMENT_NODE || node.nodeType === Node.TEXT_NODE) {
            apply(node);
            syncInternalLinks(node);
          }
        }
      }
    });
    observer.observe(document.body, { childList: true, subtree: true });
    window.addEventListener("popstate", () => setLanguage(sourceLanguage(), true));
    setLanguage(sourceLanguage()).catch((error) => console.error(error));
    window.lowlvlI18n = { languages: LANGUAGES, setLanguage: (lang) => setLanguage(lang) };
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init, { once: true });
  else init();
})();
