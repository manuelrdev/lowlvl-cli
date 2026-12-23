// SPDX-License-Identifier: Apache-2.0
//! The Code / CLI Bridge tab and the oscilloscope: its tab, its controls and
//! the traces the docked scope draws as well.

use crate::app::{Action, App, Dropdown, Focus, Hits, inside};
use crate::draw_parts::CHANNEL;
use crate::gfx::{Align, Gfx, Rgb};
use lowlvl_sim_core::part::Kind;
use lowlvl_sim_core::scope::{Slope, Sweep};

const FS: f32 = 12.5;
const BRIDGE_TIP: &str =
    "In lowlvl-cli, select the Simulator target and press Ctrl+U to flash this circuit.";

impl App {
    pub fn draw_bridge(&mut self, g: &mut Gfx, r: (f32, f32, f32, f32), hits: &mut Hits) {
        let pal = self.pal;
        g.rect(r.0, r.1, r.2, r.3, pal.bg);
        let (x, mut y) = (r.0 + 20.0, r.1 + 18.0);
        g.text(
            x,
            y,
            FS + 3.0,
            pal.fg,
            "lowlvl-cli / lowlvl-desktop link",
            Align::Left,
        );
        y += 30.0;
        let (status, col) = match &self.link {
            Some(l) if l.clients() > 0 => (
                format!(
                    "● Connected — {} client(s) on sim://127.0.0.1:{}",
                    l.clients(),
                    l.port
                ),
                pal.ok,
            ),
            Some(l) => (
                format!(
                    "○ Listening on 127.0.0.1:{} (loopback only) — start lowlvl-cli",
                    l.port
                ),
                pal.accent2,
            ),
            None => (
                "○ Link off — press Connect lowlvl-cli below".into(),
                pal.muted,
            ),
        };
        g.text(x, y, FS, col.readable_on(pal.bg), &status, Align::Left);
        y += 22.0;
        g.text_fit(x, y, FS, pal.fg, BRIDGE_TIP, r.2 - 40.0);
        y += 26.0;
        let board = self.view.board.clone();
        let rows = [
            (
                "Board",
                board
                    .as_ref()
                    .map(|b| format!("[SIM] {}", b.board_name))
                    .unwrap_or_else(|| "place a board (UNO, Nano, XIAO, R4 …)".into()),
            ),
            (
                "FQBN",
                board.as_ref().map(|b| b.fqbn.clone()).unwrap_or_default(),
            ),
            (
                "Engine",
                match board.as_ref().map(|b| b.engine.as_str()) {
                    Some("avr8") => "built-in ATmega328P core (.hex / .elf)".into(),
                    Some(_) => "virtual HAL (sketch compiled with the host C++ compiler)".into(),
                    None => String::new(),
                },
            ),
            (
                "Firmware",
                self.view
                    .status
                    .as_ref()
                    .map(|s| s.1.clone())
                    .unwrap_or_else(|| "none — press Ctrl+U in lowlvl-cli".into()),
            ),
            (
                "QEMU",
                if self.qemu.is_empty() {
                    "not installed (optional, for raw ESP32 binaries)".into()
                } else {
                    self.qemu
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            ),
        ];
        for (k, v) in rows {
            g.text(x, y, FS, pal.muted, k, Align::Left);
            g.text_fit(x + 90.0, y, FS, pal.fg, &v, r.2 - 130.0);
            y += 20.0;
        }
        y += 8.0;
        let mut bx = x;
        let buttons = [
            (
                if self.link.is_some() {
                    "Disconnect"
                } else {
                    "Connect lowlvl-cli"
                },
                Action::LinkToggle,
            ),
            ("Launch lowlvl-cli", Action::LaunchCli),
            ("Launch lowlvl-desktop", Action::LaunchDesktop),
            ("Load firmware…", Action::LoadFirmware),
        ];
        for (label, a) in buttons {
            let w = g.text_width(label, FS) + 24.0;
            g.rounded(bx, y, w, 26.0, 6.0, pal.elev, 1.0);
            g.rounded_stroke(bx, y, w, 26.0, 6.0, pal.border, 1.0);
            g.text(bx + w / 2.0, y + 6.0, FS, pal.fg, label, Align::Center);
            hits.buttons.push((bx, y, w, 26.0, a));
            bx += w + 8.0;
        }
        y += 40.0;
        g.text(x, y, FS - 1.0, pal.accent2, "SERIAL (TX/RX)", Align::Left);
        y += 20.0;
        let log_h = (r.1 + r.3 - y - 50.0).max(16.0);
        g.rounded(x, y, r.2 - 40.0, log_h, 6.0, pal.panel, 1.0);
        g.set_clip(Some((x, y, r.2 - 40.0, log_h)));
        let lines: Vec<&str> = self.view.serial.lines().collect();
        let visible = (log_h / 16.0) as usize;
        self.serial_scroll = self
            .serial_scroll
            .min(lines.len().saturating_sub(visible) as f32 * 16.0);
        let skip = (self.serial_scroll / 16.0) as usize;
        let end = lines.len().saturating_sub(skip);
        let start = end.saturating_sub(visible);
        for (i, l) in lines[start..end].iter().enumerate() {
            g.text(
                x + 8.0,
                y + 6.0 + i as f32 * 16.0,
                FS - 1.0,
                pal.fg,
                l,
                Align::Left,
            );
        }
        g.set_clip(None);
        let iy = y + log_h + 10.0;
        hits.serial_input = (x, iy, r.2 - 40.0, 26.0);
        let focused = self.focus == Focus::Serial;
        g.rounded(x, iy, r.2 - 40.0, 26.0, 6.0, pal.elev, 1.0);
        g.rounded_stroke(
            x,
            iy,
            r.2 - 40.0,
            26.0,
            6.0,
            if focused { pal.accent } else { pal.border },
            1.0,
        );
        let text = if focused || !self.edit.is_empty() && focused {
            format!("{}▏", self.edit)
        } else {
            "Type to send to the simulated board (Enter)".into()
        };
        g.text(
            x + 8.0,
            iy + 6.0,
            FS,
            if focused { pal.fg } else { pal.muted },
            &text,
            Align::Left,
        );
    }

    /// `CH1: D9 PWM (50.0 Hz, 1500 µs)` or `CH2: A0 Analog (1.64V)`: the
    /// probed net and what the signal is doing in this sweep.
    pub fn channel_label(&self, ch: usize) -> String {
        let q = &self.view.scope.traces[ch];
        let net = self.project.parts.iter().find_map(|p| {
            let d = self.def(&p.part)?;
            let c = lowlvl_sim_core::project::prop(p, d, "channel")?;
            (d.kind == Kind::Probe && c.parse::<usize>().ok()? == ch + 1)
                .then(|| self.netlist.net(p.uid, "tip"))
                .flatten()
                .map(|n| self.net_name(n))
        });
        let name = net.unwrap_or_else(|| "—".into());
        match measure(q) {
            (Some(f), Some(duty)) => format!(
                "CH{}: {name} PWM ({f:.1} Hz, {:.0} µs)",
                ch + 1,
                duty / f * 1e6
            ),
            _ => {
                let v = self.view.probes[ch]
                    .or(q.last().map(|s| s.1))
                    .unwrap_or(0.0);
                let vcc = self.view.board.as_ref().map(|b| b.voltage).unwrap_or(5.0);
                // a steady rail of a digital pin reads as a logic level
                let digital = name.starts_with('D') && name[1..].parse::<u8>().is_ok();
                let kind = if digital && v < 0.1 {
                    "Logic LOW"
                } else if digital && v > vcc * 0.9 {
                    "Logic HIGH"
                } else {
                    "Analog"
                };
                format!("CH{}: {name} {kind} ({v:.2}V)", ch + 1)
            }
        }
    }

    /// The Logic Analyzer / Oscilloscope tab.
    pub fn draw_scope(&mut self, g: &mut Gfx, r: (f32, f32, f32, f32), hits: &mut Hits) {
        let screen = Rgb::hex(0x05070A).mix(Rgb::hex(0x0F172A), 0.3);
        g.rect(r.0, r.1, r.2, r.3, screen);
        g.push_region(r, "analyzer");
        let below = self.scope_controls(g, hits, (r.0 + 12.0, r.1 + 8.0, r.2 - 24.0), 12.0);
        let mut y = below + 6.0;
        // one label per channel, wrapped
        let mut x = r.0 + 14.0;
        let active = self.active_channels();
        for &ch in &active {
            let text = self.channel_label(ch);
            let w = g.text_width(&text, FS - 1.0);
            if x > r.0 + 14.0 && x + w > r.0 + r.2 - 12.0 {
                x = r.0 + 14.0;
                y += 17.0;
            }
            let text = g.fit(&text, FS - 1.0, r.2 - 28.0);
            g.text(x, y, FS - 1.0, CHANNEL[ch], &text, Align::Left);
            x += w + 18.0;
        }
        g.pop_region();
        y += 24.0;
        let plot = (r.0 + 50.0, y, r.2 - 70.0, (r.1 + r.3 - y - 30.0).max(10.0));
        let (px, py, pw, ph) = plot;
        for i in 0..=6 {
            let v = i as f32 * VMAX / 6.0;
            let y = py + ph - v / VMAX * ph;
            g.text(
                px - 6.0,
                y - 6.0,
                FS - 3.0,
                Rgb::hex(0x94A3B8),
                &format!("{v:.1}V"),
                Align::Right,
            );
        }
        self.scope_plot(g, plot, screen, (10, 6));
        if active.is_empty() {
            g.text(
                px + pw / 2.0,
                py + ph / 2.0 - 8.0,
                FS,
                Rgb::hex(0x94A3B8),
                "Clip a Virtual Oscilloscope Probe (Ch1–Ch4) onto a net and press Run.",
                Align::Center,
            );
        }
        g.text(
            px + pw,
            r.1 + r.3 - 20.0,
            FS - 2.0,
            Rgb::hex(0x94A3B8),
            &format!("{} · wheel changes the timebase", self.scope_state()),
            Align::Right,
        );
    }

    pub fn active_channels(&self) -> Vec<usize> {
        (0..4)
            .filter(|c| !self.view.scope.traces[*c].is_empty() || self.view.probes[*c].is_some())
            .collect()
    }

    /// `10 ms/div`, or what auto-fit made of it.
    pub fn timebase_label(&self) -> String {
        let show = |ms: f64| {
            if ms < 0.95 {
                format!("{:.0} µs/div", ms * 1000.0)
            } else if ms < 9.5 && (ms - ms.round()).abs() > 0.05 {
                format!("{ms:.1} ms/div")
            } else {
                format!("{ms:.0} ms/div")
            }
        };
        match self.scope.window {
            Some(w) => show(w * 100.0),
            None => {
                let w = self.view.scope.t1 - self.view.scope.t0;
                if w > 0.0 {
                    format!("Auto {}", show(w * 100.0))
                } else {
                    "Auto-fit".into()
                }
            }
        }
    }

    pub fn trigger_label(&self) -> String {
        let t = &self.scope.trigger;
        if self.scope.sweep == Sweep::Free {
            return "Trig: Free-Run".into();
        }
        let arrow = match t.slope {
            Slope::Rising => "↗",
            Slope::Falling => "↘",
        };
        format!("Trig: CH{} {arrow}", t.channel + 1)
    }

    /// What the sweep is doing: triggered, waiting, held…
    pub fn scope_state(&self) -> String {
        if self.scope.hold {
            return "Held".into();
        }
        let waiting = self.view.scope_waiting;
        match (self.scope.sweep, self.view.scope.trigger) {
            (Sweep::Single, _) if waiting => "Single: waiting for an edge".into(),
            (Sweep::Single, _) => "Single: captured".into(),
            (Sweep::Free, _) => "Free-running".into(),
            (Sweep::Auto, Some((_, c))) => format!("Triggered on CH{}", c + 1),
            (Sweep::Auto, None) => "Auto: no edge".into(),
        }
    }

    /// The scope's buttons in rows of width `w` from (x, y); returns the
    /// y below them.
    pub fn scope_controls(
        &self,
        g: &mut Gfx,
        hits: &mut Hits,
        (x0, y0, w): (f32, f32, f32),
        size: f32,
    ) -> f32 {
        let h = size + 9.0;
        let speed = format!("{}× ▾", speed_text(self.view.speed));
        let chips: [(String, Action, bool); 6] = [
            (
                format!("{} ▾", self.timebase_label()),
                Action::OpenDropdown(Dropdown::Timebase),
                false,
            ),
            (
                format!("{} ▾", self.trigger_label()),
                Action::OpenDropdown(Dropdown::Trigger),
                false,
            ),
            (
                "Single".into(),
                Action::ScopeSingle,
                self.scope.sweep == Sweep::Single,
            ),
            (
                if self.scope.hold { "Held" } else { "Hold" }.into(),
                Action::ScopeHold,
                self.scope.hold,
            ),
            ("Clear".into(), Action::ScopeClear, false),
            (speed, Action::OpenDropdown(Dropdown::Speed), false),
        ];
        let (ink, edge) = (Rgb::hex(0xE2E8F0), Rgb::hex(0x475569));
        let (mut x, mut y) = (x0, y0);
        for (label, action, on) in chips {
            let cw = g.text_width(&label, size) + 14.0;
            if x > x0 && x + cw > x0 + w {
                x = x0;
                y += h + 4.0;
            }
            let hover = inside((x, y, cw, h), self.mouse.0, self.mouse.1);
            let fill = if on {
                Rgb::hex(0x0E7490)
            } else if hover {
                Rgb::hex(0x334155)
            } else {
                Rgb::hex(0x1E293B)
            };
            g.rounded(x, y, cw, h, 4.0, fill, 1.0);
            g.rounded_stroke(x, y, cw, h, 4.0, edge, 1.0);
            g.text(x + 7.0, y + 3.5, size, ink, &label, Align::Left);
            if let Action::OpenDropdown(d) = action
                && self.dropdown == Some(d)
            {
                hits.dropdown_at = (x, y + h + 2.0);
            }
            hits.buttons.push((x, y, cw, h, action));
            x += cw + 5.0;
        }
        y + h
    }

    /// Grid, traces and the trigger mark of the current sweep.
    pub fn scope_plot(
        &self,
        g: &mut Gfx,
        (px, py, pw, ph): (f32, f32, f32, f32),
        bg: Rgb,
        (cols, rows): (u32, u32),
    ) {
        let grid = Rgb::hex(0x334155).mix(bg, 0.45);
        for i in 0..=cols {
            g.rect(px + pw * i as f32 / cols as f32, py, 1.0, ph, grid);
        }
        for i in 0..=rows {
            g.rect(px, py + ph * i as f32 / rows as f32, pw, 1.0, grid);
        }
        let c = &self.view.scope;
        let y = |v: f32| py + ph - 2.0 - (v / VMAX).clamp(0.0, 1.0) * (ph - 4.0);
        for (ch, q) in c.traces.iter().enumerate() {
            let pts = trace(q, (c.t0, c.t1), px, pw, pw * g.scale, y);
            g.polyline(&pts, CHANNEL[ch], 1.6, 1.0);
        }
        self.lane_pills(g, (px, py, ph), y);
        if let Some((_, ch)) = c.trigger {
            let x = px + pw * lowlvl_sim_core::scope::TRIGGER_AT as f32;
            let c = CHANNEL[ch.min(3)];
            for i in 0..(ph / 8.0) as i32 {
                g.rect(x, py + i as f32 * 8.0, 1.0, 3.0, c.mix(bg, 0.35));
            }
            g.polygon(&[(x - 4.0, py), (x + 5.0, py), (x + 0.5, py + 7.0)], c, 1.0);
            g.text(x - 6.0, py - 1.0, 10.0, c, "T", Align::Right);
        }
    }
}

impl App {
    /// `CH1` … `CH4` at the left edge of the plot, each beside its trace.
    fn lane_pills(&self, g: &mut Gfx, (px, py, ph): (f32, f32, f32), y: impl Fn(f32) -> f32) {
        let c = &self.view.scope;
        let mut lanes: Vec<(usize, f32)> = Vec::new();
        for (ch, q) in c.traces.iter().enumerate() {
            // the middle of the signal stands still while it toggles
            let seen = q.iter().filter(|s| s.0 >= c.t0 && s.0 <= c.t1);
            let (lo, hi) = seen
                .chain(q.last())
                .fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.1), a.1.max(s.1)));
            if lo <= hi {
                lanes.push((ch, y((lo + hi) / 2.0) - PILL_H / 2.0));
            }
        }
        for (ch, y) in spread(lanes, py, py + ph) {
            g.rounded(px + 1.0, y, PILL_W, PILL_H, 3.0, CHANNEL[ch], 1.0);
            let ink = Rgb::hex(0x0B0F16);
            let at = px + 1.0 + PILL_W / 2.0;
            let name = format!("CH{}", ch + 1);
            g.text(at, y + 1.5, 9.5, ink, &name, Align::Center);
        }
    }
}

const PILL_H: f32 = 13.0;
pub const PILL_W: f32 = 25.0;

/// Move pills apart that would cover each other, inside `top..bottom`.
fn spread(mut lanes: Vec<(usize, f32)>, top: f32, bottom: f32) -> Vec<(usize, f32)> {
    lanes.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let step = PILL_H + 1.0;
    let mut next = top;
    for l in &mut lanes {
        l.1 = l.1.max(next);
        next = l.1 + step;
    }
    let mut last = bottom - PILL_H;
    for l in lanes.iter_mut().rev() {
        l.1 = l.1.min(last);
        last = l.1 - step;
    }
    lanes
}

/// Top of the scope's screen, one volt per line.
const VMAX: f32 = 6.0;

pub fn speed_text(s: f32) -> String {
    if (s * 10.0).fract().abs() > 0.01 && ((s * 10.0).fract() - 1.0).abs() > 0.01 {
        format!("{s:.2}")
    } else {
        format!("{s:.1}")
    }
}

/// Frequency and duty cycle of a signal, from its first rising edge to its
/// last.
fn measure(q: &[(f64, f32)]) -> (Option<f32>, Option<f32>) {
    let hi = q.iter().map(|x| x.1).fold(f32::MIN, f32::max);
    let lo = q.iter().map(|x| x.1).fold(f32::MAX, f32::min);
    if q.len() < 4 || hi - lo < 0.5 {
        return (None, None);
    }
    let mid = (hi + lo) / 2.0;
    let rises: Vec<usize> = (1..q.len())
        .filter(|&i| q[i - 1].1 < mid && q[i].1 >= mid)
        .collect();
    let (Some(&a), Some(&b)) = (rises.first(), rises.last()) else {
        return (None, None);
    };
    let span = q[b].0 - q[a].0;
    if span <= 0.0 {
        return (None, None);
    }
    let high: f64 = q[a..=b]
        .windows(2)
        .filter(|w| w[0].1 >= mid && w[1].1 >= mid)
        .map(|w| w[1].0 - w[0].0)
        .sum();
    let period = span / (rises.len() - 1) as f64;
    (Some((1.0 / period) as f32), Some((high / span) as f32))
}

/// One channel's trace of a sweep from `t0` to `t1` across `pw` logical
/// pixels at `px`, with `y` mapping volts to the screen. Stepped (digital
/// edges stay vertical) and reduced to at most four points per device pixel
/// column, so a fast PWM costs no more to stroke than a slow one. It stays
/// inside the plot by construction, so no clip mask is needed.
pub fn trace(
    q: &[(f64, f32)],
    (t0, t1): (f64, f64),
    px: f32,
    pw: f32,
    cols: f32,
    y: impl Fn(f32) -> f32,
) -> Vec<(f32, f32)> {
    let window = (t1 - t0).max(1e-9);
    let cols = cols.max(1.0);
    let mut out = Vec::new();
    // (column, entry, min, max, last)
    let mut cur: Option<(i64, f32, f32, f32, f32)> = None;
    let flush = |out: &mut Vec<(f32, f32)>, (c, entry, lo, hi, last): (i64, f32, f32, f32, f32)| {
        let x = px + (c as f32 + 0.5) / cols * pw;
        // through the extreme farther from where the column ends first
        let (a, b) = if (last - lo).abs() > (last - hi).abs() {
            (lo, hi)
        } else {
            (hi, lo)
        };
        out.extend([(x, entry), (x, a), (x, b), (x, last)]);
    };
    // the level the sweep starts with
    if let Some(s) = q.iter().rev().find(|s| s.0 < t0) {
        let v = y(s.1);
        cur = Some((0, v, v, v, v));
    }
    for s in q.iter().filter(|s| s.0 >= t0 && s.0 <= t1) {
        let c = ((((s.0 - t0) / window) as f32 * cols) as i64).min(cols as i64 - 1);
        let v = y(s.1);
        cur = Some(match cur {
            Some((cc, e, lo, hi, _)) if cc == c => (cc, e, lo.min(v), hi.max(v), v),
            Some(prev) => {
                flush(&mut out, prev);
                // the level holds until this sample's column
                (c, prev.4, v.min(prev.4), v.max(prev.4), v)
            }
            None => (c, v, v, v, v),
        });
    }
    if let Some(last) = cur {
        flush(&mut out, last);
        // known beyond the sweep: the level holds to the edge
        if q.last().is_some_and(|s| s.0 > t1) {
            out.push((px + pw, last.4));
        }
    }
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_square_waves() {
        // corners only, as the scope keeps them
        let mut q = Vec::new();
        for i in 0..10 {
            let t = i as f64 * 0.002;
            q.extend([(t, 0.0), (t, 5.0), (t + 0.0005, 5.0), (t + 0.0005, 0.0)]);
        }
        let (f, d) = measure(&q);
        assert!((f.unwrap() - 500.0).abs() < 0.5, "{f:?}");
        assert!((d.unwrap() - 0.25).abs() < 0.001, "{d:?}");
    }

    #[test]
    fn channel_pills_never_cover_each_other() {
        for ys in [[50.0; 4], [0.0, 1.0, 95.0, 96.0], [99.0; 4], [-5.0; 4]] {
            let lanes = ys.iter().copied().enumerate().collect();
            let out = spread(lanes, 0.0, 100.0);
            assert_eq!(out.len(), 4);
            for w in out.windows(2) {
                assert!(w[1].1 - w[0].1 >= PILL_H, "{out:?}");
            }
            assert!(out[0].1 >= 0.0 && out[3].1 + PILL_H <= 100.0, "{out:?}");
        }
    }

    #[test]
    fn a_trace_fills_the_sweep_and_stays_in_the_plot() {
        let q = [(0.0, 5.0), (1.4, 5.0), (1.4, 0.0), (9.0, 0.0)];
        let pts = trace(&q, (1.0, 2.0), 10.0, 100.0, 200.0, |v| 50.0 - v);
        assert!(pts[0].0 < 10.5 && pts[0].1 == 45.0, "{pts:?}");
        assert_eq!(pts.last(), Some(&(110.0, 50.0)));
        assert!(pts.iter().all(|p| p.0 >= 10.0 && p.0 <= 110.0));
    }
}
