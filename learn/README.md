# Learning Roadmap

Exercises for the `lowlvl` program. Students start at
[docs/wiki/roadmap/start.md](../docs/wiki/roadmap/start.md). This page is for
people who write exercises.

| Folder | Content |
|---|---|
| `exercises/<id>/exercise.toml` | Problem, hints, book references and checks |
| `exercises/<id>/starter/` | What the student gets |
| `exercises/<id>/tests/` | Test programs, linker scripts and circuits |
| `solutions/<id>/` | Reference solutions; never part of the program |
| `support/` | `lowlvl_test.h` and the ATmega328P register mock |

The `id` starts with the level: `l5-blink-millis`. An exercise has three hints:
an idea, a method, and almost the answer.

| `mode` | Checks |
|---|---|
| `measurement`, `datasheet` | Numbers with units, or short text, in `answers.toml` |
| `circuit-sim` | A text netlist (`.cir`) or a lowlvl-sim circuit (`.lsim`) |
| `host-c`, `host-cpp` | A test program with strict warnings and sanitizers |
| `firmware-sim` | Firmware on a simulated ATmega328P or RV32I core |

Before you commit, run:

```sh
cargo run --release -p lowlvl-learn -- verify-solutions
```

For every exercise, the untouched starter files have to fail and the reference
solution has to pass.

## Books

Write lessons in your own words and name the book, chapter and page. Never
commit a book or text copied from one. `scripts/index-books.py` lists the
chapters and page numbers of your own PDF files; `.gitignore` keeps the PDFs
and that index out of the repository.
