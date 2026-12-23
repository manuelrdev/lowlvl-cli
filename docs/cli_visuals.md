# Colors and components

The look shared by the website, the wiki, lowlvl-cli, lowlvl-desktop and lowlvl-sim.
The linked files are the source; `scripts/check-contrast.py` checks their colors in CI.

## Colors

| Role | Web, dark | Web, light | Lowlvl Dark (terminal, desktop, simulator) |
|---|---|---|---|
| Background | `#0b0e12` | `#f7f8fa` | `#0c0e14` |
| Second background | `#10141a` | `#eef1f4` | `#131620` |
| Raised panel | `#131820` | `#ffffff` | `#1a1e2c` |
| Border | `#232b35` | `#dde2e8` | `#2a3142` |
| Text | `#d7dee7` | `#1b2129` | `#e2e8f0` |
| Muted text | `#7e8a99` | `#5f6b7a` | `#7b88a1` |
| Accent | `#2ec4b6` | `#0b7a70` | `#38bdf8` |
| Second accent | `#5ee0d3` | `#085e56` | `#f59e0b` |
| Text on a solid accent | `#04211e` | `#ffffff` | – |
| Good | `#8bd17c` | `#2a7538` | `#4ade80` |
| Warning | `#ffc857` | `#875600` | `#fbbf24` |
| Error | `#ff5c6c` | `#c22a3a` | `#f87171` |
| Line numbers | – | – | `#606c85` |
| Comments | – | – | `#7c889c` |

Sources: [`style.css`](../website/assets/style.css), [`wiki.css`](../website/wiki/assets/wiki.css)
and [`lowlvl-dark.toml`](../crates/lowlvl-core/themes/lowlvl-dark.toml).

## Rules

- Text has a contrast of at least 4.5:1, line numbers and other secondary marks 3:1. The web
  palettes, Lowlvl Dark and High Contrast Mono must pass. The other themes keep the colors of
  their originals and are only reported.
- The text of a selected row is adjusted to 4.5:1 in every true-color theme
  ([`style.rs`](../crates/lowlvl-tui/src/style.rs)).
- Color never stands alone: a state also has a word or a mark (`✔`, `✖`, `HIGH`, *not installed*).
- With "reduce motion", the website and wiki show no animations or transitions.
- Website and wiki share one Auto/Dark/Light setting (`lowlvl-wiki-theme` in the browser).
- The RAM bar is full at 64 MB in the terminal and 256 MB in lowlvl-desktop. It warns at 60%
  and turns red at 85% ([`telemetry.rs`](../crates/lowlvl-tui/src/telemetry.rs)).

## Guided Learning

[`wiki_learn.py`](../scripts/wiki_learn.py) builds the pages from [`docs/wiki/learn`](wiki/learn).

| Part | Look |
|---|---|
| Hub | Overall progress, the next lesson, "How do you want to work?", one card per module |
| Lesson head | Module and step, minutes, a pill for each way to do it, goals in a panel |
| Steps | Predict, Run, Investigate, Modify, Make; always in this order |
| Lab cards | Playground, simulator, board or terminal; the playground card is full width |
| Quiz | Radio buttons; the answer is explained beside an amber or green bar, in words |
| Hints | Three closed sections: a nudge, where to look, the solution |
| Checklist and footer | Checkboxes, then *Mark Lesson Complete* as the one solid button |
| Playground | The same goal in a panel above the editor, and a link back to the lesson |
| Terminal | `lowlvl-cli learn`: `[✔]` done, `[ ]` open, `← next`, `↳` before a fix |

Progress stays on the computer: `lowlvl_learn_v1` in the browser, `learn-progress.json` in the
settings folder for the terminal. The wiki can import the terminal's file. They are not kept in
step automatically.

## Known differences

- The web is teal; the terminal and the simulator are sky blue with amber.
- The playground is a model of the IDE, not the program itself. It has no `learn` command and no
  *Guided Learning* entry in its palette.
- lowlvl-cli uses your terminal's font. lowlvl-desktop and lowlvl-sim use DejaVu Sans Mono.
- Lesson texts are in English. The rest of the site is in eight languages.
- A theme that is not installed is shown as Lowlvl Dark, and lowlvl-sim says so.
