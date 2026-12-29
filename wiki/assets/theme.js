/* SPDX-License-Identifier: Apache-2.0 */
/* Runs before first paint: applies the saved color theme (auto | light | dark). */
"use strict";
(function () {
  var t = "auto";
  try { t = localStorage.getItem("lowlvl-wiki-theme") || "auto"; } catch (e) { /* storage off */ }
  document.documentElement.setAttribute("data-theme", t);
})();
