// SPDX-License-Identifier: Apache-2.0
const { chromium } = require("playwright");
const fs = require("node:fs");
const path = require("node:path");
const dir = process.argv[2];

(async () => {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1540, height: 776 }, deviceScaleFactor: 2 });
    await page.setContent(`<style>
      body { margin:10px; background:#0c0e14; display:grid; grid-template-columns:repeat(152,10px);
        grid-auto-rows:18px; font:16px/18px "JetBrains Mono","SF Mono","DejaVu Sans Mono",monospace;
        font-variant-ligatures:none; white-space:pre; }
      span { width:10px; height:18px; text-align:center; }
    </style><body></body>`);
    for (const file of fs.readdirSync(dir).sort()) {
      const cells = JSON.parse(fs.readFileSync(path.join(dir, file)));
      await page.evaluate(async cells => {
        document.body.replaceChildren(...cells.map(([color, background, bold, symbol]) => {
          const el = document.createElement("span");
          Object.assign(el.style, {color, background, fontWeight: bold === "1" ? 700 : 400});
          el.textContent = symbol;
          return el;
        }));
        await document.fonts.ready;
        for (const [i, el] of Array.from(document.body.children).entries()) {
          const r = el.getBoundingClientRect();
          if (r.x !== 10 + i%152*10 || r.y !== 10 + Math.floor(i/152)*18 || el.textContent !== cells[i][3])
            throw Error("Cell mismatch at " + i);
        }
      }, cells);
      const png = await page.screenshot({type:"png",scale:"device"});
      if (png.readUInt32BE(16) !== 3080 || png.readUInt32BE(20) !== 1552) throw Error("Wrong DPR");
      for (const out of ["docs/assets","website/assets/screenshots"])
        fs.writeFileSync(path.join(out, path.parse(file).name + ".png"),png);
    }
  } finally { await browser.close(); }
})().catch(error => {console.error(error); process.exitCode = 1;});
