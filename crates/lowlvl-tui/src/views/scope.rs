// SPDX-License-Identifier: Apache-2.0
//! Oscilloscope over a bounded sample ring. Time derives from configured cadence.
use super::serial::PlotView;
use crate::style::Palette;
use lowlvl_core::{config::StudioConfig, theme::Slot};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode as K, MouseButton, MouseEvent, MouseEventKind as M},
    layout::Rect,
    symbols::Marker,
    widgets::{
        Paragraph,
        canvas::{Canvas, Line, Points},
    },
};
#[derive(Debug, Clone)]
pub struct Scope {
    zoom: f64,
    offset: f64,
    vertical: f64,
    cursors: [f64; 2],
    active: Option<usize>,
    drag: Option<f64>,
    logic: bool,
    pub trigger: String,
    pub preset: String,
    grid: Option<bool>,
    threshold: f64,
}
impl Default for Scope {
    fn default() -> Self {
        Self {
            zoom: 1.,
            offset: 0.,
            vertical: 0.,
            cursors: [0.25, 0.75],
            active: None,
            drag: None,
            logic: false,
            trigger: "Auto".into(),
            preset: String::new(),
            grid: None,
            threshold: 0.,
        }
    }
}
impl Scope {
    fn zoom(&mut self, factor: f64, at: f64) {
        let old = self.zoom;
        self.zoom = (old * factor).clamp(1., 128.);
        self.offset =
            (self.offset + (1. - at) * (1. / old - 1. / self.zoom)).clamp(0., 1. - 1. / self.zoom);
    }
    fn pan(&mut self, dx: f64) {
        self.offset = (self.offset + dx / self.zoom).clamp(0., 1. - 1. / self.zoom)
    }
    pub fn crossing(&self, x: f64, y: f64) -> bool {
        match self.trigger.as_str() {
            "Rising" | "Single" => x <= self.threshold && y > self.threshold,
            "Falling" => x >= self.threshold && y < self.threshold,
            _ => false,
        }
    }
}
fn chart(a: Rect, c: &StudioConfig) -> Rect {
    let pad = if c.axes { 10 } else { 1 };
    Rect::new(
        a.x + pad,
        a.y + 3,
        a.width.saturating_sub(pad + 2),
        a.height.saturating_sub(7),
    )
}
pub(crate) const KEYS: &[(char, &str)] = &[
    ('1', "1"),
    ('2', "2"),
    ('3', "3"),
    ('4', "4"),
    (' ', "Space Pause"),
    ('+', "+ Zoom"),
    ('-', "- Zoom"),
    ('r', "R Reset Zoom"),
    ('a', "A Cursor"),
    ('b', "B Cursor"),
    ('t', "Trigger"),
    ('g', "G Grid"),
    ('d', "Logic"),
    ('p', "p Settings"),
];
impl PlotView {
    pub fn scope_key(&mut self, key: K, c: &StudioConfig) {
        let key = if let K::Char(c) = key {
            K::Char(c.to_ascii_lowercase())
        } else {
            key
        };
        let s = &mut self.scope;
        match key {
            K::Char(n @ '1'..='4') => self.hidden ^= 1 << (n as u8 - b'1'),
            K::Char(' ') => self.paused = !self.paused,
            K::Char('+' | '=') => s.zoom(1.25, 0.5),
            K::Char('-') => s.zoom(0.8, 0.5),
            K::Char('a' | 'b') => s.active = Some(usize::from(key == K::Char('b'))),
            K::Char('g') => s.grid = Some(!s.grid.unwrap_or(c.grid)),
            K::Char('d') => s.logic = !s.logic,
            K::Char('t') => {
                s.trigger = match s.trigger.as_str() {
                    "Auto" => "Rising",
                    "Rising" => "Falling",
                    "Falling" => "Single",
                    _ => "Auto",
                }
                .into();
                self.paused = false;
            }
            K::Char('r' | 'R') => {
                *s = Scope {
                    trigger: c.trigger.clone(),
                    ..Default::default()
                };
                self.paused = false;
            }
            K::Up => s.vertical += 0.1,
            K::Down => s.vertical -= 0.1,
            K::Left | K::Right => {
                let dx = if key == K::Left { -0.02 } else { 0.02 };
                if let Some(i) = s.active {
                    s.cursors[i] = (s.cursors[i] + dx).clamp(0., 1.)
                } else {
                    s.pan(-dx)
                }
            }
            K::Char('x') => s.active = None,
            K::Char('[') => s.threshold -= 0.1,
            K::Char(']') => s.threshold += 0.1,
            _ => {}
        }
    }
    pub fn pointer(&mut self, a: Rect, m: MouseEvent, c: &StudioConfig) {
        if m.row == a.y && matches!(m.kind, M::Down(MouseButton::Left)) {
            let mut x = a.x;
            for &(key, label) in KEYS {
                x += label.len() as u16 + 3;
                if m.column < x {
                    self.scope_key(K::Char(key), c);
                    break;
                }
            }
            return;
        }
        let r = chart(a, c);
        let at =
            (m.column.saturating_sub(r.x) as f64 / r.width.saturating_sub(1).max(1) as f64).min(1.);
        let s = &mut self.scope;
        match m.kind {
            M::ScrollUp | M::ScrollDown if c.wheel => {
                s.zoom(if m.kind == M::ScrollUp { 1.25 } else { 0.8 }, at)
            }
            M::Down(MouseButton::Left) => {
                s.active = (0..2)
                    .find(|&i| c.cursors && (s.cursors[i] - at).abs() * (r.width as f64) < 2.);
                s.drag = Some(at);
            }
            M::Drag(MouseButton::Left) => {
                if let Some(i) = s.active {
                    s.cursors[i] = at
                } else if let Some(old) = s.drag {
                    s.pan(at - old)
                }
                s.drag = Some(at);
            }
            M::Up(_) => s.drag = None,
            _ => {}
        }
    }
    pub fn advanced(&self, f: &mut Frame, a: Rect, p: &Palette, c: &StudioConfig) {
        if a.height < 10 || a.width < 24 {
            return;
        }
        let chart = chart(a, c);
        let s = &self.scope;
        let row = |y| Rect::new(a.x, y, a.width, 1);
        let accent = p.fg(Slot::UiAccent);
        let keys = KEYS
            .iter()
            .map(|(k, l)| {
                format!(
                    "[{}] ",
                    if *k == ' ' && self.paused {
                        "Space Play "
                    } else {
                        l
                    }
                )
            })
            .collect::<String>();
        f.render_widget(Paragraph::new(keys).style(accent), row(a.y));
        let Some(first) = self.data.series.first() else {
            f.render_widget(Paragraph::new("Waiting for numeric samples…"), row(a.y + 2));
            return;
        };
        let v = &first.values;
        let n = v.len();
        if n == 0 {
            return;
        }
        let scale = c.scale_mv.max(1) as f64 / 1000.;
        let current_scale = c.current_scale.max(1) as f64 / 1000.;
        let len = ((n as f64 / s.zoom).round() as usize).max(2).min(n);
        let mut start = (n - len).saturating_sub((s.offset * n as f64).round() as usize);
        if matches!(s.trigger.as_str(), "Rising" | "Falling")
            && let Some(j) = (1..=start).rev().find(|&i| s.crossing(v[i - 1], v[i]))
        {
            start = j;
        }
        let end = start + len;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut sum = 0.;
        let mut count = 0;
        let mut power = 0.;
        let mut pairs = 0;
        let mut peak = 0.0_f64;
        for (i, sample) in v.iter().enumerate().take(end).skip(start) {
            let x = sample * scale;
            if !x.is_finite() {
                continue;
            }
            lo = lo.min(x);
            hi = hi.max(x);
            sum += x * x;
            count += 1;
            if let Some(y) = self
                .data
                .series
                .get(1)
                .and_then(|t| t.values.get(i))
                .filter(|y| y.is_finite())
            {
                peak = peak.max(y.abs() * current_scale);
                power += x * y * current_scale;
                pairs += 1;
            }
        }
        if count == 0 {
            return;
        }
        let vpp = hi - lo;
        // Include all visible traces when fitting the shared display range.
        if self.hidden & 1 != 0 {
            lo = f64::INFINITY;
            hi = f64::NEG_INFINITY;
        }
        for (i, ch) in self.data.series.iter().enumerate().take(4).skip(1) {
            if self.hidden & (1 << i) != 0 {
                continue;
            }
            let factor = if i == 1 { current_scale } else { scale };
            for v in ch
                .values
                .iter()
                .take(end)
                .skip(start)
                .filter(|v| v.is_finite())
            {
                lo = lo.min(v * factor);
                hi = hi.max(v * factor);
            }
        }
        if !lo.is_finite() {
            f.render_widget(
                Paragraph::new("No visible samples · 1..4 toggle channels"),
                row(a.y + 2),
            );
            return;
        }
        let span = (hi - lo).max(0.001);
        let (bot, top) = if s.logic {
            (-0.2, 4.2)
        } else {
            (
                lo + span * (s.vertical - 0.08),
                hi + span * (s.vertical + 0.08),
            )
        };
        let dt = c.sample_us.max(1) as f64;
        let width = len.saturating_sub(1).max(1) as f64;
        let grid = s.grid.unwrap_or(c.grid);
        let measure = |x: f64| {
            if x >= 1000. {
                format!("{:.3} ms", x / 1000.)
            } else {
                format!("{x:.1} µs")
            }
        };
        let channels = self
            .data
            .series
            .iter()
            .enumerate()
            .take(4)
            .map(|(i, ch)| {
                format!(
                    "{}:{} {}",
                    i + 1,
                    ch.name,
                    if self.hidden & (1 << i) == 0 {
                        "●"
                    } else {
                        "○"
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("  ");
        f.render_widget(
            Paragraph::new(format!(
                " {}  ·  {} @ {:.2}  ·  {:.2}×  ·  1 Square = {} / {:.3} {}",
                channels,
                s.trigger,
                s.threshold,
                s.zoom,
                measure(width * dt / 10.),
                (top - bot) / 6.,
                c.units
            ))
            .style(accent),
            row(a.y + 1),
        );
        let canvas = Canvas::default()
            .marker(Marker::Braille)
            .background_color(p.bg_color(Slot::UiBg))
            .x_bounds([0., width])
            .y_bounds([bot, top])
            .paint(|ctx| {
                if grid {
                    let mut dots = Vec::new();
                    for i in 0..=100 {
                        for j in 0..=60 {
                            if i % 10 == 0 || j % 10 == 0 {
                                dots.push((
                                    width * i as f64 / 100.,
                                    bot + (top - bot) * j as f64 / 60.,
                                ));
                            }
                        }
                    }
                    ctx.draw(&Points {
                        coords: &dots,
                        color: p.bg_color(Slot::UiBorder),
                    });
                    ctx.layer();
                }
                for (i, ch) in self.data.series.iter().take(4).enumerate() {
                    if self.hidden & (1 << i) != 0 {
                        continue;
                    }
                    let y = |v: f64| {
                        if s.logic {
                            i as f64 + if v > s.threshold { 0.75 } else { 0. }
                        } else {
                            v * if i == 1 { current_scale } else { scale }
                        }
                    };
                    for k in start + 1..end.min(ch.values.len()) {
                        let (u, v) = (ch.values[k - 1], ch.values[k]);
                        if !u.is_finite() || !v.is_finite() {
                            continue;
                        }
                        let x = (k - start) as f64;
                        let color = p.series(i);
                        ctx.draw(&Line {
                            x1: x - 1.,
                            x2: x,
                            y1: y(u),
                            y2: if s.logic { y(u) } else { y(v) },
                            color,
                        });
                        if s.logic {
                            ctx.draw(&Line {
                                x1: x,
                                x2: x,
                                y1: y(u),
                                y2: y(v),
                                color,
                            });
                        }
                    }
                }
                if c.cursors {
                    ctx.layer();
                    for (i, at) in s.cursors.iter().enumerate() {
                        ctx.draw(&Line {
                            x1: at * width,
                            x2: at * width,
                            y1: bot,
                            y2: top,
                            color: p.series(i + 2),
                        });
                    }
                }
            });
        f.render_widget(canvas, chart);
        if c.axes {
            for j in 0..=6 {
                let y = chart.y + chart.height.saturating_sub(1) * j / 6;
                f.render_widget(
                    Paragraph::new(format!("{:>9.3}", top - (top - bot) * j as f64 / 6.))
                        .style(p.fg(Slot::PlotAxis)),
                    Rect::new(a.x, y, 10, 1),
                );
            }
            for j in 0..=5 {
                let x = chart.x + chart.width.saturating_sub(11) * j / 5;
                f.render_widget(
                    Paragraph::new(measure((start as f64 + width * j as f64 / 5.) * dt))
                        .style(p.fg(Slot::PlotAxis)),
                    Rect::new(x, chart.bottom(), 11.min(a.right() - x), 1),
                );
            }
        }
        if c.cursors {
            for (i, at) in s.cursors.iter().enumerate() {
                let x = chart.x + (at * chart.width.saturating_sub(1) as f64) as u16;
                f.render_widget(
                    Paragraph::new(if i == 0 { "A" } else { "B" }).style(accent),
                    Rect::new(x, chart.y - 1, 1, 1),
                );
            }
            let [a1, b] = s.cursors.map(|t| start + (t * width).round() as usize);
            let elapsed = dt * a1.abs_diff(b) as f64;
            let freq = if elapsed > 0. {
                format!("{:.2} Hz", 1e6 / elapsed)
            } else {
                "—".into()
            };
            let mut msg = format!(
                " A/B  Δt {}   {}   Δ{} {:.4}",
                measure(elapsed),
                freq,
                c.units,
                (v[b.min(end - 1)] - v[a1.min(end - 1)]) * scale
            );
            if let Some(ch) = self.data.series.get(1)
                && let (Some(x), Some(y)) = (ch.values.get(a1), ch.values.get(b))
            {
                msg += &format!("   ΔI {:.3} {}", (y - x) * current_scale, c.current_units);
            }
            f.render_widget(Paragraph::new(msg).style(accent), row(a.bottom() - 3));
        }
        let mut stats = format!(
            " Vpp {:.4} {}    Vrms {:.4} {}    {} samples",
            vpp,
            c.units,
            (sum / count as f64).sqrt(),
            c.units,
            len
        );
        if pairs > 0 && c.units == "V" && c.current_units == "mA" {
            stats += &format!(
                "    Ipeak {peak:.2} mA    Power {:.2} mW",
                power / pairs as f64
            );
        }
        f.render_widget(
            Paragraph::new(stats).style(p.fg(Slot::UiOk)),
            row(a.bottom() - 2),
        );
        f.render_widget(
            Paragraph::new(" A/B then ← → move   X pan   [ ] threshold   D logic   P preferences")
                .style(p.fg(Slot::UiMuted)),
            row(a.bottom() - 1),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_zoom_preserves_sample() {
        let mut s = Scope::default();
        s.zoom(2., 0.2);
        assert!((1. - s.offset - 0.8 / s.zoom - 0.2).abs() < 1e-8);
    }
    #[test]
    fn modes_persist() {
        let mut c = lowlvl_core::config::Config::default();
        assert_eq!(c.plotter_mode, lowlvl_core::config::PlotMode::Minimal);
        c.plotter_mode = lowlvl_core::config::PlotMode::Advanced;
        assert_eq!(
            lowlvl_core::config::Config::parse(&toml::to_string(&c).unwrap()).unwrap(),
            c
        );
    }
}
