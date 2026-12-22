// SPDX-License-Identifier: Apache-2.0
//! The Schematic, PCB Layout, Code / CLI Bridge and Oscilloscope tabs. The
//! schematic and PCB are derived live from the breadboard netlist.

use crate::app::{Action, App, Focus, Hits};
use crate::draw_parts::CHANNEL;
use crate::gfx::{Align, Gfx, Rgb};
use lowlvl_sim_core::part::{Kind, PartDef};
use lowlvl_sim_core::project::{Placed, pin_pos};
use std::collections::{HashMap, VecDeque};

const FS: f32 = 12.5;

/// Parts that appear in the schematic and PCB (not breadboards).
fn components(app: &App) -> Vec<(&Placed, &PartDef)> {
    app.project
        .parts
        .iter()
        .filter_map(|p| Some((p, app.def(&p.part)?)))
        .filter(|(_, d)| d.kind != Kind::Breadboard)
        .collect()
}

impl App {
    /// Nets that join at least two component pins: (net, [(uid, pin)]).
    fn component_nets(&self) -> Vec<(usize, Vec<(u32, String)>)> {
        let mut by_net: HashMap<usize, Vec<(u32, String)>> = HashMap::new();
        for (p, d) in components(self) {
            for pin in &d.pins {
                if let Some(n) = self.netlist.net(p.uid, &pin.id) {
                    by_net.entry(n).or_default().push((p.uid, pin.id.clone()));
                }
            }
        }
        // a net inside one part (a board's GND/GND2 bus) is not a connection
        let mut v: Vec<_> = by_net
            .into_iter()
            .filter(|(_, pins)| pins.iter().any(|p| p.0 != pins[0].0))
            .collect();
        v.sort_by_key(|(n, _)| *n);
        v
    }

    pub fn draw_schematic(&mut self, g: &mut Gfx, r: (f32, f32, f32, f32)) {
        let pal = self.pal;
        g.rect(r.0, r.1, r.2, r.3, pal.canvas);
        g.set_clip(Some(r));
        let comps: Vec<(Placed, PartDef)> = components(self)
            .into_iter()
            .map(|(p, d)| (p.clone(), d.clone()))
            .collect();
        if comps.is_empty() {
            g.text(
                r.0 + r.2 / 2.0,
                r.1 + r.3 / 2.0,
                FS,
                pal.muted,
                "Place parts on the Breadboard tab; the schematic follows live.",
                Align::Center,
            );
            g.set_clip(None);
            return;
        }
        // symbols on a grid: boards first, then the rest in placement order
        let mut order: Vec<usize> = (0..comps.len()).collect();
        order.sort_by_key(|&i| (comps[i].1.mcu.is_none(), comps[i].0.uid));
        let cols = ((r.2 - 40.0) / 230.0).floor().max(1.0) as usize;
        // pin position and whether it sits on the symbol's left side
        let mut pin_xy: HashMap<(u32, String), (f32, f32, bool, String)> = HashMap::new();
        let mut boxes = Vec::new();
        for (slot, &i) in order.iter().enumerate() {
            let (p, d) = &comps[i];
            let (cx, cy) = (
                r.0 + 40.0 + (slot % cols) as f32 * 230.0,
                r.1 + 40.0 + (slot / cols) as f32 * 200.0,
            );
            let n = d.pins.len();
            let per_side = n.div_ceil(2).max(1);
            let h = (per_side as f32 * 14.0 + 30.0).min(170.0);
            let w = 120.0;
            boxes.push((cx, cy, w, h, short_title(&d.title), d.kind));
            let step = (h - 24.0) / per_side as f32;
            for (k, pin) in d.pins.iter().enumerate() {
                let left = k < per_side;
                let row = if left { k } else { k - per_side };
                let py = cy + 20.0 + row as f32 * step;
                let px = if left { cx - 14.0 } else { cx + w + 14.0 };
                pin_xy.insert((p.uid, pin.id.clone()), (px, py, left, pin.name.clone()));
            }
        }
        // nets: orthogonal routes from each pin to the net's trunk
        let nets = self.component_nets();
        let mut labels = Vec::new();
        for (ni, (net, pins)) in nets.iter().enumerate() {
            let pts: Vec<(f32, f32)> = pins
                .iter()
                .filter_map(|k| pin_xy.get(k))
                .map(|p| (p.0, p.1))
                .collect();
            if pts.len() < 2 {
                continue;
            }
            let name = self.net_name(*net);
            let col = net_color(&name, pal.accent, ni);
            let trunk_y = pts.iter().map(|p| p.1).sum::<f32>() / pts.len() as f32;
            let (minx, maxx) = pts
                .iter()
                .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
            g.line(minx, trunk_y, maxx, trunk_y, col, 1.4);
            for p in &pts {
                g.line(p.0, p.1, p.0, trunk_y, col, 1.4);
                g.circle(p.0, trunk_y, 2.2, col, 1.0);
            }
            let v = self.view.net_volts.get(*net).copied().unwrap_or(0.0);
            labels.push((
                (minx + maxx) / 2.0,
                trunk_y,
                col,
                format!("{name} {v:.2} V"),
            ));
        }
        for (x, y, w, h, title, kind) in boxes {
            g.rounded(x, y, w, h, 4.0, pal.elev, 1.0);
            g.rounded_stroke(x, y, w, h, 4.0, pal.fg.mix(pal.canvas, 0.3), 1.4);
            symbol(g, kind, x + w / 2.0, y + h / 2.0, pal.fg);
            g.text_fit(x + 6.0, y + 4.0, FS - 2.0, pal.fg, &title, w - 12.0);
        }
        for (px, py, left, name) in pin_xy.values() {
            let edge = if *left { px + 14.0 } else { px - 14.0 };
            g.line(*px, *py, edge, *py, pal.fg, 1.2);
            if *left {
                g.text(edge + 3.0, py - 6.0, FS - 4.0, pal.muted, name, Align::Left);
            } else {
                g.text(
                    edge - 3.0,
                    py - 6.0,
                    FS - 4.0,
                    pal.muted,
                    name,
                    Align::Right,
                );
            }
        }
        // net labels last, on a pill so they stay readable over symbols
        for (x, y, col, text) in labels {
            let w = g.text_width(&text, FS - 2.5) + 10.0;
            g.rounded(x - w / 2.0, y - 18.0, w, 15.0, 4.0, pal.canvas, 0.92);
            g.text(x, y - 17.0, FS - 2.5, col, &text, Align::Center);
        }
        g.set_clip(None);
    }

    pub fn draw_pcb(&mut self, g: &mut Gfx, r: (f32, f32, f32, f32)) {
        let pal = self.pal;
        g.rect(r.0, r.1, r.2, r.3, Rgb::hex(0x0F2A14).mix(pal.canvas, 0.2));
        g.set_clip(Some(r));
        let comps: Vec<(Placed, PartDef)> = components(self)
            .into_iter()
            .map(|(p, d)| (p.clone(), d.clone()))
            .collect();
        if comps.is_empty() {
            g.text(
                r.0 + r.2 / 2.0,
                r.1 + r.3 / 2.0,
                FS,
                Rgb(200, 230, 200),
                "Footprints appear here as you build the breadboard circuit.",
                Align::Center,
            );
            g.set_clip(None);
            return;
        }
        // board outline around every footprint
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut pads: HashMap<(u32, String), (f32, f32)> = HashMap::new();
        for (p, d) in &comps {
            for pin in &d.pins {
                if let Some(pos) = pin_pos(p, d, &pin.id) {
                    b = (
                        b.0.min(pos.0),
                        b.1.min(pos.1),
                        b.2.max(pos.0),
                        b.3.max(pos.1),
                    );
                    pads.insert((p.uid, pin.id.clone()), pos);
                }
            }
        }
        let margin = 3.0;
        let (w, h) = (b.2 - b.0 + 2.0 * margin, b.3 - b.1 + 2.0 * margin);
        let z = ((r.2 - 60.0) / w).min((r.3 - 60.0) / h).clamp(2.0, 30.0);
        let ox = r.0 + (r.2 - w * z) / 2.0 - (b.0 - margin) * z;
        let oy = r.1 + (r.3 - h * z) / 2.0 - (b.1 - margin) * z;
        let map = |p: (f32, f32)| (ox + p.0 * z, oy + p.1 * z);
        let (bx, by) = map((b.0 - margin, b.1 - margin));
        g.rounded(bx, by, w * z, h * z, 1.5 * z, Rgb::hex(0x1B5E20), 1.0);
        g.rounded_stroke(bx, by, w * z, h * z, 1.5 * z, Rgb::hex(0xE0E0E0), 1.5);
        // silkscreen outlines
        for (p, d) in &comps {
            let pts: Vec<(f32, f32)> = d
                .pins
                .iter()
                .filter_map(|pin| pin_pos(p, d, &pin.id))
                .collect();
            if pts.is_empty() {
                continue;
            }
            let (x0, y0, x1, y1) = pts
                .iter()
                .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, q| {
                    (a.0.min(q.0), a.1.min(q.1), a.2.max(q.0), a.3.max(q.1))
                });
            let (sx, sy) = map((x0 - 0.8, y0 - 0.8));
            g.rounded_stroke(
                sx,
                sy,
                (x1 - x0 + 1.6) * z,
                (y1 - y0 + 1.6) * z,
                0.4 * z,
                Rgb::hex(0xF5F5F5),
                1.0,
            );
            let label = short_title(&d.title);
            g.text(
                sx,
                sy - FS,
                FS - 3.0,
                Rgb::hex(0xF5F5F5),
                &label,
                Align::Left,
            );
        }
        // ratsnest: a minimum spanning tree per net
        for (_, pins) in self.component_nets() {
            let pts: Vec<(f32, f32)> = pins.iter().filter_map(|k| pads.get(k).copied()).collect();
            for (a, b) in mst(&pts) {
                let (p, q) = (map(pts[a]), map(pts[b]));
                g.line(p.0, p.1, q.0, q.1, Rgb::hex(0xFFEB3B), 1.0);
            }
        }
        for pos in pads.values() {
            let (x, y) = map(*pos);
            g.circle(x, y, 0.35 * z, Rgb::hex(0xD4A017), 1.0);
            g.circle(x, y, 0.15 * z, Rgb::hex(0x1B1B1B), 1.0);
        }
        g.text(
            r.0 + 12.0,
            r.1 + 10.0,
            FS - 1.0,
            Rgb::hex(0xE0E0E0),
            "PCB preview: footprints at their breadboard positions, ratsnest in yellow",
            Align::Left,
        );
        g.set_clip(None);
    }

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
                "○ Link closed — CLI Bridge → Connect lowlvl-cli".into(),
                pal.muted,
            ),
        };
        g.text(x, y, FS, col, &status, Align::Left);
        y += 22.0;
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

    /// The time span the scope shows, `window` seconds wide, ending half a
    /// window after the last rising edge (50 %) of the first active channel;
    /// returns (start, end, trigger channel).
    pub fn scope_span(&self, window: f64) -> (f64, f64, Option<usize>) {
        let latest = self
            .view
            .scope
            .iter()
            .filter_map(|q| q.back().map(|s| s.0))
            .fold(f64::MIN, f64::max);
        let mut t_end = latest;
        let trig_ch = self.view.scope.iter().position(|q| q.len() > 2);
        if let Some(q) = trig_ch.map(|c| &self.view.scope[c]) {
            let level = q.iter().map(|s| s.1).fold(0.0f32, f32::max) / 2.0;
            let samples: Vec<_> = q.iter().collect();
            if let Some(i) = (1..samples.len()).rev().find(|&i| {
                samples[i - 1].1 < level
                    && samples[i].1 >= level
                    && latest - samples[i].0 >= window / 2.0
            }) {
                t_end = samples[i].0 + window / 2.0;
            }
        }
        (t_end - window, t_end, trig_ch)
    }

    /// `CH1: D9 PWM (50.0 Hz, 1500 µs)` or `CH2: A0 Analog (1.64V)`: the
    /// probed net and what the signal is doing over `t0..t1`.
    pub fn channel_label(&self, ch: usize, t0: f64, t1: f64) -> String {
        let q = &self.view.scope[ch];
        let net = self.project.parts.iter().find_map(|p| {
            let d = self.def(&p.part)?;
            let c = lowlvl_sim_core::project::prop(p, d, "channel")?;
            (d.kind == Kind::Probe && c.parse::<usize>().ok()? == ch + 1)
                .then(|| self.netlist.net(p.uid, "tip"))
                .flatten()
                .map(|n| self.net_name(n))
        });
        let name = net.unwrap_or_else(|| "—".into());
        match measure(q, t0, t1) {
            (Some(f), Some(duty)) => format!(
                "CH{}: {name} PWM ({f:.1} Hz, {:.0} µs)",
                ch + 1,
                duty / f * 1e6
            ),
            _ => {
                let v = q.back().map(|s| s.1).unwrap_or(0.0);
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

    pub fn draw_scope(&mut self, g: &mut Gfx, r: (f32, f32, f32, f32)) {
        let pal = self.pal;
        g.rect(r.0, r.1, r.2, r.3, Rgb::hex(0x05070A).mix(pal.bg, 0.3));
        let grid = Rgb::hex(0x1E2A22).mix(pal.border, 0.3);
        let (px, py, pw, ph) = (r.0 + 50.0, r.1 + 26.0, r.2 - 70.0, r.3 - 46.0);
        for i in 0..=10 {
            let x = px + pw * i as f32 / 10.0;
            g.rect(x, py, 1.0, ph, grid);
        }
        for i in 0..=8 {
            let y = py + ph * i as f32 / 8.0;
            g.rect(px, y, pw, 1.0, grid);
        }
        let vmax = 5.5f32;
        for i in 0..=5 {
            let v = i as f32 * vmax / 5.0;
            let y = py + ph - v / vmax * ph;
            g.text(
                px - 6.0,
                y - 6.0,
                FS - 3.0,
                pal.muted,
                &format!("{v:.1}V"),
                Align::Right,
            );
        }
        let window = self.scope_ms as f64 / 1000.0 * 10.0;
        let (t0, t_end, trig_ch) = self.scope_span(window);
        let mut legend_x = px;
        for (ch, q) in self.view.scope.iter().enumerate() {
            if q.is_empty() {
                continue;
            }
            let col = CHANNEL[ch];
            let pts = trace(q, t0, window, px, pw, pw * g.scale, |v| {
                py + ph - (v / vmax).clamp(0.0, 1.0) * ph
            });
            g.polyline(&pts, col, 1.6, 1.0);
            let text = self.channel_label(ch, t0, t_end);
            legend_x += g.text(legend_x, r.1 + 6.0, FS - 1.0, col, &text, Align::Left) + 18.0;
        }
        if self.view.scope.iter().all(|q| q.is_empty()) {
            g.text(
                px + pw / 2.0,
                py + ph / 2.0 - 8.0,
                FS,
                pal.muted,
                "Clip a Virtual Oscilloscope Probe (Ch1–Ch4) onto a net and press Run.",
                Align::Center,
            );
        }
        g.text(
            px + pw,
            r.1 + r.3 - 16.0,
            FS - 2.0,
            pal.muted,
            &match trig_ch {
                Some(c) => format!(
                    "{:.2} ms/div · wheel to zoom · trigger: CH{} rising 50 %",
                    self.scope_ms,
                    c + 1
                ),
                None => format!("{:.2} ms/div · wheel to zoom", self.scope_ms),
            },
            Align::Right,
        );
    }
}

/// A title without its parenthetical (`LED (Red/Green/…)` → `LED`).
fn short_title(t: &str) -> String {
    t.split(" (").next().unwrap_or(t).to_string()
}

/// Frequency and duty cycle of a channel over a window.
fn measure(
    q: &std::collections::VecDeque<(f64, f32)>,
    t0: f64,
    t1: f64,
) -> (Option<f32>, Option<f32>) {
    let s: Vec<_> = q.iter().filter(|s| s.0 >= t0 && s.0 <= t1).collect();
    if s.len() < 4 {
        return (None, None);
    }
    let hi = s.iter().map(|x| x.1).fold(f32::MIN, f32::max);
    let lo = s.iter().map(|x| x.1).fold(f32::MAX, f32::min);
    if hi - lo < 0.5 {
        return (None, None);
    }
    let mid = (hi + lo) / 2.0;
    let rises: Vec<f64> = s
        .windows(2)
        .filter(|w| w[0].1 < mid && w[1].1 >= mid)
        .map(|w| w[1].0)
        .collect();
    let high = s.iter().filter(|x| x.1 >= mid).count() as f32 / s.len() as f32;
    if rises.len() < 2 {
        return (None, Some(high));
    }
    let period = (rises[rises.len() - 1] - rises[0]) / (rises.len() - 1) as f64;
    (Some((1.0 / period) as f32), Some(high))
}

/// One channel's trace, from `t0` over `window` seconds across `pw` logical
/// pixels at `px`, with `y` mapping volts to the screen. Stepped (digital
/// edges stay vertical) and reduced to at most four points per device pixel
/// column, so a fast PWM costs no more to stroke than a slow one. It stays
/// inside the plot by construction, so no clip mask is needed.
pub fn trace(
    q: &VecDeque<(f64, f32)>,
    t0: f64,
    window: f64,
    px: f32,
    pw: f32,
    cols: f32,
    y: impl Fn(f32) -> f32,
) -> Vec<(f32, f32)> {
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
    for s in q.iter().filter(|s| s.0 >= t0 && s.0 <= t0 + window) {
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
    }
    out.dedup();
    out
}

fn net_color(name: &str, accent: Rgb, i: usize) -> Rgb {
    match name {
        "GND" => Rgb::hex(0x9E9E9E),
        "5V" | "3V3" | "VIN" => Rgb::hex(0xEF5350),
        _ => [
            accent,
            Rgb::hex(0x66BB6A),
            Rgb::hex(0xFFA726),
            Rgb::hex(0xAB47BC),
            Rgb::hex(0x26C6DA),
        ][i % 5],
    }
}

/// A tiny schematic glyph inside a part's box.
fn symbol(g: &mut Gfx, kind: Kind, cx: f32, cy: f32, c: Rgb) {
    match kind {
        Kind::Resistor | Kind::Pot | Kind::Ldr => {
            let pts: Vec<(f32, f32)> = (0..=8)
                .map(|i| {
                    (
                        cx - 24.0 + i as f32 * 6.0,
                        cy + if i % 2 == 0 {
                            0.0
                        } else if i % 4 == 1 {
                            -6.0
                        } else {
                            6.0
                        },
                    )
                })
                .collect();
            g.polyline(&pts, c, 1.5, 1.0);
        }
        Kind::Led | Kind::RgbLed => {
            g.polygon(
                &[(cx - 8.0, cy - 8.0), (cx - 8.0, cy + 8.0), (cx + 6.0, cy)],
                c,
                0.9,
            );
            g.line(cx + 6.0, cy - 8.0, cx + 6.0, cy + 8.0, c, 1.6);
        }
        Kind::Capacitor => {
            g.line(cx - 3.0, cy - 10.0, cx - 3.0, cy + 10.0, c, 2.0);
            g.line(cx + 3.0, cy - 10.0, cx + 3.0, cy + 10.0, c, 2.0);
        }
        Kind::Button | Kind::Switch => {
            g.line(cx - 14.0, cy + 4.0, cx + 10.0, cy - 6.0, c, 1.6);
            g.circle(cx - 14.0, cy + 4.0, 2.0, c, 1.0);
            g.circle(cx + 14.0, cy + 4.0, 2.0, c, 1.0);
        }
        Kind::Supply => {
            g.line(cx - 10.0, cy - 4.0, cx + 10.0, cy - 4.0, c, 2.0);
            g.line(cx - 5.0, cy + 4.0, cx + 5.0, cy + 4.0, c, 2.0);
        }
        Kind::Servo | Kind::DcMotor | Kind::Stepper => {
            g.ring(cx, cy, 12.0, c, 1.5);
            g.text(cx, cy - 6.0, 11.0, c, "M", Align::Center);
        }
        _ => {}
    }
}

/// Prim's minimum spanning tree over points (edges as index pairs).
fn mst(pts: &[(f32, f32)]) -> Vec<(usize, usize)> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let mut in_tree = vec![false; n];
    let mut best = vec![(f32::MAX, 0usize); n];
    in_tree[0] = true;
    for (j, b) in best.iter_mut().enumerate().skip(1) {
        *b = (crate::ui::dist(pts[0], pts[j]), 0);
    }
    let mut edges = Vec::new();
    for _ in 1..n {
        let Some(k) = (0..n)
            .filter(|&i| !in_tree[i])
            .min_by(|&a, &b| best[a].0.total_cmp(&best[b].0))
        else {
            break;
        };
        in_tree[k] = true;
        edges.push((best[k].1, k));
        for j in 0..n {
            if !in_tree[j] {
                let d = crate::ui::dist(pts[k], pts[j]);
                if d < best[j].0 {
                    best[j] = (d, k);
                }
            }
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanning_tree_connects_every_pin_once() {
        let pts = [(0.0, 0.0), (10.0, 0.0), (0.0, 1.0), (10.0, 1.0)];
        let e = mst(&pts);
        assert_eq!(e.len(), 3);
        let total: f32 = e
            .iter()
            .map(|(a, b)| crate::ui::dist(pts[*a], pts[*b]))
            .sum();
        assert!((total - 12.0).abs() < 1e-4, "{total}");
    }

    #[test]
    fn measures_square_waves() {
        let mut q = std::collections::VecDeque::new();
        for i in 0..2000 {
            let t = i as f64 * 1e-5;
            let v = if (t * 500.0).fract() < 0.25 { 5.0 } else { 0.0 };
            q.push_back((t, v));
        }
        let (f, d) = measure(&q, 0.0, 0.02);
        assert!((f.unwrap() - 500.0).abs() < 5.0, "{f:?}");
        assert!((d.unwrap() - 0.25).abs() < 0.02, "{d:?}");
    }
}
