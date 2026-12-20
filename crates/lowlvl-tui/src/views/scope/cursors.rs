// SPDX-License-Identifier: Apache-2.0
//! Terminal-cell overlay. The canvas owns signal pixels; only a crossing
//! marker may overwrite a nonempty trace cell.
use super::{Frame, Palette, PlotView, Rect, Slot, StudioConfig};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use std::collections::VecDeque;

pub(super) struct Window {
    pub area: Rect,
    pub chart: Rect,
    pub start: usize,
    pub end: usize,
    pub bot: f64,
    pub top: f64,
}
pub(super) fn column(r: Rect, at: f64) -> u16 {
    r.x + (at * f64::from(r.width.saturating_sub(1))).round() as u16
}
fn blend(a: Color, b: Color, p: u16) -> Color {
    let (Color::Rgb(r, g, b), Color::Rgb(x, y, z)) = (a, b) else {
        return a;
    };
    let mix = |u: u8, v: u8| ((u16::from(u) * (100 - p) + u16::from(v) * p) / 100) as u8;
    Color::Rgb(mix(r, x), mix(g, y), mix(b, z))
}
fn colors(bg: Color) -> [Color; 2] {
    if matches!(bg,Color::Rgb(r,g,b) if 3*r as u16+6*g as u16+b as u16>1450) {
        [Color::Rgb(0, 103, 139), Color::Rgb(157, 79, 0)]
    } else {
        [Color::Rgb(69, 225, 255), Color::Rgb(255, 186, 62)]
    }
}
pub(super) fn sample_index(history: &VecDeque<f64>, t: f64) -> f64 {
    let right = history.partition_point(|v| *v < t);
    if right == 0 {
        return 0.;
    }
    if right == history.len() {
        return (right - 1) as f64;
    }
    let left = right - 1;
    left as f64 + (t - history[left]) / (history[right] - history[left])
}
pub(super) fn interpolate(v: &VecDeque<f64>, at: f64, step: bool) -> f64 {
    let i = at.floor() as usize;
    let a = v[i];
    if step || at.fract() == 0. {
        a
    } else {
        a + (v[i + 1] - a) * at.fract()
    }
}
pub(super) fn level(r: Rect, y: f64, bot: f64, top: f64) -> Option<u16> {
    // The Braille canvas floors the dot coordinate before packing four rows.
    (bot..=top)
        .contains(&y)
        .then(|| r.y + (((top - y) / (top - bot) * (4. * f64::from(r.height) - 1.)) as u16 / 4))
}
fn bracket(gap: usize, ms: f64, dy: f64) -> String {
    if gap < 4 {
        return String::new();
    }
    if ms <= 0. {
        return format!("├{}┤", "─".repeat(gap - 1));
    }
    let hz = 1000. / ms;
    let mut options = Vec::new();
    if gap >= 30 {
        options.push(format!(" Δt {ms:.2}ms · {hz:.1}Hz · ΔY {dy:+.2} "));
        options.push(format!("Δt{ms:.1}ms {hz:.0}Hz ΔY{dy:+.2}"));
    }
    if gap >= 14 {
        options.push(format!(" Δt {ms:.1}ms · {hz:.0}Hz "));
        options.push(format!("Δt{ms:.0}ms {hz:.0}Hz"));
    }
    options.push(format!(" {ms:.1}ms "));
    options.push(format!("{ms:.0}ms"));
    let label = options
        .into_iter()
        .find(|s| s.chars().count() < gap)
        .unwrap_or_default();
    let n = gap - 1 - label.chars().count();
    format!("├{}{}{}┤", "─".repeat(n / 2), label, "─".repeat(n - n / 2))
}
pub(super) fn labels(r: Rect, x: [u16; 2]) -> [u16; 2] {
    let mut used = x.to_vec();
    x.map(|a| {
        let b = (1..=3)
            .flat_map(|d| [a.saturating_sub(d), a.saturating_add(d)])
            .find(|b| (r.x..r.right()).contains(b) && !used.contains(b))
            .unwrap_or(a);
        used.push(b);
        b
    })
}
pub(super) fn paint(view: &PlotView, f: &mut Frame, p: &Palette, c: &StudioConfig, w: Window) {
    let Window {
        area,
        chart: r,
        start,
        end,
        bot,
        top,
    } = w;
    let s = &view.scope;
    let bg = match p.bg_color(Slot::UiBg) {
        rgb @ Color::Rgb(..) => rgb,
        _ => Color::Rgb(20, 23, 32),
    };
    let ink = colors(bg);
    let tint = blend(bg, ink[0], 6);
    let x = s.cursors.map(|pos| column(r, pos));
    let [left, right] = [x[0].min(x[1]), x[0].max(x[1])];
    let label = labels(r, x);
    let hot = |i| s.active == Some(i) || s.hover == Some(i);
    let pill = |i: usize| {
        let style = Style::default().add_modifier(Modifier::BOLD);
        if hot(i) {
            style.fg(bg).bg(ink[i])
        } else {
            style.fg(ink[i]).bg(blend(bg, ink[i], 13))
        }
    };
    let buf = f.buffer_mut();
    for row in r.y..r.bottom() {
        for col in left + 1..right {
            buf[(col, row)].set_bg(tint);
        }
    }
    let order = if hot(0) { [1, 0] } else { [0, 1] };
    for i in order {
        let col = x[i];
        buf[(label[i], r.y - 1)]
            .set_symbol(["A", "B"][i])
            .set_style(pill(i));
        buf[(col, r.y - 1)].set_symbol("▾").set_style(pill(i));
        for y in r.y..r.bottom() {
            let cell = &mut buf[(col, y)];
            if matches!(cell.symbol(), " " | "⠀" | "│" | "┆")
                || cell.fg == p.bg_color(Slot::UiBorder)
            {
                let (line, color) = if hot(i) {
                    ("│", ink[i])
                } else {
                    ("┆", blend(bg, ink[i], 50))
                };
                cell.set_symbol(line).set_fg(color);
            }
        }
    }
    let history = &view.data.times;
    let times = s
        .cursors
        .map(|t| history[start] + t * (history[end - 1] - history[start]));
    let positions = times.map(|t| sample_index(history, t));
    let mut focus = None;
    for (channel, ch) in view.data.series.iter().take(4).enumerate() {
        if view.hidden & (1 << channel) != 0 {
            continue;
        }
        let (scale, units) = if channel == 1 {
            (c.current_scale, &c.current_units)
        } else {
            (c.scale_mv, &c.units)
        };
        let raw = positions.map(|at| interpolate(&ch.values, at, s.logic));
        let values = raw.map(|v| v * scale.max(1) as f64 / 1000.);
        let rows = std::array::from_fn::<_, 2, _>(|i| {
            let y = if s.logic && raw[i].is_finite() {
                channel as f64 + if raw[i] > s.threshold { 0.75 } else { 0. }
            } else {
                values[i]
            };
            level(r, y, bot, top)
        });
        for i in order {
            if let Some(y) = rows[i] {
                buf[(x[i], y)]
                    .set_symbol("┼")
                    .set_fg(ink[i])
                    .set_style(Modifier::BOLD);
                if focus.is_none() {
                    let col = r.x - 1 - u16::from(i == 0 && rows[0] == rows[1]);
                    buf[(col, y)]
                        .set_symbol("▸")
                        .set_fg(ink[i])
                        .set_style(Modifier::BOLD);
                }
            }
        }
        focus.get_or_insert((&ch.name, units, values));
    }
    let Some((name, unit, values)) = focus else {
        return;
    };
    let ms = (times[0] - times[1]).abs();
    let dy = values[1] - values[0];
    let dim = blend(ink[0], ink[1], 50);
    let bracket = bracket((right - left) as usize, ms, dy).replace("NaN", "—");
    buf.set_string(left, r.y - 2, bracket, Style::default().fg(dim));
    let freq = if ms > 0. {
        format!("{:.1}Hz", 1000. / ms)
    } else {
        "—".into()
    };
    let wide = area.width >= 98;
    let mut spans = vec![];
    for i in 0..2 {
        spans.push(Span::styled(["[A]", "[B]"][i], pill(i)));
        let (t, y) = (times[i], values[i]);
        let text = if wide {
            format!(" t:{t:.1}ms Y:{y:+.3}  ")
        } else {
            format!(" {t:.1}ms {y:+.2} ")
        };
        spans.push(Span::styled(text.replace("NaN", "—"), p.fg(Slot::UiFg)));
    }
    spans.push(Span::styled(
        "[Δ]",
        Style::default().fg(dim).add_modifier(Modifier::BOLD),
    ));
    let detail = if wide {
        format!(" Δt:{ms:.2}ms  1/Δt:{freq}  ΔY:{dy:+.3} {unit} · {name}")
    } else {
        format!(" {ms:.2}ms {freq} {dy:+.3}{unit} {name}")
    };
    spans.push(Span::styled(detail.replace("NaN", "—"), p.fg(Slot::UiFg)));
    f.render_widget(
        Paragraph::new(Line::from(spans)),
        Rect::new(area.x, area.bottom() - 3, area.width, 1),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};
    use unicode_width::UnicodeWidthChar;
    #[test]
    fn all_cursor_glyphs_are_single_cell() {
        for ch in "AB▾▸│┆┄┼├─┤Δ·—[] tY:+-.0123456789/msHz".chars() {
            assert_eq!(ch.width(), Some(1), "{ch}");
        }
    }
    #[test]
    fn dimensions_fit() {
        for gap in 0..140 {
            let b = bracket(gap, 14.2, 1.26);
            assert_eq!(b.chars().count(), if gap < 4 { 0 } else { gap + 1 });
            if gap >= 30 {
                assert!(b.contains("ΔY"))
            } else if gap >= 14 {
                assert!(b.contains("Hz"))
            } else if gap >= 6 {
                assert!(b.contains("ms"))
            }
        }
    }
    #[test]
    fn fractional_and_step() {
        let data = VecDeque::from([-2., 2., 6.]);
        let r = Rect::new(20, 4, 41, 10);
        for (x, y, row) in [(0.25, -1., 12), (1.5, 4., 6)] {
            let value = interpolate(&data, x, false);
            assert_eq!(value, y);
            assert_eq!(level(r, value, -2., 6.), Some(row));
        }
        assert_eq!(interpolate(&data, 0.9, true), -2.);
        for a in r.x..r.right() {
            for b in r.x..r.right() {
                let l = labels(r, [a, b]);
                assert_ne!(l[0], l[1]);
                assert!(
                    l.iter()
                        .all(|x| *x >= r.x && *x < r.right() && ![a, b].contains(x))
                );
            }
        }
    }
    #[test]
    fn reticles_and_ticks_follow_handles_across_themes() {
        let mut plot = PlotView::new("demo");
        plot.data.push_line("sin:-1 cos:1");
        plot.data.push_line("sin:1 cos:-1");
        let mut c = lowlvl_core::config::Config::default().studio;
        c.cursors = true;
        c.axes = true;
        let area = Rect::new(0, 0, 114, 24);
        let r = super::super::chart(area, &c);
        let mut term = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
        for theme in lowlvl_core::theme::ThemeRegistry::builtin().themes() {
            let p = Palette::new(theme.clone());
            term.draw(|f| plot.advanced(f, area, &p, &c)).unwrap();
            let buf = term.backend().buffer();
            let ink = plot.scope.cursors.map(|at| {
                let x = column(r, at);
                let handle = &buf[(x, r.y - 1)];
                assert_eq!(handle.symbol(), "▾");
                assert_eq!(buf[(x - 1, r.y - 1)].fg, handle.fg);
                assert_eq!(buf[(x, r.y)].symbol(), "┆");
                let row = level(r, 2. * at - 1., -1.16, 1.16).unwrap();
                for (col, sym) in [(x, "┼"), (r.x - 1, "▸")] {
                    assert_eq!(buf[(col, row)].symbol(), sym);
                    assert_eq!(buf[(col, row)].fg, handle.fg);
                }
                handle.fg
            });
            assert_ne!(ink[0], ink[1]);
        }
    }
}
