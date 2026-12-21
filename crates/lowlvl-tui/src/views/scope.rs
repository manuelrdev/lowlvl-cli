// SPDX-License-Identifier: Apache-2.0
//! Oscilloscope over a bounded sample ring. Time derives from monotonic sample arrivals.
pub(crate) mod analysis;
mod cursors;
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
    hover: Option<usize>,
    logic: bool,
    pub trigger: String,
    pub preset: String,
    grid: Option<bool>,
    threshold: f64,
    manual: bool,
    pub marker: Option<(f64, String)>,
    range: Option<(f64, f64, std::time::Instant)>,
    locked: bool,
    gain: f64,
    fft: bool,
    pub export: bool,
    pub detach: bool,
    hover_point: Option<(u16, u16)>,
    window: Option<(f64, f64)>,
    hold: bool,
    envelope: Vec<(f64, f64)>,
    previous_click: Option<(u16, u16, std::time::Instant)>,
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
            hover: None,
            logic: false,
            trigger: "Auto".into(),
            preset: String::new(),
            grid: None,
            threshold: 0.,
            manual: false,
            marker: None,
            range: None,
            locked: false,
            gain: 1.,
            fft: false,
            export: false,
            detach: false,
            hover_point: None,
            window: None,
            hold: false,
            envelope: Vec::new(),
            previous_click: None,
        }
    }
}
impl Scope {
    fn zoom(&mut self, factor: f64, at: f64) {
        let old = self.zoom;
        self.zoom = (old * factor).clamp(1., 40.);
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
    let pad = if c.axes { 11 } else { 2 };
    Rect::new(
        a.x + pad,
        a.y + 3 + u16::from(c.cursors),
        a.width.saturating_sub(pad + 2),
        a.height.saturating_sub(7 + u16::from(c.cursors)),
    )
}
pub(crate) const KEYS: &[(char, &str)] = &[
    ('1', "1"),
    ('2', "2"),
    ('3', "3"),
    ('4', "4"),
    (' ', "Pause"),
    ('+', "+"),
    ('-', "-"),
    ('r', "Reset"),
    ('y', "Lock Y"),
    ('f', "FFT"),
    ('e', "Export CSV"),
    ('w', "Detach"),
    ('m', "Hold"),
    ('a', "A"),
    ('b', "B"),
    ('t', "Trigger"),
    ('g', "G Grid"),
    ('d', "Logic"),
    ('p', "P"),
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
            K::Char('y') => s.locked = !s.locked,
            K::Char('f') => s.fft = !s.fft,
            K::Char('e') => s.export = true,
            K::Char('w') => s.detach = true,
            K::Char('m') => {
                s.hold = !s.hold;
                s.envelope.clear();
            }
            K::Char('[') => {
                s.manual = true;
                s.threshold -= 0.1
            }
            K::Char(']') => {
                s.manual = true;
                s.threshold += 0.1
            }
            _ => {}
        }
    }
    /// Whether a cell is on cursor A or B (the desktop shows a resize pointer).
    pub fn near_cursor(&self, a: Rect, c: &StudioConfig, x: u16, y: u16) -> bool {
        let r = chart(a, c);
        c.cursors
            && r.width > 1
            && (r.y.saturating_sub(1)..r.bottom()).contains(&y)
            && (r.x..r.right()).contains(&x)
            && self
                .scope
                .cursors
                .iter()
                .any(|&t| cursors::column(r, t).abs_diff(x) <= 1)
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
        let hit = c.cursors
            && r.width > 1
            && (r.y.saturating_sub(1)..r.bottom()).contains(&m.row)
            && (r.x..r.right()).contains(&m.column);
        let s = &mut self.scope;
        s.hover_point = r
            .contains((m.column, m.row).into())
            .then_some((m.column, m.row));
        let handle = if hit && m.row + 1 == r.y && r.width >= 4 {
            let cols = s.cursors.map(|t| cursors::column(r, t));
            cursors::labels(r, cols)
                .iter()
                .position(|&col| col == m.column)
        } else {
            None
        };
        let nearest = (0..2)
            .min_by_key(|&i| {
                (
                    cursors::column(r, s.cursors[i]).abs_diff(m.column),
                    s.active != Some(i),
                )
            })
            .unwrap();
        s.hover = handle.or((hit
            && cursors::column(r, s.cursors[nearest]).abs_diff(m.column) <= 2)
            .then_some(nearest));
        match m.kind {
            M::ScrollUp | M::ScrollDown
                if c.wheel
                    && m.modifiers
                        .contains(ratatui::crossterm::event::KeyModifiers::SHIFT) =>
            {
                s.locked = true;
                s.gain = (s.gain * if m.kind == M::ScrollUp { 1.25 } else { 0.8 }).clamp(0.1, 40.);
            }
            M::ScrollUp | M::ScrollDown if c.wheel => {
                s.zoom(if m.kind == M::ScrollUp { 1.25 } else { 0.8 }, at)
            }
            M::Down(MouseButton::Middle) => self.paused = !self.paused,
            M::Down(b)
                if hit
                    && (b == MouseButton::Right
                        || b == MouseButton::Left
                            && m.modifiers
                                .contains(ratatui::crossterm::event::KeyModifiers::SHIFT)) =>
            {
                s.active = Some(nearest);
                // Prefer a nearby turning point or trigger edge within the hitbox.
                s.cursors[nearest] = at;
                if let Some((origin, width)) = s.window
                    && let Some((_, ch)) = self
                        .data
                        .series
                        .iter()
                        .take(4)
                        .enumerate()
                        .find(|(i, _)| self.hidden & (1 << i) == 0)
                {
                    let v = &ch.values;
                    let target = origin + at * width;
                    let radius = width * 2. / f64::from(r.width - 1);
                    let candidate = (1..v.len().saturating_sub(1))
                        .filter(|&i| {
                            let (a, b, c) = (v[i - 1], v[i], v[i + 1]);
                            (a < b && b >= c)
                                || (a > b && b <= c)
                                || (a <= s.threshold && b > s.threshold)
                                || (a >= s.threshold && b < s.threshold)
                        })
                        .map(|i| self.data.times[i])
                        .filter(|t| {
                            *t >= origin && *t <= origin + width && (t - target).abs() <= radius
                        })
                        .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()));
                    if let Some(t) = candidate {
                        s.cursors[nearest] = ((t - origin) / width).clamp(0., 1.);
                    }
                }
                s.drag = None;
            }
            M::Down(MouseButton::Left) => {
                if s.previous_click.is_some_and(|(x, y, t)| {
                    x == m.column && y == m.row && t.elapsed().as_millis() < 350
                }) {
                    self.scope_key(K::Char('r'), c);
                    return;
                }
                s.previous_click = Some((m.column, m.row, std::time::Instant::now()));
                s.active = s.hover;
                s.drag = Some(at);
            }
            M::Drag(MouseButton::Left) if s.drag.is_some() => {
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
    pub fn advanced(&mut self, f: &mut Frame, a: Rect, p: &Palette, c: &StudioConfig) {
        if a.height < 10 || a.width < 24 {
            return;
        }
        let chart = chart(a, c);
        let s = &mut self.scope;
        if self.data.capacity != c.samples.clamp(16, 4096) {
            self.data.set_capacity(c.samples.clamp(16, 4096));
        }
        if s.preset != c.trigger {
            s.preset.clone_from(&c.trigger);
            s.trigger.clone_from(&c.trigger);
        }
        let row = |y| Rect::new(a.x, y, a.width, 1);
        let accent = p.fg(Slot::UiAccent);
        let keys = KEYS
            .iter()
            .map(|(k, l)| format!("[{}] ", if *k == ' ' && self.paused { "Play " } else { l }))
            .collect::<String>();
        f.render_widget(Paragraph::new(keys).style(accent), row(a.y));
        let Some((focus, first)) = self
            .data
            .series
            .iter()
            .enumerate()
            .take(4)
            .find(|(i, _)| self.hidden & (1 << i) == 0)
        else {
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
        let mut len = ((n as f64 / s.zoom).round() as usize).max(2).min(n);
        if matches!(s.trigger.as_str(), "Rising" | "Falling" | "Single") {
            if !s.manual {
                let (min, max) = v
                    .iter()
                    .copied()
                    .filter(|x| x.is_finite())
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                        (a.min(x), b.max(x))
                    });
                if min.is_finite() {
                    s.threshold = (min + max) * 0.5;
                }
            }
            if s.zoom == 1. && s.trigger != "Single" {
                let mut edges = (1..n).rev().filter(|&j| s.crossing(v[j - 1], v[j]));
                if let (Some(b), Some(a)) = (edges.next(), edges.next()) {
                    len = len.min((b - a) * 3 + 1);
                }
            }
        }
        let mut start = (n - len).saturating_sub((s.offset * n as f64).round() as usize);
        if s.offset == 0.
            && matches!(s.trigger.as_str(), "Rising" | "Falling")
            && let Some(j) = (1..=start).rev().find(|&i| s.crossing(v[i - 1], v[i]))
        {
            start = j;
        }
        let end = start + len;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let factor = if focus == 1 { current_scale } else { scale };
        let unit = if focus == 1 {
            &c.current_units
        } else {
            &c.units
        };
        let mut total = 0.;
        let mut sum = 0.;
        let mut count = 0;
        let mut power = 0.;
        let mut pairs = 0;
        let mut peak = 0.0_f64;
        for (i, sample) in v.iter().enumerate().take(end).skip(start) {
            let x = sample * factor;
            if !x.is_finite() {
                continue;
            }
            lo = lo.min(x);
            hi = hi.max(x);
            total += x;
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
        let (min, max) = (lo, hi);
        let mean = total / count as f64;
        let mut edges =
            (start + 1..end).filter(|&i| v[i - 1] * factor <= mean && v[i] * factor > mean);
        let freq = edges
            .next()
            .and_then(|a| {
                let mut b = a;
                let mut n = 0;
                for i in edges {
                    b = i;
                    n += 1;
                }
                (n > 0).then(|| {
                    format!(
                        "{:.1}Hz",
                        1000. * n as f64 / (self.data.times[b] - self.data.times[a])
                    )
                })
            })
            .unwrap_or_else(|| "—".into());
        for (i, ch) in self.data.series.iter().enumerate().take(4) {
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
        let now = std::time::Instant::now();
        if let Some((a, b, last)) = s.range {
            let weight = if s.locked {
                1.
            } else {
                (-now.duration_since(last).as_secs_f64() / 1.5).exp()
            };
            if s.locked || lo > a {
                lo = a * weight + lo * (1. - weight);
            }
            if s.locked || hi < b {
                hi = b * weight + hi * (1. - weight);
            }
        }
        s.range = Some((lo, hi, now));
        let center = (lo + hi) / 2.;
        let span = (hi - lo).max(0.001) / s.gain;
        lo = center - span / 2.;
        hi = center + span / 2.;
        let (bot, top) = if s.logic {
            (-0.2, 4.2)
        } else {
            (
                lo + span * (s.vertical - 0.08),
                hi + span * (s.vertical + 0.08),
            )
        };
        let times = &self.data.times;
        let origin = times[start];
        let width = (times[end - 1] - origin).max(0.000001);
        s.window = Some((origin, width));
        let dt = 1000.;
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
        if s.hold {
            s.envelope
                .resize(chart.width as usize, (f64::INFINITY, f64::NEG_INFINITY));
            for i in start..end {
                let col = cursors::column(chart, (times[i] - origin) / width) - chart.x;
                let pair = &mut s.envelope[col as usize];
                pair.0 = pair.0.min(v[i] * factor);
                pair.1 = pair.1.max(v[i] * factor);
            }
        }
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
                if !s.logic && s.hold {
                    for (col, &(a, b)) in s
                        .envelope
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.0.is_finite())
                    {
                        let x = width * col as f64 / (chart.width - 1) as f64;
                        ctx.draw(&Points {
                            coords: &[(x, a), (x, b)],
                            color: p.bg_color(Slot::UiMuted),
                        });
                    }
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
                        let x = times[k] - origin;
                        let color = p.series(i);
                        ctx.draw(&Line {
                            x1: times[k - 1] - origin,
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
                    Paragraph::new(measure((origin + width * j as f64 / 5.) * dt))
                        .style(p.fg(Slot::PlotAxis)),
                    Rect::new(x, chart.bottom(), 11.min(a.right() - x), 1),
                );
            }
        }
        if let Some((ms, label)) = &s.marker
            && (*ms >= origin && *ms <= origin + width)
        {
            let col = cursors::column(chart, (*ms - origin) / width);
            for y in chart.y..chart.bottom() {
                let cell = &mut f.buffer_mut()[(col, y)];
                if cell.symbol() == " " {
                    cell.set_symbol("┆").set_style(accent);
                }
            }
            f.buffer_mut()
                .set_stringn(col, chart.y, label, (chart.right() - col) as usize, accent);
        }
        let fft = s.fft;
        let hover = s.hover_point.filter(|&pt| chart.contains(pt.into()));
        let trigger = if s.trigger == "Auto" {
            "Free-Run"
        } else if s.trigger == "Single" && !self.paused {
            "ARMED"
        } else {
            &s.trigger
        };
        let flags = format!(
            "{}{}{}",
            if s.locked { "Lock Y " } else { "Auto Y " },
            if self.paused { "PAUSED " } else { "" },
            trigger
        );
        if !s.logic
            && s.trigger != "Auto"
            && let Some(row) = cursors::level(chart, s.threshold * factor, bot, top)
        {
            for x in (chart.x..chart.right()).step_by(2) {
                let cell = &mut f.buffer_mut()[(x, row)];
                if cell.symbol() == " " {
                    cell.set_symbol("┄").set_fg(p.bg_color(Slot::UiBorder));
                }
            }
        }
        if let Some((x, y)) = hover
            && s.hover.is_none()
        {
            for col in chart.x..chart.right() {
                let c = &mut f.buffer_mut()[(col, y)];
                if c.symbol() == " " {
                    c.set_symbol("┄").set_fg(p.bg_color(Slot::UiMuted));
                }
            }
            for row in chart.y..chart.bottom() {
                let c = &mut f.buffer_mut()[(x, row)];
                if c.symbol() == " " {
                    c.set_symbol("┆").set_fg(p.bg_color(Slot::UiMuted));
                }
            }
        }

        if c.cursors {
            cursors::paint(
                self,
                f,
                p,
                c,
                cursors::Window {
                    area: a,
                    chart,
                    start,
                    end,
                    bot,
                    top,
                },
            );
        }
        let mut stats = format!(
            " {} ({unit}) Min {min:.3} Max {max:.3} Avg {mean:.3} Pk-Pk {:.3} RMS {:.3} Est. {freq} · {len} samples",
            first.name,
            max - min,
            (sum / count as f64).sqrt()
        );
        if focus == 0
            && pairs > 0
            && first.name == "V"
            && self.data.series[1].name == "mA"
            && c.units == "V"
            && c.current_units == "mA"
        {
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
            Paragraph::new(if fft {
                let samples: Vec<_> = v.range(start..end).copied().collect();
                analysis::spectrum(&samples, 1000. * (len - 1) as f64 / width)
            } else if let Some((x, _)) = hover {
                let ms = origin + width * (x - chart.x) as f64 / (chart.width - 1) as f64;
                let at = cursors::sample_index(times, ms);
                let mut text = format!(" {ms:.3}ms");
                for (i, ch) in self.data.series.iter().take(4).enumerate() {
                    if self.hidden & (1 << i) == 0 {
                        let value = cursors::interpolate(&ch.values, at, self.scope.logic)
                            * if i == 1 { current_scale } else { scale };
                        text += &format!("   {} {value:+.3}", ch.name);
                    }
                }
                text
            } else {
                format!(" {flags} · A/B ← → move   X pan   [ ] threshold   D logic   P preferences")
            })
            .style(p.fg(Slot::UiMuted)),
            row(a.bottom() - 1),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_snap_and_pause() {
        use ratatui::crossterm::event::KeyModifiers;
        let mut p = PlotView::new("demo");
        let mut c = lowlvl_core::config::Config::default().studio;
        c.cursors = true;
        let a = Rect::new(0, 0, 120, 30);
        let r = chart(a, &c);
        let event = |kind, column| MouseEvent {
            kind,
            column,
            row: r.y,
            modifiers: KeyModifiers::NONE,
        };
        for i in 0..2 {
            let x = cursors::column(r, p.scope.cursors[i]);
            p.pointer(a, event(M::Down(MouseButton::Left), x + 2), &c);
            assert_eq!(p.scope.active, Some(i));
            p.pointer(
                a,
                event(M::Drag(MouseButton::Left), if i == 0 { 0 } else { 119 }),
                &c,
            );
            assert_eq!(p.scope.cursors[i], i as f64);
            p.pointer(a, event(M::Up(MouseButton::Left), x), &c);
        }
        p.pointer(a, event(M::Down(MouseButton::Right), r.x + 7), &c);
        assert_eq!(cursors::column(r, p.scope.cursors[0]), r.x + 7);
        p.pointer(a, event(M::Down(MouseButton::Middle), r.x), &c);
        assert!(p.paused);
    }
    #[test]
    fn trigger_edges_and_single_shot() {
        let mut p = PlotView::new("demo");
        for (mode, rising, falling) in [
            ("Auto", false, false),
            ("Rising", true, false),
            ("Falling", false, true),
            ("Single", true, false),
        ] {
            p.scope.trigger = mode.into();
            assert_eq!(p.scope.crossing(-1., 1.), rising);
            assert_eq!(p.scope.crossing(1., -1.), falling);
        }
        p.feed(b"-1\n1\n2\n");
        assert!(p.paused);
        assert_eq!(p.data.samples, 2);
    }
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
