// SPDX-License-Identifier: Apache-2.0
//! Prints one frame of the real Serial Plotter view, fed with `label:value`
//! lines, as ANSI text. `scripts/capture-svg.py` turns it into
//! `docs/assets/plotter.svg`.
//!
//! The data takes the same path as bytes from a board (`PlotView::feed`); only
//! the serial port is left out, because macOS can't open a pseudo-terminal as
//! one. Run: `cargo run --release -p lowlvl-tui --example plotter_snapshot`.

use std::fmt::Write as _;

use lowlvl_tui::style::Palette;
use lowlvl_tui::views::serial::PlotView;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::{Color, Modifier};

const COLS: u16 = 110;
const ROWS: u16 = 32;

fn sgr_color(out: &mut String, color: Color, fg: bool) {
    let (base, bright, ext) = if fg { (30, 90, 38) } else { (40, 100, 48) };
    let code = match color {
        Color::Reset => {
            let _ = write!(out, "\x1b[{}m", if fg { 39 } else { 49 });
            return;
        }
        Color::Black => base,
        Color::Red => base + 1,
        Color::Green => base + 2,
        Color::Yellow => base + 3,
        Color::Blue => base + 4,
        Color::Magenta => base + 5,
        Color::Cyan => base + 6,
        Color::Gray => base + 7,
        Color::DarkGray => bright,
        Color::LightRed => bright + 1,
        Color::LightGreen => bright + 2,
        Color::LightYellow => bright + 3,
        Color::LightBlue => bright + 4,
        Color::LightMagenta => bright + 5,
        Color::LightCyan => bright + 6,
        Color::White => bright + 7,
        Color::Indexed(i) => {
            let _ = write!(out, "\x1b[{ext};5;{i}m");
            return;
        }
        Color::Rgb(r, g, b) => {
            let _ = write!(out, "\x1b[{ext};2;{r};{g};{b}m");
            return;
        }
    };
    let _ = write!(out, "\x1b[{code}m");
}

fn main() {
    let registry = lowlvl_core::theme::ThemeRegistry::load(None);
    let pal = Palette::new(registry.resolve("Lowlvl Dark").0);

    let mut view = PlotView::new("/dev/cu.usbmodem1101");
    for sample in 0..420 {
        let t = f64::from(sample);
        let temp = 23.0 + 4.0 * (t / 18.0).sin();
        let humidity = 50.0 + 12.0 * (t / 25.0).cos();
        view.feed(format!("temp:{temp:.2},humidity:{humidity:.2},target:25.00\r\n").as_bytes());
    }

    let mut terminal = Terminal::new(TestBackend::new(COLS, ROWS)).expect("test backend");
    terminal
        .draw(|f| view.render(f, f.area(), &pal, true))
        .expect("draw");

    let buffer = terminal.backend().buffer();
    let mut out = String::from("\x1b[2J\x1b[H");
    for y in 0..ROWS {
        let _ = write!(out, "\x1b[{};1H", y + 1);
        for x in 0..COLS {
            let cell = &buffer[(x, y)];
            out.push_str("\x1b[0m");
            sgr_color(&mut out, cell.fg, true);
            sgr_color(&mut out, cell.bg, false);
            if cell.modifier.contains(Modifier::BOLD) {
                out.push_str("\x1b[1m");
            }
            if cell.modifier.contains(Modifier::ITALIC) {
                out.push_str("\x1b[3m");
            }
            out.push_str(cell.symbol());
        }
    }
    out.push_str("\x1b[0m");
    print!("{out}");
}
