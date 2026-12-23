// SPDX-License-Identifier: Apache-2.0
//! Drawing the window: the cached static workbench layer (grid, parts,
//! wires, notes), the live overlay over it, and the tab views; the chrome
//! around them is in `chrome.rs`.

use crate::app::{App, Drag, FLASH, Focus, Hits, Sel, StaticKey, Tab};
use crate::chrome::FS;
use crate::draw_parts::{CHANNEL, draw_board_leds, draw_part, draw_state, part_transform};
use crate::gfx::{Align, Gfx, Rgb};
use crate::theme::Performance;
use lowlvl_sim_core::part::Kind;
use lowlvl_sim_core::project::prop;
use tiny_skia::{Pixmap, PixmapMut, Transform};

impl App {
    /// Render a frame into `pix` (device pixels at `scale`).
    pub fn render(&mut self, pix: PixmapMut<'_>, scale: f32) {
        let pal = self.pal;
        let aa = self.settings.performance == Performance::High;
        let mut hits = Hits::default();
        self.art.next_frame();
        let canvas = self.canvas_rect();
        if self.tab == Tab::Breadboard {
            self.ensure_static(scale, canvas);
        }
        let mut fonts = std::mem::take(&mut self.fonts);
        {
            let mut g = Gfx::new(pix, &mut fonts, scale, aa);
            g.audit = self.audit.take();
            g.clear(pal.bg);
            match self.tab {
                Tab::Breadboard => {
                    if let Some((_, layer)) = &self.static_layer {
                        g.blit(layer, canvas.0, canvas.1);
                    }
                    // what reaches past the canvas is covered by the chrome
                    self.overlay(&mut g);
                    // kept inside the canvas by `scope_rect`; unclipped it
                    // stays on tiny-skia's fast path
                    if self.quick_start() {
                        self.quick_start_card(&mut g, &mut hits, canvas);
                    } else if self.settings.scope_dock {
                        self.scope_overlay(&mut g, &mut hits);
                    }
                }
                Tab::Schematic => self.draw_schematic(&mut g, canvas, &mut hits),
                Tab::Pcb => self.draw_pcb(&mut g, canvas, &mut hits),
                Tab::Bridge => self.draw_bridge(&mut g, canvas, &mut hits),
                Tab::Scope => self.draw_scope(&mut g, canvas, &mut hits),
            }
            self.chrome(&mut g, &mut hits);
            self.audit = g.audit.take();
        }
        self.fonts = fonts;
        self.hits = hits;
    }

    /// Re-rasterise the workbench (grid, parts, wires, notes) when it changed.
    fn ensure_static(&mut self, scale: f32, canvas: (f32, f32, f32, f32)) {
        let key = StaticKey {
            generation: self.generation,
            cam: (
                (self.cam.x * 100.0) as i64,
                (self.cam.y * 100.0) as i64,
                (self.cam.z * 100.0) as i64,
            ),
            size: ((canvas.2 * scale) as u32, (canvas.3 * scale) as u32),
            theme: self.theme_name().to_string(),
            perf: self.settings.performance,
            grid: self.settings.grid,
            canvas: (
                canvas.0 as i32,
                canvas.1 as i32,
                canvas.2 as i32,
                canvas.3 as i32,
            ),
        };
        if self.static_layer.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let Some(mut layer) = Pixmap::new(key.size.0.max(1), key.size.1.max(1)) else {
            return;
        };
        let pal = self.pal;
        let aa = self.settings.performance == Performance::High;
        let mut fonts = std::mem::take(&mut self.fonts);
        {
            let mut g = Gfx::new(layer.as_mut(), &mut fonts, scale, aa);
            g.clear(pal.canvas);
            let z = self.cam.z;
            if self.settings.grid {
                // 1.0" lines; 0.1" dots once they are far enough apart
                let major = pal.grid;
                let dot = pal.grid.mix(pal.canvas, 0.35);
                let (x0, y0) = (self.cam.x.floor(), self.cam.y.floor());
                if z >= 6.0 {
                    let r = (z * 0.06).clamp(0.6, 1.2);
                    let mut wy = y0;
                    while (wy - self.cam.y) * z < canvas.3 {
                        let mut wx = x0;
                        while (wx - self.cam.x) * z < canvas.2 {
                            if (wx as i64) % 10 != 0 && (wy as i64) % 10 != 0 {
                                let (sx, sy) = ((wx - self.cam.x) * z, (wy - self.cam.y) * z);
                                g.rect(sx - r / 2.0, sy - r / 2.0, r, r, dot);
                            }
                            wx += 1.0;
                        }
                        wy += 1.0;
                    }
                }
                let mut wx = (self.cam.x / 10.0).floor() * 10.0;
                while (wx - self.cam.x) * z < canvas.2 {
                    g.rect((wx - self.cam.x) * z, 0.0, 1.0, canvas.3, major);
                    wx += 10.0;
                }
                let mut wy = (self.cam.y / 10.0).floor() * 10.0;
                while (wy - self.cam.y) * z < canvas.3 {
                    g.rect(0.0, (wy - self.cam.y) * z, canvas.2, 1.0, major);
                    wy += 10.0;
                }
            }
            let view = Transform::from_scale(z, z).pre_translate(-self.cam.x, -self.cam.y);
            let parts = self.project.parts.clone();
            // breadboards under everything else
            let mut order: Vec<_> = parts.iter().collect();
            order.sort_by_key(|p| {
                self.def(&p.part)
                    .map(|d| d.kind != Kind::Breadboard)
                    .unwrap_or(true)
            });
            for p in order {
                let Some(d) = self.def(&p.part).cloned() else {
                    continue;
                };
                g.xf = view.pre_concat(part_transform(p, &d));
                draw_part(&mut g, p, &d, &mut self.art, aa);
                // drawn larger or smaller, its leads still reach the holes
                if p.grip && (p.scale - 1.0).abs() > 0.01 {
                    g.xf = view;
                    for pin in &d.pins {
                        let a = lowlvl_sim_core::project::body_pos(p, &d, pin.x, pin.y);
                        let Some(b) = lowlvl_sim_core::project::pin_pos(p, &d, &pin.id) else {
                            continue;
                        };
                        if dist(a, b) > 0.05 {
                            g.line(a.0, a.1, b.0, b.1, Rgb::hex(0x7D868F), 0.2);
                            g.line(a.0, a.1, b.0, b.1, Rgb::hex(0xC3CAD1), 0.11);
                        }
                    }
                }
            }
            g.xf = view;
            let flat = self.settings.performance == Performance::Legacy;
            for w in self.project.wires.clone() {
                let Some(pts) = self.wire_points(&w) else {
                    continue;
                };
                draw_wire(&mut g, &pts, Rgb::hex(w.color.rgb()), z, flat);
            }
            for n in self.project.notes.clone() {
                draw_note(&mut g, &n, &n.text, z, flat);
            }
            g.xf = Transform::identity();
        }
        self.fonts = fonts;
        self.static_layer = Some((key, layer));
    }

    /// Live elements over the cached workbench.
    fn overlay(&mut self, g: &mut Gfx) {
        let pal = self.pal;
        let c = self.canvas_rect();
        let view = Transform::from_translate(c.0, c.1)
            .pre_scale(self.cam.z, self.cam.z)
            .pre_translate(-self.cam.x, -self.cam.y);
        let aa = self.settings.performance == Performance::High;
        for p in self.project.parts.clone() {
            let Some(d) = self.def(&p.part).cloned() else {
                continue;
            };
            g.xf = view.pre_concat(part_transform(&p, &d));
            let art = self.art.art(&d, Some(&p));
            if let (Some(st), Some(a)) = (self.view.states.get(&p.uid), &art) {
                draw_state(g, &p, &d, st, a, aa);
            }
            // the active board's on-board LEDs: ON, L (its LED pin), TX/RX
            if let (Some(mcu), Some(a)) = (&d.mcu, &art)
                && self.view.board_uid == Some(p.uid)
            {
                let pin = format!("D{}", mcu.led_pin);
                let l_on = self
                    .view
                    .netlist
                    .net_of
                    .get(&lowlvl_sim_core::project::PinRef { uid: p.uid, pin })
                    .and_then(|n| self.view.net_volts.get(*n))
                    .is_some_and(|v| *v > mcu.voltage * 0.5);
                let mut lit = vec![("led-ON", Rgb::hex(0x4ADE80))];
                if l_on {
                    lit.push(("led-L", Rgb::hex(0xFFC107)));
                }
                if self.tx_flash.is_some_and(|t| t.elapsed() < FLASH) {
                    lit.push(("led-TX", Rgb::hex(0xFFC107)));
                }
                if self.rx_flash.is_some_and(|t| t.elapsed() < FLASH) {
                    lit.push(("led-RX", Rgb::hex(0xFFC107)));
                }
                draw_board_leds(g, a, &lit, aa);
            }
            let selected = self.sel == Sel::Part(p.uid);
            let hovered = self.hover_part == Some(p.uid) && matches!(self.drag, Drag::None);
            if selected || (hovered && d.kind != Kind::Breadboard) {
                let col = if selected {
                    pal.accent
                } else {
                    pal.accent.mix(pal.canvas, 0.5)
                };
                g.rounded_stroke(
                    -0.6,
                    -0.6,
                    d.size.0 + 1.2,
                    d.size.1 + 1.2,
                    0.5,
                    col,
                    if selected { 0.22 } else { 0.12 },
                );
                if p.locked && selected {
                    g.text(d.size.0, -1.8, 0.9, pal.accent, "locked", Align::Right);
                }
            }
        }
        g.xf = view;
        if let Some((uid, corners)) = self.handles() {
            // the same size on screen at every zoom
            let r = 4.5 / self.cam.z;
            for c in corners {
                g.rounded(c.0 - r, c.1 - r, 2.0 * r, 2.0 * r, r * 0.3, pal.canvas, 1.0);
                g.rounded_stroke(
                    c.0 - r,
                    c.1 - r,
                    2.0 * r,
                    2.0 * r,
                    r * 0.3,
                    pal.accent,
                    1.6 / self.cam.z,
                );
            }
            if matches!(self.drag, Drag::Resize { .. })
                && let Some(p) = self.project.part(uid)
            {
                let t = format!("{:.0} %", p.scale * 100.0);
                let x = (corners[0].0 + corners[1].0) / 2.0;
                let size = 12.0 / self.cam.z;
                g.text(
                    x,
                    corners[0].1 - size * 1.8,
                    size,
                    pal.accent,
                    &t,
                    Align::Center,
                );
            }
        }
        // hovering a pin or wire lights its whole net: every wire on it and
        // every connected hole (breadboard strips and rails)
        let hover_net = self
            .hover_pin
            .as_ref()
            .and_then(|p| self.netlist.net_of.get(p).copied())
            .or_else(|| {
                let w = self
                    .project
                    .wires
                    .iter()
                    .find(|w| Some(w.uid) == self.hover_wire)?;
                self.netlist.net_of.get(&w.a).copied()
            });
        if let Some(net) = hover_net {
            for w in self.project.wires.clone() {
                if self.netlist.net_of.get(&w.a) == Some(&net)
                    && let Some(pts) = self.wire_points(&w)
                {
                    g.rounded_polyline(&pts, 0.55, pal.accent, 0.62, 0.35);
                }
            }
            for r in self.netlist.nets[net].clone() {
                if let Some(p) = self.project.part(r.uid).cloned()
                    && let Some(d) = self.def(&p.part).cloned()
                    && let Some(pos) = lowlvl_sim_core::project::pin_pos(&p, &d, &r.pin)
                {
                    if aa {
                        g.glow(pos.0, pos.1, 0.7, pal.accent, 0.55);
                    }
                    g.ring(pos.0, pos.1, 0.3, pal.accent, 0.07);
                }
            }
        }
        if let Some(pos) = self.hover_pin.as_ref().and_then(|pin| {
            let p = self.project.part(pin.uid)?;
            lowlvl_sim_core::project::pin_pos(p, self.def(&p.part)?, &pin.pin)
        }) {
            g.ring(pos.0, pos.1, 0.5, pal.accent, 0.12);
        }
        // selected wire: outline and its corner handles
        if let Sel::Wire(u) = self.sel
            && let Some(w) = self.project.wires.iter().find(|w| w.uid == u).cloned()
            && let Some(pts) = self.wire_points(&w)
        {
            g.rounded_polyline(&pts, 0.55, pal.accent, 0.5, 0.45);
            for b in &w.bends {
                g.circle(b.0, b.1, 0.34, pal.canvas, 1.0);
                g.ring(b.0, b.1, 0.34, pal.accent, 0.1);
            }
        }
        if let Some(n) = match self.sel {
            Sel::Note(u) => self.project.notes.iter().find(|n| n.uid == u).cloned(),
            _ => None,
        } {
            g.rounded_stroke(
                n.x - 0.2,
                n.y - 0.2,
                n.w + 0.4,
                n.h + 0.4,
                0.4,
                pal.accent,
                0.15,
            );
            if self.focus == Focus::Note(n.uid) {
                let text = format!("{}▏", self.edit);
                draw_note(g, &n, &text, self.cam.z, false);
            }
        }
        // current flow: dots moving along wires that carry current
        if self.settings.current_flow && self.view.running {
            let t = self.started.elapsed().as_secs_f32();
            for w in self.project.wires.clone() {
                let amps = [&w.a, &w.b]
                    .iter()
                    .filter_map(|r| self.view.pin_amps.get(r))
                    .map(|a| a.abs())
                    .fold(0.0f32, f32::max);
                if amps < 1e-4 {
                    continue;
                }
                let Some(pts) = self.wire_points(&w) else {
                    continue;
                };
                let len: f32 = pts.windows(2).map(|s| dist(s[0], s[1])).sum();
                let speed = (amps * 400.0).clamp(1.0, 20.0);
                let mut d = (t * speed) % 2.0;
                while d < len {
                    if let Some(p) = point_along(&pts, d) {
                        g.circle(p.0, p.1, 0.16, Rgb::hex(0xFFEB3B), 0.9);
                    }
                    d += 2.0;
                }
            }
        }
        // the wire being drawn
        if let Some(wr) = self.wiring.clone() {
            let start = self.project.part(wr.from.uid).and_then(|p| {
                lowlvl_sim_core::project::pin_pos(p, self.def(&p.part)?, &wr.from.pin)
            });
            if let Some(s) = start {
                let mut pts = vec![s];
                pts.extend(&wr.bends);
                pts.push(self.to_world(self.mouse.0, self.mouse.1));
                g.polyline(&pts, pal.accent, 0.3, 0.85);
            }
        }
        // probe callouts: live voltage next to every probe
        let mut callouts = Vec::new();
        for p in self.project.parts.clone() {
            let Some(d) = self.def(&p.part).cloned() else {
                continue;
            };
            if d.kind != Kind::Probe {
                continue;
            }
            let ch = prop(&p, &d, "channel")
                .and_then(|c| c.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 4);
            let v = self.view.probes[ch - 1];
            if let (Some(v), Some(pos)) = (v, lowlvl_sim_core::project::pin_pos(&p, &d, "tip")) {
                // screen-space label: same size at every zoom
                let (sx, sy) = (
                    (pos.0 - self.cam.x) * self.cam.z + c.0,
                    (pos.1 - self.cam.y) * self.cam.z + c.1,
                );
                callouts.push((sx, sy, CHANNEL[ch - 1], format!("CH{ch} {v:.2} V")));
            }
        }
        g.xf = Transform::identity();
        let mut taken: Vec<(f32, f32, f32)> = Vec::new();
        for (sx, mut sy, col, text) in callouts {
            let w = g.text_width(&text, FS - 1.0) + 12.0;
            // probes side by side: one label above the other
            while taken
                .iter()
                .any(|t| (t.1 - sy).abs() < 21.0 && sx < t.0 + t.2 && t.0 < sx + w)
            {
                sy -= 22.0;
            }
            taken.push((sx, sy, w));
            g.rounded(sx + 12.0, sy - 34.0, w, 20.0, 5.0, Rgb::hex(0x111827), 0.9);
            g.text(sx + 18.0, sy - 31.0, FS - 1.0, col, &text, Align::Left);
        }
        if let Some((net, amps)) = self.hovered_net() {
            self.net_badge(g, c, net, amps);
        }
        self.fault_banner(g, c);
    }

    /// The first fault, in the canvas' corner: what is wrong and what to do.
    fn fault_banner(&self, g: &mut Gfx, c: (f32, f32, f32, f32)) {
        let pal = self.pal;
        let Some(f) = self.view.faults.first() else {
            return;
        };
        let bg = if f.severe { pal.error } else { pal.warn };
        let more = match self.view.faults.len() {
            1 => String::new(),
            n => format!("  (+{} more)", n - 1),
        };
        let text = format!("⚠ {f}{more}");
        let room = (c.2 - 40.0).max(60.0);
        let lines = g.wrap_text_to_px(&text, FS, room);
        let w = lines
            .iter()
            .map(|l| g.text_width(l, FS))
            .fold(0.0, f32::max)
            + 20.0;
        let h = lines.len() as f32 * 17.0 + 9.0;
        let (x, y) = (c.0 + 10.0, c.1 + 10.0);
        g.rounded(x, y, w, h, 6.0, bg, 1.0);
        g.push_region((x, y, w, h), "fault banner");
        let ink = Rgb::hex(0x0B0F16).readable_on(bg);
        for (i, l) in lines.iter().enumerate() {
            let ly = y + 5.0 + i as f32 * 17.0;
            g.text(x + 10.0, ly, FS, ink, l, Align::Left);
        }
        g.pop_region();
    }

    /// `D13 · HIGH · 5.00 V` beside the cursor.
    pub fn net_badge(&self, g: &mut Gfx, c: (f32, f32, f32, f32), net: usize, amps: Option<f32>) {
        let pal = self.pal;
        let (text, probed) = self.net_text(net, amps);
        let (mx, my) = self.mouse;
        let w = g.text_width(&text, FS - 0.5) + 16.0;
        let x = (mx + 14.0).min(c.0 + c.2 - w - 6.0).max(c.0 + 4.0);
        let y = (my + 18.0).min(c.1 + c.3 - 30.0);
        let border = if probed { pal.accent2 } else { pal.accent };
        g.rounded(x + 1.0, y + 2.0, w, 24.0, 6.0, Rgb(0, 0, 0), 0.3);
        g.rounded(x, y, w, 24.0, 6.0, pal.elev, 1.0);
        g.rounded_stroke(x, y, w, 24.0, 6.0, border, 1.2);
        g.push_region((x, y, w, 24.0), "hover badge");
        let ink = pal.fg.readable_on(pal.elev);
        g.text(x + 8.0, y + 5.5, FS - 0.5, ink, &text, Align::Left);
        g.pop_region();
    }

    /// `HIGH · 5.00 V`; only the voltage without a board, and between the
    /// two logic levels.
    pub fn level_text(&self, net: usize) -> String {
        let v = self.view.net_volts.get(net).copied().unwrap_or(0.0);
        let level = self
            .view
            .board
            .as_ref()
            .and_then(|b| logic_level(v, b.voltage))
            .map(|l| format!("{l} · "))
            .unwrap_or_default();
        format!("{level}{v:.2} V")
    }

    /// A readable net name: the board pin on it, else the first part pin.
    pub fn net_name(&self, net: usize) -> String {
        let mut best: Option<String> = None;
        for r in &self.netlist.nets[net] {
            let Some(p) = self.project.part(r.uid) else {
                continue;
            };
            let Some(d) = self.def(&p.part) else { continue };
            if d.mcu.is_some() || d.kind == Kind::Supply {
                let pin = d.pin(&r.pin).map(|x| x.name.clone()).unwrap_or_default();
                return base_pin_name(&pin).to_string();
            }
            if best.is_none() && d.kind != Kind::Breadboard {
                best = d
                    .pin(&r.pin)
                    .map(|x| format!("{} {}", d.title.split(' ').next().unwrap_or(""), x.name));
            }
        }
        best.unwrap_or_else(|| format!("N{net}"))
    }

    /// The net of the pin or wire under the cursor, and its current.
    fn hovered_net(&self) -> Option<(usize, Option<f32>)> {
        if let Some(pin) = &self.hover_pin {
            let amps = self.view.pin_amps.get(pin).map(|a| a.abs());
            return Some((*self.netlist.net_of.get(pin)?, amps));
        }
        let w = self
            .project
            .wires
            .iter()
            .find(|w| Some(w.uid) == self.hover_wire)?;
        let amps = [&w.a, &w.b]
            .iter()
            .filter_map(|r| self.view.pin_amps.get(r))
            .map(|a| a.abs())
            .fold(0.0f32, f32::max);
        Some((*self.netlist.net_of.get(&w.a)?, Some(amps)))
    }

    /// `D9 · HIGH · 5.00 V · 14.5 mA · CH1`; the flag says whether a probe
    /// is on the net.
    fn net_text(&self, net: usize, amps: Option<f32>) -> (String, bool) {
        let probe = self.project.parts.iter().find_map(|p| {
            let d = self.def(&p.part)?;
            (d.kind == Kind::Probe && self.netlist.net(p.uid, "tip") == Some(net))
                .then(|| prop(p, d, "channel").unwrap_or("1").to_string())
        });
        let mut text = format!("{} · {}", self.net_name(net), self.level_text(net));
        if let Some(a) = amps {
            text.push_str(&format!(" · {:.1} mA", a * 1000.0));
        }
        if let Some(ch) = &probe {
            text.push_str(&format!(" · CH{ch}"));
        }
        (text, probe.is_some())
    }
}

/// What a digital input reads at `v` volts on a board of `vcc` volts: HIGH
/// from 60 %, LOW up to 30 %, nothing reliable in between.
pub fn logic_level(v: f32, vcc: f32) -> Option<&'static str> {
    if v >= vcc * 0.6 {
        Some("HIGH")
    } else if v <= vcc * 0.3 {
        Some("LOW")
    } else {
        None
    }
}

/// A jumper wire: drop shadow, dark edge, 3.2 px insulation (at 100 %),
/// a 1 px highlight and metal pin tips, with rounded corners.
pub fn draw_wire(g: &mut Gfx, pts: &[(f32, f32)], c: Rgb, z: f32, flat: bool) {
    let px = 1.0 / (z / crate::app::ZOOM_100);
    let unit = crate::app::ZOOM_100.recip();
    let (ins, r) = (3.2 * unit, 0.55);
    let black = Rgb(0, 0, 0);
    if !flat {
        let sh = 1.5 * unit;
        let shadow: Vec<(f32, f32)> = pts.iter().map(|p| (p.0 + sh, p.1 + sh)).collect();
        g.rounded_polyline(&shadow, r, black, ins + 1.4 * unit, 0.32);
    }
    g.rounded_polyline(pts, r, c.mix(black, 0.5), ins + 1.3 * unit, 1.0);
    g.rounded_polyline(pts, r, c, ins, 1.0);
    if !flat {
        let hl = 0.7 * unit;
        let shine: Vec<(f32, f32)> = pts.iter().map(|p| (p.0 - hl, p.1 - hl)).collect();
        g.rounded_polyline(
            &shine,
            r,
            c.mix(Rgb(255, 255, 255), 0.5),
            unit.max(px * 0.8),
            0.55,
        );
    }
    for e in [pts[0], pts[pts.len() - 1]] {
        g.circle(e.0, e.1, 2.6 * unit, Rgb::hex(0x6B737D), 1.0);
        g.circle(e.0, e.1, 1.9 * unit, Rgb::hex(0xD5DAE0), 1.0);
        if !flat {
            g.circle(
                e.0 - 0.5 * unit,
                e.1 - 0.5 * unit,
                0.8 * unit,
                Rgb(255, 255, 255),
                0.8,
            );
        }
    }
}

/// A yellow sticky note with a soft shadow and a folded corner.
pub fn draw_note(g: &mut Gfx, n: &lowlvl_sim_core::project::Note, text: &str, z: f32, flat: bool) {
    let paper = Rgb::hex(0xF4DC86);
    let fold = 1.1f32.min(n.w * 0.3).min(n.h * 0.3);
    if !flat {
        let d = 3.0 / z;
        g.rounded(n.x + d, n.y + d * 1.4, n.w, n.h, 0.25, Rgb(0, 0, 0), 0.28);
    }
    g.polygon(
        &[
            (n.x, n.y),
            (n.x + n.w, n.y),
            (n.x + n.w, n.y + n.h - fold),
            (n.x + n.w - fold, n.y + n.h),
            (n.x, n.y + n.h),
        ],
        paper,
        1.0,
    );
    g.rect_a(n.x, n.y, n.w, 0.35, Rgb(255, 255, 255), 0.25);
    g.polygon(
        &[
            (n.x + n.w, n.y + n.h - fold),
            (n.x + n.w - fold, n.y + n.h - fold),
            (n.x + n.w - fold, n.y + n.h),
        ],
        paper.mix(Rgb::hex(0x8A6D1E), 0.45),
        1.0,
    );
    let lines = g.wrap_text_to_px(text, 1.0, n.w - 1.2);
    let max = ((n.h - 0.6) / 1.4).max(0.0) as usize;
    for (i, line) in lines.iter().take(max).enumerate() {
        g.text(
            n.x + 0.6,
            n.y + 0.5 + i as f32 * 1.4,
            1.0,
            Rgb::hex(0x1D2129),
            line,
            Align::Left,
        );
    }
}

/// Key names as this OS prints them: Cmd and Opt on macOS.
pub fn os_keys(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        keys.replace("Ctrl+", "Cmd+").replace("Alt+", "Opt+")
    } else {
        keys.to_string()
    }
}

/// Duplicate board pins share a name: `GND2` / `RESET2` → `GND` / `RESET`
/// (but `D13` and `A2` stay as they are).
pub fn base_pin_name(name: &str) -> &str {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if matches!(base, "GND" | "RESET" | "5V" | "VIN") {
        base
    } else {
        name
    }
}

pub fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Point `d` units along a polyline.
pub fn point_along(pts: &[(f32, f32)], mut d: f32) -> Option<(f32, f32)> {
    for s in pts.windows(2) {
        let l = dist(s[0], s[1]);
        if d <= l && l > 0.0 {
            let t = d / l;
            return Some((
                s[0].0 + (s[1].0 - s[0].0) * t,
                s[0].1 + (s[1].1 - s[0].1) * t,
            ));
        }
        d -= l;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_labels_use_the_os_names() {
        let want = if cfg!(target_os = "macos") {
            "Cmd+Shift+S · Opt+drag"
        } else {
            "Ctrl+Shift+S · Alt+drag"
        };
        assert_eq!(os_keys("Ctrl+Shift+S · Alt+drag"), want);
    }

    #[test]
    fn logic_levels_leave_the_middle_open() {
        assert_eq!(logic_level(5.0, 5.0), Some("HIGH"));
        assert_eq!(logic_level(3.3, 5.0), Some("HIGH"));
        assert_eq!(logic_level(0.0, 3.3), Some("LOW"));
        assert_eq!(logic_level(2.5, 5.0), None);
    }

    #[test]
    fn duplicate_pin_names_fold_but_numbered_pins_do_not() {
        assert_eq!(base_pin_name("GND3"), "GND");
        assert_eq!(base_pin_name("RESET2"), "RESET");
        assert_eq!(base_pin_name("D13"), "D13");
        assert_eq!(base_pin_name("A2"), "A2");
        assert_eq!(base_pin_name("3V3"), "3V3");
    }

    #[test]
    fn points_along_a_polyline() {
        let pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        assert_eq!(point_along(&pts, 5.0), Some((5.0, 0.0)));
        assert_eq!(point_along(&pts, 15.0), Some((10.0, 5.0)));
        assert_eq!(point_along(&pts, 25.0), None);
    }
}
