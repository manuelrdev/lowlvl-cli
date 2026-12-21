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
    /// Wheel zoom steps applied since the last frame (trackpad momentum cap).
    wheel_steps: i32,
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
            wheel_steps: 0,
        }
    }
}
/// Horizontal zoom range (1× = the whole history).
pub const ZOOM_X: (f64, f64) = (1., 40.);
/// Vertical gain range for Shift + wheel.
pub const ZOOM_Y: (f64, f64) = (0.25, 40.);
/// One wheel notch.
const WHEEL_STEP: f64 = 1.15;
/// Wheel steps one frame may apply: a trackpad flick zooms smoothly
/// (at most 1.15^4 ≈ 1.75× per frame) instead of jumping 1× → 40× at once.
const WHEEL_STEPS_PER_FRAME: i32 = 4;

fn clamp_finite(v: f64, lo: f64, hi: f64, default: f64) -> f64 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    }
}

impl Scope {
    /// Multiplicative, clamped zoom anchored at `at` (0 = left edge of the
    /// chart, 1 = right edge): the sample under the pointer stays put.
    fn zoom(&mut self, factor: f64, at: f64) {
        self.sanitize();
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let at = clamp_finite(at, 0., 1., 0.5);
        let old = self.zoom;
        self.zoom = (old * factor).clamp(ZOOM_X.0, ZOOM_X.1);
        self.offset =
            (self.offset + (1. - at) * (1. / old - 1. / self.zoom)).clamp(0., 1. - 1. / self.zoom);
        self.sanitize();
    }
    fn pan(&mut self, dx: f64) {
        if dx.is_finite() {
            self.offset = (self.offset + dx / self.zoom).clamp(0., 1. - 1. / self.zoom);
        }
        self.sanitize();
    }
    /// One wheel notch on the chart: X zoom at the pointer, or Y gain with
    /// Shift. Returns `false` when this frame's step budget is spent.
    fn wheel(&mut self, up: bool, shift: bool, at: f64) -> bool {
        let dir = if up { 1 } else { -1 };
        if self.wheel_steps * dir >= WHEEL_STEPS_PER_FRAME {
            return false;
        }
        self.wheel_steps = if self.wheel_steps * dir < 0 {
            dir
        } else {
            self.wheel_steps + dir
        };
        let factor = if up { WHEEL_STEP } else { 1. / WHEEL_STEP };
        if shift {
            self.locked = true;
            self.gain = (self.gain * factor).clamp(ZOOM_Y.0, ZOOM_Y.1);
        } else {
            self.zoom(factor, at);
        }
        self.sanitize();
        true
    }
    /// Self-heal: every value the renderer divides by or indexes with is
    /// finite and inside its range, whatever input came before.
    pub(crate) fn sanitize(&mut self) {
        self.zoom = clamp_finite(self.zoom, ZOOM_X.0, ZOOM_X.1, 1.);
        self.offset = clamp_finite(self.offset, 0., 1. - 1. / self.zoom, 0.);
        self.gain = clamp_finite(self.gain, ZOOM_Y.0, ZOOM_Y.1, 1.);
        self.vertical = clamp_finite(self.vertical, -20., 20., 0.);
        self.threshold = clamp_finite(self.threshold, -1e12, 1e12, 0.);
        for c in &mut self.cursors {
            *c = clamp_finite(*c, 0., 1., 0.5);
        }
        if self.drag.is_some_and(|d| !d.is_finite()) {
            self.drag = None;
        }
        if let Some((a, b, _)) = self.range
            && !(a.is_finite() && b.is_finite() && a <= b)
        {
            self.range = None;
        }
    }
    pub fn crossing(&self, x: f64, y: f64) -> bool {
        match self.trigger.as_str() {
            "Rising" | "Single" => x <= self.threshold && y > self.threshold,
            "Falling" => x >= self.threshold && y < self.threshold,
            _ => false,
        }
    }
}
/// Where a column sits across the chart, 0..=1. The column is clamped into
/// the chart; a chart narrower than 2 cells anchors at the middle.
pub(crate) fn anchor(r: Rect, col: u16) -> f64 {
    if r.width < 2 {
        return 0.5;
    }
    let col = col.clamp(r.x, r.x + r.width - 1);
    f64::from(col - r.x) / f64::from(r.width - 1)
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
            // Opt+R in a macOS terminal without Option-as-Meta types ®.
            K::Char(if c == '®' {
                'r'
            } else {
                c.to_ascii_lowercase()
            })
        } else {
            key
        };
        let s = &mut self.scope;
        match key {
            K::Char(n @ '1'..='4') => self.hidden ^= 1 << (n as u8 - b'1'),
            K::Char(' ') => self.paused = !self.paused,
            K::Char('+' | '=') => s.zoom(1.25, 0.5),
            K::Char('-') => s.zoom(1. / 1.25, 0.5),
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
        let at = anchor(r, m.column);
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
            M::ScrollUp | M::ScrollDown if c.wheel => {
                s.wheel(
                    m.kind == M::ScrollUp,
                    m.modifiers
                        .contains(ratatui::crossterm::event::KeyModifiers::SHIFT),
                    at,
                );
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
        s.sanitize();
        s.wheel_steps = 0;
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
        // Never more samples than timestamps (the two rings move together).
        let n = v.len().min(self.data.times.len());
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
        // An all-NaN slice (channels that started later or skip lines are
        // padded with NaN) or no samples at all: keep drawing the whole chart.
        let empty = count == 0;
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
        if !(lo.is_finite() && hi.is_finite()) {
            // Keep the last good Y range so the grid stays where it was.
            (lo, hi) = s.range.map_or((-1., 1.), |(a, b, _)| (a, b));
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
        let origin = times
            .get(start)
            .copied()
            .filter(|t| t.is_finite())
            .unwrap_or(0.);
        let width = end
            .checked_sub(1)
            .and_then(|i| times.get(i))
            .map(|t| t - origin)
            .filter(|w| w.is_finite() && *w > 0.)
            .unwrap_or(1.)
            .max(0.000001);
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

        if empty {
            let hint = "No samples in zoomed range · [R / Double-Click] Reset Zoom";
            let w = (hint.chars().count() as u16).min(chart.width);
            let x = chart.x + (chart.width - w) / 2;
            let y = chart.y + chart.height / 2;
            if chart.height > 0 {
                f.buffer_mut()
                    .set_stringn(x, y, hint, w as usize, p.fg(Slot::UiMuted));
            }
        }
        if c.cursors && end > start {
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
        let mut stats = if empty {
            format!(
                " {} ({unit}) Min — Max — Avg — Pk-Pk — RMS — Est. — · 0 of {len} samples",
                first.name
            )
        } else {
            format!(
                " {} ({unit}) Min {min:.3} Max {max:.3} Avg {mean:.3} Pk-Pk {:.3} RMS {:.3} Est. {freq} · {len} samples",
                first.name,
                max - min,
                (sum / count as f64).sqrt()
            )
        };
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
                analysis::spectrum(&samples, 1000. * len.saturating_sub(1) as f64 / width)
            } else if let Some((x, _)) = hover.filter(|_| n > 0) {
                let ms = origin + width * (x - chart.x) as f64 / (chart.width - 1) as f64;
                let at = cursors::sample_index(times, ms);
                let mut text = format!(" {ms:.3}ms");
                for (i, ch) in self.data.series.iter().take(4).enumerate() {
                    if self.hidden & (1 << i) == 0 {
                        let value = cursors::interpolate(&ch.values, at, self.scope.logic)
                            * if i == 1 { current_scale } else { scale };
                        text += &if value.is_finite() {
                            format!("   {} {value:+.3}", ch.name)
                        } else {
                            format!("   {} —", ch.name)
                        };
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
    fn studio() -> StudioConfig {
        let mut c = lowlvl_core::config::Config::default().studio;
        c.cursors = true;
        c.axes = true;
        c.grid = true;
        c.wheel = true;
        c
    }

    fn draw(p: &mut PlotView, a: Rect, c: &StudioConfig) -> ratatui::buffer::Buffer {
        let reg = lowlvl_core::theme::ThemeRegistry::load(None);
        let pal = Palette::new(reg.resolve("Lowlvl Dark").0);
        let mut t =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(a.width, a.height)).unwrap();
        t.draw(|f| p.advanced(f, a, &pal, c)).unwrap();
        t.backend().buffer().clone()
    }

    fn row_text(b: &ratatui::buffer::Buffer, y: u16) -> String {
        (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
    }

    /// Everything the renderer divides by or indexes with is finite,
    /// clamped and ordered.
    fn assert_sane(p: &PlotView, what: &str) {
        let s = &p.scope;
        assert!(
            s.zoom.is_finite() && (ZOOM_X.0..=ZOOM_X.1).contains(&s.zoom),
            "{what}: zoom {}",
            s.zoom
        );
        assert!(
            s.gain.is_finite() && (ZOOM_Y.0..=ZOOM_Y.1).contains(&s.gain),
            "{what}: gain {}",
            s.gain
        );
        assert!(
            s.offset.is_finite() && s.offset >= 0. && s.offset <= 1. - 1. / s.zoom + 1e-12,
            "{what}: offset {}",
            s.offset
        );
        assert!(
            s.cursors
                .iter()
                .all(|c| c.is_finite() && (0. ..=1.).contains(c)),
            "{what}: cursors {:?}",
            s.cursors
        );
        if let Some((origin, width)) = s.window {
            assert!(
                origin.is_finite() && width.is_finite() && width > 0.,
                "{what}: x bounds {origin} + {width}"
            );
        }
        if let Some((lo, hi, _)) = s.range {
            assert!(
                lo.is_finite() && hi.is_finite() && lo <= hi,
                "{what}: y bounds {lo}..{hi}"
            );
        }
    }

    /// The chart is drawn: info line, Y axis labels, grid dots, A/B handles
    /// and the stats line, never a blank area between toolbar and status.
    fn assert_chart_drawn(b: &ratatui::buffer::Buffer, a: Rect, c: &StudioConfig, what: &str) {
        let r = chart(a, c);
        assert!(
            row_text(b, a.y + 1).contains('×'),
            "{what}: info line missing"
        );
        assert!(
            row_text(b, a.bottom() - 2).contains("Min"),
            "{what}: stats line missing"
        );
        let inside = (r.y..r.bottom())
            .flat_map(|y| (r.x..r.right()).map(move |x| (x, y)))
            .filter(|&(x, y)| b[(x, y)].symbol() != " ")
            .count();
        assert!(
            inside > r.width as usize,
            "{what}: chart area is blank ({inside} cells)"
        );
        let axis = (r.y..r.bottom())
            .filter(|&y| (a.x..a.x + 10).any(|x| b[(x, y)].symbol() != " "))
            .count();
        assert!(axis >= 5, "{what}: Y axis labels missing");
        let handles = row_text(b, r.y - 1);
        assert!(
            handles.contains('A') && handles.contains('B'),
            "{what}: A/B cursors missing"
        );
    }

    fn wheel(p: &mut PlotView, a: Rect, c: &StudioConfig, up: bool, shift: bool, column: u16) {
        use ratatui::crossterm::event::KeyModifiers;
        p.pointer(
            a,
            MouseEvent {
                kind: if up { M::ScrollUp } else { M::ScrollDown },
                column,
                row: chart(a, c).y + 3,
                modifiers: if shift {
                    KeyModifiers::SHIFT
                } else {
                    KeyModifiers::NONE
                },
            },
            c,
        );
    }

    #[test]
    fn wheel_stress_never_breaks_the_view() {
        let c = studio();
        let a = Rect::new(0, 0, 120, 34);
        let r = chart(a, &c);
        let live = || {
            let mut p = PlotView::new("demo");
            for i in 0..1500 {
                p.feed(format!("{}\n", (f64::from(i) / 9.).sin() * 2.).as_bytes());
            }
            p
        };
        // A channel that stops printing: its newest samples are NaN padding.
        let gappy = || {
            let mut p = PlotView::new("demo");
            for i in 0..600 {
                p.feed(format!("x:{i} y:2\n").as_bytes());
            }
            for _ in 0..600 {
                p.feed(b"y:2\n");
            }
            p
        };
        // Event i of a sequence → (wheel up, Shift held).
        type Step = fn(usize) -> (bool, bool);
        let sequences: [(&str, Step); 5] = [
            ("500 up", |_| (true, false)),
            ("500 down", |_| (false, false)),
            ("alternating", |i| (i % 2 == 0, false)),
            ("shift up", |_| (true, true)),
            ("shift down", |_| (false, true)),
        ];
        let columns = [
            0,
            r.x,
            r.x + r.width / 2,
            r.right() - 1,
            r.right() + 40,
            u16::MAX,
        ];
        for (data, make) in [
            ("live", &live as &dyn Fn() -> PlotView),
            ("gappy", &gappy),
            ("empty", &|| PlotView::new("demo")),
        ] {
            for (name, step) in sequences {
                for &col in &columns {
                    for first_frame in [false, true] {
                        let mut p = make();
                        let what =
                            format!("{data} / {name} / column {col} / drawn first {first_frame}");
                        if first_frame {
                            draw(&mut p, a, &c);
                        }
                        for i in 0..500 {
                            let (up, shift) = step(i);
                            wheel(&mut p, a, &c, up, shift, col);
                            assert_sane(&p, &what);
                            // A frame every few events, like the real loop.
                            if i % 25 == 24 {
                                draw(&mut p, a, &c);
                                assert_sane(&p, &what);
                            }
                        }
                        let b = draw(&mut p, a, &c);
                        assert_sane(&p, &what);
                        if data != "empty" {
                            assert_chart_drawn(&b, a, &c, &what);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn zooming_into_nan_padding_keeps_the_chart_and_says_so() {
        let mut c = studio();
        // Free-run: a trigger would snap back to the last edge with data.
        c.trigger = "Auto".into();
        let a = Rect::new(0, 0, 120, 34);
        let mut p = PlotView::new("demo");
        // `x` stops printing: the newest slice of the focused channel is NaN.
        for i in 0..600 {
            p.feed(format!("x:{} y:2\n", i % 7).as_bytes());
        }
        for _ in 0..600 {
            p.feed(b"y:2\n");
        }
        let right = chart(a, &c).right() - 1;
        for i in 0..200 {
            wheel(&mut p, a, &c, true, false, right);
            if i % 4 == 3 {
                draw(&mut p, a, &c);
            }
        }
        assert_eq!(p.scope.zoom, ZOOM_X.1);
        let b = draw(&mut p, a, &c);
        assert_chart_drawn(&b, a, &c, "zoomed into NaN padding");
        let text: String = (0..a.height).map(|y| row_text(&b, y)).collect();
        assert!(text.contains("No samples in zoomed range"), "{text}");
        // [R] resets zoom, gain and pan, and auto Y comes back.
        p.scope_key(K::Char('r'), &c);
        assert_eq!((p.scope.zoom, p.scope.gain, p.scope.offset), (1., 1., 0.));
        assert!(!p.scope.locked);
        let b = draw(&mut p, a, &c);
        let text: String = (0..a.height).map(|y| row_text(&b, y)).collect();
        assert!(!text.contains("No samples in zoomed range"));
    }

    #[test]
    fn trackpad_burst_is_paced_per_frame() {
        let c = studio();
        let a = Rect::new(0, 0, 120, 34);
        let mut p = PlotView::new("demo");
        p.feed(b"1\n2\n3\n");
        let mid = chart(a, &c).x + 40;
        // A 50 ms flick: 60 notches before the next frame.
        for _ in 0..60 {
            wheel(&mut p, a, &c, true, false, mid);
        }
        assert!(p.scope.zoom < 2., "one frame zoomed to {}", p.scope.zoom);
        draw(&mut p, a, &c);
        // The opposite direction is never blocked by the budget.
        wheel(&mut p, a, &c, false, false, mid);
        for _ in 0..60 {
            wheel(&mut p, a, &c, true, false, mid);
        }
        assert!(p.scope.zoom < 4.);
    }

    #[test]
    fn sanitize_heals_poisoned_state() {
        let mut s = Scope {
            zoom: f64::NAN,
            offset: f64::INFINITY,
            gain: 0.,
            vertical: f64::NEG_INFINITY,
            cursors: [f64::NAN, 7.],
            range: Some((2., 1., std::time::Instant::now())),
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(
            (s.zoom, s.offset, s.gain, s.vertical),
            (1., 0., ZOOM_Y.0, 0.)
        );
        assert_eq!(s.cursors, [0.5, 1.]);
        assert!(s.range.is_none());
        s.zoom(f64::NAN, f64::NAN);
        s.zoom(0., 0.5);
        assert_eq!(s.zoom, 1.);
        assert_eq!(anchor(Rect::new(5, 0, 1, 1), 99), 0.5);
        assert_eq!(anchor(Rect::new(5, 0, 11, 1), 0), 0.);
        assert_eq!(anchor(Rect::new(5, 0, 11, 1), 99), 1.);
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
