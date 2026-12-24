# Writing exercises

Corrections, clearer hints and new exercises are welcome. The general rules are
in [../CONTRIBUTING.md](../CONTRIBUTING.md).

## License

By contributing, you agree that lessons, problems and hints are published under
CC BY-NC-SA 4.0, and code under Apache-2.0. See [LICENSE](LICENSE).

## A new exercise

An exercise consists of these files:

```text
learn/exercises/l3-parity/exercise.toml           problem, hints, checks
learn/exercises/l3-parity/starter/parity.c        what the student gets
learn/exercises/l3-parity/tests/test_parity.c     how it is checked
learn/solutions/l3-parity/parity.c                a reference solution
```

1. Copy the folder of an exercise with the same `mode`, and choose a new id. It
   starts with the level, such as `l3-`.
2. Write `exercise.toml`. `order` gives the place within the level.
3. Write the solution first, then the test, then the starter files.
4. Add the exercise to the list in `docs/wiki/roadmap/level-<n>.md`, in the form
   ``- `l3-parity`: Compute a parity bit``. A test compares id and title.
5. Run the checks at the end of this page.

### exercise.toml

```toml
id = "l3-parity"
title = "Compute a parity bit"
level = 3
order = 20
category = "digital"
mode = "host-c"
starter_files = ["parity.c", "parity.h"]
problem = """
What to do, with all numbers and names that the test uses.
"""
hints = ["The idea.", "The method.", "Almost the answer."]

[[book_refs]]
book = "Digital Design, 6th ed. (Mano, Ciletti)"
section = "§3.8 Exclusive-OR Function"
pages = "PDF pp. 224-233"

[[rules]]                      # optional: text the solution must or must not contain
file = "parity.c"
forbid = ["__builtin"]
why = "the parity is computed by your own code"

[test_harness]                 # depends on the mode
sources = ["parity.c"]
tests = ["test_parity.c"]
```

| `mode` | Checks | Good example |
|---|---|---|
| `measurement`, `datasheet` | Numbers with units, or short text | `l1-ohms-law`, `l2-datasheet-limits` |
| `circuit-sim` | A netlist (`.cir`) or a lowlvl-sim circuit (`.lsim`) | `l1-voltage-divider`, `l1-first-circuit` |
| `circuit-build` | A schematic wired on a breadboard (`.lsim`): safety, parts, measurements. Never the layout | `l1-build-led`, `l2-build-rc-step` |
| `co-sim-build` | The same, with the student's firmware running in that circuit | `l5-build-arduino-io` |
| `host-c`, `host-cpp` | A test program on the computer, with sanitizers | `l3-parity`, `l6-ring-buffer` |
| `firmware-sim` | Firmware on a simulated ATmega328P or RV32I | `l5-button-led`, `l8-sum-array` |

A spelling mistake in a key is an error. All fields are in
[`crates/lowlvl-learn/src/manifest.rs`](../crates/lowlvl-learn/src/manifest.rs)
and `crates/lowlvl-learn/src/verify/`.

### Breadboard builds

`circuit-build` and `co-sim-build` grade what a circuit does. No key names a
hole or a position. The checker matches the parts of `inventory` to the circuit
by kind, value and connections, so equal parts are interchangeable.

- `[test_harness.safety]` runs first, in every position of the switches. After a
  short circuit nothing else is measured.
- `[test_harness.nodes]` names a test point by the parts that meet there:
  `V_OUT = ["R1", "R2"]`. `VCC`, `3V3` and `GND` always exist.
- Use `between` for a part only if its place matters electrically, such as a
  pull-up. In a series circuit the order is free.
- Checks: `component_current`, `component_voltage`, `node_voltage`,
  `continuity`, `button_transition`, `rc_time_constant`, `waveform_check`, and
  `co_sim_check` for steps with the firmware running.

The schematic is `docs/wiki/assets/schematics/<id>.svg`. Draw it with
`currentColor`, so that it follows the theme, and put a dot on every joint.

## What makes a good exercise

- The problem states everything the test expects. Nobody should have to guess a
  name, a unit or a rounding.
- One new idea at a time. It takes 10 to 30 minutes.
- The name of a check says what is right when it passes, such as
  "22.4 degrees: still on".
- The test accepts every correct solution, not only yours.
- **The test finds wrong solutions.** Put typical mistakes into your solution,
  one at a time: off by one, a missing `volatile`, a wrong byte order, a forgotten
  error check. If the check still passes, improve the test.
- Circuits use low voltages. Name the danger if somebody could build the circuit
  with higher ones.

## Lessons

Each lesson has the same six sections, in the same order: Prerequisites & Unlock
Requirement, Core Concept, Worked Example, Common Pitfalls & Safety Notes,
Hands-On Exercises, Book References. Lessons are in English for now.

Write in your own words, and name the book, section and page. Never commit a
book, or text or figures copied from one. `scripts/index-books.py` lists the
sections and page numbers of your own PDF files. `.gitignore` keeps the PDFs and
that index out of the repository.

## Before you commit

```sh
cargo run --release -p lowlvl-learn -- verify-solutions
cargo test -p lowlvl-learn
python3 scripts/build-wiki.py
```

`verify-solutions` checks that each reference solution passes and that the
untouched starter files fail. `--level 3` checks only one level. The pages in
`website/wiki/` belong in the same commit.
