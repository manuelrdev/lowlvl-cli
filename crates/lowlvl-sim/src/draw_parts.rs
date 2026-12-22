// SPDX-License-Identifier: Apache-2.0
//! Part artwork: the vector SVGs of the built-in parts (and the art of
//! imported parts), rasterised per zoom level and cached, with the live state
//! (glow, servo horns, displays, on-board LEDs) drawn over them at anchors the
//! SVGs name. Drawing happens in the part's local 0.1" units; the caller sets
//! `Gfx::xf` to the part's placement transform.

use crate::gfx::{Align, Gfx, Rgb};
use lowlvl_sim_core::part::{Kind, PartDef};
use lowlvl_sim_core::project::{Placed, body_pos, prop, prop_f32};
use lowlvl_sim_core::sim::PartState;
use lowlvl_sim_core::{art, color};
use resvg::usvg;
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{Pixmap, Transform};

/// Scope channel colours, shared by probes, callouts and traces.
pub const CHANNEL: [Rgb; 4] = [
    Rgb::hex(0x22D3EE),
    Rgb::hex(0xF59E0B),
    Rgb::hex(0xA3E635),
    Rgb::hex(0xF472B6),
];

/// Placement transform: local part units → world units.
pub fn part_transform(p: &Placed, d: &PartDef) -> Transform {
    let at = |x, y| body_pos(p, d, x, y);
    let (o, x, y) = (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0));
    Transform::from_row(x.0 - o.0, x.1 - o.1, y.0 - o.0, y.1 - o.1, o.0, o.1)
}

pub fn led_rgb(name: &str) -> Rgb {
    match name {
        "green" => Rgb::hex(0x2ECC40),
        "blue" => Rgb::hex(0x2F80ED),
        "yellow" => Rgb::hex(0xFFD60A),
        "white" => Rgb::hex(0xF5F7FF),
        _ => Rgb::hex(0xFF3B30),
    }
}

/// (x, y, w, h) in part units.
pub type Rect = (f32, f32, f32, f32);

/// Elements of the built-in SVGs the overlay draws at.
const ANCHORS: &[&str] = &[
    "led-L", "led-ON", "led-TX", "led-RX", "dome", "cap", "knob", "shaft", "rotor", "screen",
    "display", "ring", "bands", "slot", "body",
];

/// A parsed part drawing.
pub struct Art {
    key: String,
    tree: usvg::Tree,
    /// Part-local position of the drawing's top-left corner.
    origin: (f32, f32),
    /// Part units per SVG canvas unit.
    unit: (f32, f32),
    anchors: HashMap<&'static str, Rect>,
}

impl Art {
    pub fn anchor(&self, id: &str) -> Option<Rect> {
        self.anchors.get(id).copied()
    }

    pub fn center(&self, id: &str) -> Option<(f32, f32)> {
        self.anchor(id).map(|r| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0))
    }

    /// The drawing's extent in part units (connectors may overhang).
    pub fn bounds(&self) -> Rect {
        let s = self.tree.size();
        (
            self.origin.0,
            self.origin.1,
            s.width() * self.unit.0,
            s.height() * self.unit.1,
        )
    }
}

struct Raster {
    pix: Rc<Pixmap>,
    used: u64,
}

/// Parsed drawings and their rasters, keyed by part, variant and zoom.
#[derive(Default)]
pub struct ArtCache {
    arts: HashMap<String, Option<Rc<Art>>>,
    rasters: HashMap<(String, u32), Raster>,
    /// Palette thumbnails, rendered once at their exact device size.
    thumbs: HashMap<(String, u32, u32), Rc<Pixmap>>,
    bytes: usize,
    frame: u64,
    fonts: Option<usvg::FontdbResolver>,
}

/// Rasters unused in the current frame go once the cache passes this size.
const RASTER_BUDGET: usize = 12 << 20;
const MAX_SIDE: f32 = 4096.0;
const MAX_PIXELS: f32 = 4.0e6;

/// The SVG source of a part as placed: built-in art with its variant
/// (LED colour, driver chip) applied, or an imported part's own SVG.
fn source<'a>(d: &'a PartDef, p: Option<&Placed>) -> Option<(Cow<'a, str>, String)> {
    let Some(svg) = art::builtin(&d.id) else {
        return d
            .svg
            .as_deref()
            .map(|s| (Cow::Borrowed(s.as_str()), String::new()));
    };
    let get = |k: &str| p.and_then(|p| prop(p, d, k)).unwrap_or("");
    match d.kind {
        Kind::Led if !matches!(get("color"), "" | "red") => {
            let c = led_rgb(get("color"));
            let hex = |c: Rgb| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
            let black = Rgb(0, 0, 0);
            let s = svg
                .replace("#e53935", &hex(c))
                .replace("#c62828", &hex(c.mix(black, 0.2)))
                .replace("#8e1b18", &hex(c.mix(black, 0.45)))
                .replace("#5e0f0d", &hex(c.mix(black, 0.62)));
            Some((Cow::Owned(s), get("color").to_string()))
        }
        Kind::MotorDriver if get("chip") == "DRV8833" => Some((
            Cow::Owned(svg.replace(">L298N<", ">DRV8833<")),
            "DRV8833".into(),
        )),
        _ => Some((Cow::Borrowed(svg), String::new())),
    }
}

impl ArtCache {
    /// Start a frame; over budget, the rasters unused for longest go first.
    pub fn next_frame(&mut self) {
        while self.bytes > RASTER_BUDGET {
            let old = self.rasters.iter().min_by_key(|(_, r)| r.used);
            // what the last frame drew is needed again
            let Some(k) = old
                .filter(|(_, r)| r.used < self.frame)
                .map(|o| o.0.clone())
            else {
                break;
            };
            if let Some(r) = self.rasters.remove(&k) {
                self.bytes -= r.pix.data().len();
            }
        }
        self.frame += 1;
    }

    fn fonts(&mut self) -> &usvg::FontdbResolver {
        // only the bundled font: no system font scan, same text on every OS
        self.fonts.get_or_insert_with(|| {
            usvg::FontdbResolver::new(|| {
                let mut db = usvg::fontdb::Database::new();
                db.load_font_data(crate::gfx::FONT.to_vec());
                db.set_monospace_family("DejaVu Sans Mono");
                db.set_sans_serif_family("DejaVu Sans Mono");
                db.set_serif_family("DejaVu Sans Mono");
                db
            })
        })
    }

    /// The parsed drawing of a part (as placed, for its variant).
    pub fn art(&mut self, d: &PartDef, p: Option<&Placed>) -> Option<Rc<Art>> {
        let (svg, variant) = source(d, p)?;
        let key = format!("{}\u{1f}{variant}", d.id);
        if let Some(a) = self.arts.get(&key) {
            return a.clone();
        }
        let built = self.parse(d, &svg, key.clone()).map(Rc::new);
        if self.arts.len() > 160 {
            self.arts.clear();
        }
        self.arts.insert(key, built.clone());
        built
    }

    fn parse(&mut self, d: &PartDef, svg: &str, key: String) -> Option<Art> {
        let opts = usvg::Options {
            font_family: "DejaVu Sans Mono".into(),
            ..Default::default()
        };
        // imported art is untrusted: only embedded `data:` images, never a
        // path on this machine (`/dev/zero` would never finish reading)
        let resolvers = usvg::Resolvers {
            font: self.fonts(),
            image_href: usvg::ImageHrefResolver {
                resolve_string: Box::new(|_, _, _| None),
                ..Default::default()
            },
        };
        let tree = usvg::Tree::from_str(svg, &opts, &resolvers).ok()?;
        let size = tree.size();
        let (origin, unit) = if art::builtin(&d.id).is_some() {
            // built-in art: mils, with the viewBox origin where it overhangs
            let vb = art::view_box(svg)?;
            ((vb.0 / 100.0, vb.1 / 100.0), (0.01, 0.01))
        } else {
            // imported art fills the part's footprint
            (
                (0.0, 0.0),
                (d.size.0 / size.width(), d.size.1 / size.height()),
            )
        };
        let anchors = ANCHORS
            .iter()
            .filter_map(|id| {
                let b = tree.node_by_id(id)?.abs_bounding_box()?;
                Some((
                    *id,
                    (
                        origin.0 + b.x() * unit.0,
                        origin.1 + b.y() * unit.1,
                        b.width() * unit.0,
                        b.height() * unit.1,
                    ),
                ))
            })
            .collect();
        Some(Art {
            key,
            tree,
            origin,
            unit,
            anchors,
        })
    }

    /// The drawing rasterised for about `ppu` device pixels per part unit;
    /// returns the raster and its exact pixels per unit.
    fn raster(&mut self, a: &Art, ppu: f32) -> Option<(Rc<Pixmap>, f32)> {
        let (_, _, w, h) = a.bounds();
        // zoom buckets a quarter octave apart, rounded up so the raster is
        // only ever scaled down
        let mut b = 2f32.powf((ppu.max(0.25).log2() * 4.0).ceil() / 4.0);
        b = b
            .min(MAX_SIDE / w.max(h))
            .min((MAX_PIXELS / (w * h)).sqrt())
            .max(0.25);
        let key = (a.key.clone(), (b * 64.0) as u32);
        let frame = self.frame;
        if let Some(r) = self.rasters.get_mut(&key) {
            r.used = frame;
            return Some((r.pix.clone(), b));
        }
        let mut pix = Pixmap::new(
            (w * b).ceil().max(1.0) as u32,
            (h * b).ceil().max(1.0) as u32,
        )?;
        resvg::render(
            &a.tree,
            Transform::from_scale(a.unit.0 * b, a.unit.1 * b),
            &mut pix.as_mut(),
        );
        let pix = Rc::new(pix);
        self.bytes += pix.data().len();
        self.rasters.insert(
            key,
            Raster {
                pix: pix.clone(),
                used: frame,
            },
        );
        Some((pix, b))
    }

    /// Draw a part's art through `g.xf`; returns the drawing for overlays.
    pub fn draw(
        &mut self,
        g: &mut Gfx,
        d: &PartDef,
        p: Option<&Placed>,
        smooth: bool,
    ) -> Option<Rc<Art>> {
        let a = self.art(d, p)?;
        let ppu = g.xf_scale() * g.scale;
        let (pix, b) = self.raster(&a, ppu)?;
        g.pixmap(
            &pix,
            Transform::from_translate(a.origin.0, a.origin.1).pre_scale(1.0 / b, 1.0 / b),
            smooth,
        );
        Some(a)
    }
}

/// Static artwork of a placed part: its drawing plus what its properties
/// show (resistor bands, switch lever, capacitor value, supply voltage).
pub fn draw_part(g: &mut Gfx, p: &Placed, d: &PartDef, cache: &mut ArtCache, smooth: bool) {
    let Some(a) = cache.draw(g, d, Some(p), smooth) else {
        plain(g, d);
        return;
    };
    match d.kind {
        Kind::Resistor => {
            let Some((x, y, w, h)) = a.anchor("bands") else {
                return;
            };
            let ohms = prop(p, d, "ohms")
                .and_then(color::parse_ohms)
                .unwrap_or(220.0);
            let five = prop(p, d, "bands") == Some("5");
            if let Some(bands) = color::bands(ohms, five) {
                let n = bands.len();
                let bw = w * 0.065;
                let (by, bh) = (y + h * 0.115, h * 0.77);
                for (i, c) in bands.iter().enumerate() {
                    let f = if i == n - 1 {
                        0.82
                    } else {
                        0.15 + i as f32 * (0.42 / (n - 2) as f32)
                    };
                    let bx = x + w * f - bw / 2.0;
                    g.rect(bx, by, bw, bh, Rgb::hex(c.rgb()));
                    g.rect_a(bx, by, bw, bh * 0.3, Rgb(255, 255, 255), 0.18);
                }
            }
        }
        Kind::Switch => {
            if let Some((x, y, w, h)) = a.anchor("slot") {
                let lw = w * 0.42;
                let lx = if prop(p, d, "position") == Some("2") {
                    x + w - lw - h * 0.1
                } else {
                    x + h * 0.1
                };
                g.rounded(
                    lx,
                    y + h * 0.1,
                    lw,
                    h * 0.8,
                    h * 0.15,
                    Rgb::hex(0xE9ECEF),
                    1.0,
                );
                for k in 1..4 {
                    let gx = lx + lw * k as f32 / 4.0;
                    g.line(gx, y + h * 0.25, gx, y + h * 0.75, Rgb::hex(0x9AA3AD), 0.05);
                }
            }
        }
        Kind::Capacitor => {
            if let Some((x, y, w, h)) = a.anchor("body") {
                let f = prop_f32(p, d, "farads", 1e-4);
                g.text(
                    x + w * 0.38,
                    y + h * 0.42,
                    0.42,
                    Rgb(255, 255, 255),
                    &farads(f),
                    Align::Center,
                );
            }
        }
        Kind::Supply => {
            if let Some((x, y, w, h)) = a.anchor("display") {
                let v = prop_f32(p, d, "volts", 5.0);
                g.text(
                    x + w / 2.0,
                    y + h * 0.18,
                    h * 0.62,
                    Rgb::hex(0x5CFF7A),
                    &format!("{v:.2}V"),
                    Align::Center,
                );
            }
        }
        Kind::Probe => {
            if let Some((cx, cy)) = a.center("body") {
                let ch = (prop_f32(p, d, "channel", 1.0) as usize).clamp(1, 4);
                g.rounded(cx - 0.75, cy - 0.38, 1.5, 0.76, 0.3, CHANNEL[ch - 1], 1.0);
                g.text(
                    cx,
                    cy - 0.3,
                    0.55,
                    Rgb::hex(0x10141C),
                    &format!("CH{ch}"),
                    Align::Center,
                );
            }
        }
        _ => {}
    }
}

/// An imported part without artwork: a labelled block with its pins.
fn plain(g: &mut Gfx, d: &PartDef) {
    let (w, h) = (d.size.0.max(1.0), d.size.1.max(1.0));
    let body = Rgb::hex(d.color);
    g.rounded(0.0, 0.0, w, h, 0.4, body, 1.0);
    g.rounded_stroke(0.0, 0.0, w, h, 0.4, body.mix(Rgb(0, 0, 0), 0.4), 0.08);
    let short = d.title.split([' ', '/']).next().unwrap_or(&d.title);
    let fg = if body.luma() > 0.5 {
        Rgb(20, 22, 28)
    } else {
        Rgb(240, 242, 246)
    };
    g.text(w / 2.0, h / 2.0 - 0.3, 0.6, fg, short, Align::Center);
    for p in &d.pins {
        g.circle(p.x, p.y, 0.2, Rgb::hex(0xC9A227), 1.0);
        g.circle(p.x, p.y, 0.09, Rgb::hex(0x1A1A1A), 1.0);
    }
}

pub fn farads(f: f32) -> String {
    if f >= 1e-6 {
        format!("{:.0}µF", f * 1e6)
    } else if f >= 1e-9 {
        format!("{:.0}nF", f * 1e9)
    } else {
        format!("{:.0}pF", f * 1e12)
    }
}

/// Live state of a part, over its static art.
pub fn draw_state(g: &mut Gfx, p: &Placed, d: &PartDef, st: &PartState, a: &Art, aa: bool) {
    let white = Rgb(255, 255, 255);
    match d.kind {
        Kind::Led => {
            let Some((x, y, w, h)) = a.anchor("dome") else {
                return;
            };
            let (cx, cy) = (x + w / 2.0, y + h * 0.55);
            if st.burnt {
                g.rounded(x, y, w, h, w / 2.0, Rgb::hex(0x2A1E18), 0.92);
                g.line(
                    cx - 0.25,
                    cy - 0.3,
                    cx + 0.2,
                    cy + 0.25,
                    Rgb::hex(0x0A0A0A),
                    0.08,
                );
                g.line(
                    cx + 0.25,
                    cy - 0.25,
                    cx - 0.1,
                    cy + 0.3,
                    Rgb::hex(0x0A0A0A),
                    0.06,
                );
                if aa {
                    g.glow(cx, y - 0.2, 1.2, Rgb::hex(0x6B6F76), 0.5);
                }
            } else if st.glow[0] > 0.01 {
                let c = led_rgb(prop(p, d, "color").unwrap_or("red"));
                let b = st.glow[0];
                if aa {
                    g.glow(cx, cy, 2.8, c, b);
                }
                g.rounded(x, y, w, h, w / 2.0, c.mix(white, 0.35 * b), 0.55 + 0.45 * b);
                g.circle(cx - w * 0.18, cy - h * 0.1, w * 0.14, white, 0.6 * b);
            }
        }
        Kind::RgbLed => {
            let Some((x, y, w, h)) = a.anchor("dome") else {
                return;
            };
            let c = Rgb(
                (st.glow[0] * 255.0) as u8,
                (st.glow[1] * 255.0) as u8,
                (st.glow[2] * 255.0) as u8,
            );
            let b = st.glow.iter().copied().fold(0.0, f32::max);
            if b > 0.01 {
                if aa {
                    g.glow(x + w / 2.0, y + h * 0.55, 3.2, c, b);
                }
                g.rounded(x, y, w, h, w / 2.0, c.mix(white, 0.3), 0.45 + 0.5 * b);
            }
        }
        Kind::Button if st.pressed => {
            if let (Some((_, _, w, _)), Some((cx, cy))) = (a.anchor("cap"), a.center("cap")) {
                let r = w / 2.0;
                g.circle(cx, cy, r * 1.08, Rgb(0, 0, 0), 0.55);
                g.circle(cx, cy + 0.05, r * 0.86, Rgb::hex(0x0B0C0E), 1.0);
                g.ring(cx, cy, r * 1.12, CHANNEL[0], 0.08);
            }
        }
        Kind::Pot => {
            let (Some((_, _, w, _)), Some((cx, cy))) = (a.anchor("knob"), a.center("knob")) else {
                return;
            };
            let r = w / 2.0;
            let pos = prop_f32(p, d, "position", 0.5).clamp(0.0, 1.0);
            let ang = (-225.0 + 270.0 * pos).to_radians();
            let (dx, dy) = (ang.cos() * r, ang.sin() * r);
            g.line(
                cx + dx * 0.2,
                cy + dy * 0.2,
                cx + dx * 0.85,
                cy + dy * 0.85,
                Rgb::hex(0xE9ECEF),
                0.13,
            );
            g.circle(cx + dx * 0.85, cy + dy * 0.85, 0.08, CHANNEL[1], 1.0);
        }
        Kind::Servo => {
            let Some((cx, cy)) = a.center("shaft") else {
                return;
            };
            let ang = (st.angle - 90.0).to_radians();
            let (dx, dy) = (ang.sin(), -ang.cos());
            let arm = |g: &mut Gfx, back: f32, front: f32, c: Rgb, w: f32| {
                g.line(
                    cx - dx * back,
                    cy - dy * back,
                    cx + dx * front,
                    cy + dy * front,
                    c,
                    w,
                );
            };
            arm(g, 0.9, 2.8, Rgb::hex(0x9AA3AD), 0.62);
            arm(g, 0.85, 2.75, Rgb::hex(0xF4F5F7), 0.5);
            for k in 1..5 {
                let t = 0.5 * k as f32;
                g.circle(cx + dx * t, cy + dy * t, 0.07, Rgb::hex(0x9AA3AD), 1.0);
            }
            g.circle(cx, cy, 0.34, Rgb::hex(0xD6DADF), 1.0);
            g.circle(cx, cy, 0.14, Rgb::hex(0x6B7280), 1.0);
            badge(g, cx, -1.3, &format!("{:.0}°", st.angle));
        }
        Kind::DcMotor => {
            let Some((cx, cy)) = a.center("rotor") else {
                return;
            };
            for k in 0..3 {
                let ang = (st.angle + 120.0 * k as f32).to_radians();
                g.line(
                    cx,
                    cy,
                    cx + 1.25 * ang.cos(),
                    cy + 1.25 * ang.sin(),
                    Rgb::hex(0x4B525B),
                    0.16,
                );
            }
            g.circle(cx, cy, 0.2, Rgb::hex(0xE9ECEF), 1.0);
            badge(g, cx, -1.2, &format!("{:.0} RPM", st.rpm));
        }
        Kind::Stepper => {
            let Some((cx, cy)) = a.center("shaft") else {
                return;
            };
            let ang = st.angle.to_radians();
            let (dx, dy) = (ang.cos() * 0.5, ang.sin() * 0.5);
            g.line(cx - dx, cy - dy, cx + dx, cy + dy, Rgb::hex(0x5B4A1E), 0.18);
            badge(g, cx, -1.0, &format!("{:.1}°", st.angle));
        }
        Kind::Buzzer => {
            if let Some(hz) = st.hz {
                badge(g, 1.0, -1.2, &format!("♪ {hz:.0} Hz"));
            }
        }
        Kind::Lcd1602 => {
            let (Some(lines), Some((x, y, w, h))) = (&st.lcd, a.anchor("screen")) else {
                return;
            };
            g.rect(x, y, w, h, Rgb::hex(0xB9E05A));
            for (row, text) in lines.iter().enumerate() {
                let cy = y + 0.5 + row as f32 * 2.1;
                for (col, ch) in text.chars().take(16).enumerate() {
                    let cx = x + 0.5 + col as f32 * 1.13;
                    g.rect_a(cx, cy, 0.9, 1.6, Rgb::hex(0x6E8F1F), 0.22);
                    if ch != ' ' {
                        g.text(
                            cx + 0.45,
                            cy + 0.12,
                            1.35,
                            Rgb::hex(0x14240A),
                            &ch.to_string(),
                            Align::Center,
                        );
                    }
                }
            }
        }
        Kind::Oled => {
            let (Some(buf), Some((x, y, w, h))) = (&st.oled, a.anchor("screen")) else {
                return;
            };
            let Some(mut pm) = Pixmap::new(128, 64) else {
                return;
            };
            let on = tiny_skia::PremultipliedColorU8::from_rgba(0x7F, 0xDB, 0xFF, 0xFF)
                .unwrap_or(tiny_skia::PremultipliedColorU8::TRANSPARENT);
            let px = pm.pixels_mut();
            for (i, byte) in buf.iter().take(1024).enumerate() {
                let (page, col) = (i / 128, i % 128);
                for bit in 0..8 {
                    if byte >> bit & 1 != 0 {
                        px[(page * 8 + bit) * 128 + col] = on;
                    }
                }
            }
            g.pixmap(
                &pm,
                Transform::from_translate(x, y).pre_scale(w / 128.0, h / 64.0),
                false,
            );
        }
        Kind::NeoPixel => {
            let Some((x, y, w, _)) = a.anchor("ring") else {
                return;
            };
            let (cx, cy, r) = (x + w / 2.0, y + w / 2.0, w / 2.0 * (430.0 / 530.0));
            let n = st.pixels.len().max(1);
            for (i, c) in st.pixels.iter().enumerate() {
                if c.iter().all(|v| *v == 0) {
                    continue;
                }
                let ang = (-90.0 + 360.0 * i as f32 / n as f32).to_radians();
                let (px, py) = (cx + r * ang.cos(), cy + r * ang.sin());
                let rgb = Rgb(c[0], c[1], c[2]);
                if aa {
                    g.glow(px, py, 2.0, rgb, 0.9);
                }
                g.circle(px, py, 0.55, rgb.mix(white, 0.35), 1.0);
            }
        }
        Kind::Resistor if st.hot => {
            if let Some((cx, cy)) = a.center("bands") {
                g.glow(cx, cy, 2.2, Rgb::hex(0xFF5722), 1.0);
            }
        }
        _ => {}
    }
}

/// On-board LEDs of a board (ON, L, TX, RX): lit ones glow in their colour.
pub fn draw_board_leds(g: &mut Gfx, a: &Art, lit: &[(&str, Rgb)], aa: bool) {
    for (id, c) in lit {
        let Some((x, y, w, h)) = a.anchor(id) else {
            continue;
        };
        if aa {
            g.glow(x + w / 2.0, y + h / 2.0, 1.4, *c, 0.95);
        }
        g.rounded(x, y, w, h, h * 0.3, c.mix(Rgb(255, 255, 255), 0.45), 1.0);
    }
}

/// A small rounded label above a part (RPM, angle, frequency).
/// Drawn upright at the part-local point (x, y), however the part is turned.
fn badge(g: &mut Gfx, x: f32, y: f32, text: &str) {
    let xf = g.xf;
    let mut at = [tiny_skia::Point::from_xy(x, y)];
    xf.map_points(&mut at);
    let k = g.xf_scale();
    g.xf = Transform::from_translate(at[0].x, at[0].y).pre_scale(k, k);
    let w = g.text_width(text, 0.8) + 0.8;
    g.rounded(-w / 2.0, -0.1, w, 1.2, 0.4, Rgb::hex(0x111827), 0.88);
    g.text(0.0, 0.1, 0.8, Rgb::hex(0xF9FAFB), text, Align::Center);
    g.xf = xf;
}

/// Palette thumbnail: the part's drawing fitted into `r`.
pub fn thumbnail(g: &mut Gfx, d: &PartDef, r: Rect, cache: &mut ArtCache) {
    let Some(a) = cache.art(d, None) else {
        // an imported part without a drawing: its outline, scaled to fit
        let xf = g.xf;
        let k = (r.2 / d.size.0.max(1.0)).min(r.3 / d.size.1.max(1.0));
        g.xf = Transform::from_translate(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0)
            .pre_scale(k, k)
            .pre_translate(-d.size.0 / 2.0, -d.size.1 / 2.0);
        plain(g, d);
        g.xf = xf;
        return;
    };
    // rendered straight from the SVG at the card's device size and copied
    // 1:1 each frame: sharper than a scaled raster and far cheaper
    let s = g.scale;
    let (pw, ph) = (
        (r.2 * s).round().max(1.0) as u32,
        (r.3 * s).round().max(1.0) as u32,
    );
    if cache.thumbs.len() > 256 {
        cache.thumbs.clear();
    }
    let pix = cache
        .thumbs
        .entry((a.key.clone(), pw, ph))
        .or_insert_with(|| {
            let mut pix = Pixmap::new(pw, ph).expect("non-zero size");
            let b = a.bounds();
            let k = (pw as f32 / b.2).min(ph as f32 / b.3);
            let (ox, oy) = ((pw as f32 - b.2 * k) / 2.0, (ph as f32 - b.3 * k) / 2.0);
            resvg::render(
                &a.tree,
                Transform::from_translate(ox, oy).pre_scale(a.unit.0 * k, a.unit.1 * k),
                &mut pix.as_mut(),
            );
            Rc::new(pix)
        })
        .clone();
    // device-pixel aligned, so nearest sampling is an exact copy
    let (x, y) = ((r.0 * s).round() / s, (r.1 * s).round() / s);
    g.pixmap(
        &pix,
        Transform::from_translate(x, y).pre_scale(1.0 / s, 1.0 / s),
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Fonts;
    use lowlvl_sim_core::part::catalog;
    use std::sync::Arc;

    fn def(id: &str) -> PartDef {
        catalog().into_iter().find(|d| d.id == id).unwrap()
    }

    fn placed(d: &PartDef) -> Placed {
        Placed {
            uid: 1,
            part: d.id.clone(),
            x: 0.0,
            y: 0.0,
            rot: 0,
            flip: false,
            locked: false,
            props: Default::default(),
            ..Default::default()
        }
    }

    #[test]
    fn every_built_in_part_rasterises() {
        let mut cache = ArtCache::default();
        for d in catalog() {
            let a = cache
                .art(&d, None)
                .unwrap_or_else(|| panic!("{} does not parse", d.id));
            let (pix, _) = cache.raster(&a, 8.0).unwrap();
            let drawn = pix.pixels().iter().filter(|p| p.alpha() > 200).count();
            let total = (pix.width() * pix.height()) as usize;
            // thin parts (an LED's leads) leave most of their box empty
            assert!(
                drawn * 20 > total,
                "{}: only {drawn} of {total} pixels drawn",
                d.id
            );
        }
    }

    #[test]
    fn anchors_sit_where_the_overlays_expect() {
        let mut cache = ArtCache::default();
        // the UNO's L LED is an SMD part at (850, 640) mils
        let uno = cache.art(&def("arduino-uno-r3"), None).unwrap();
        let (x, y) = uno.center("led-L").unwrap();
        assert!((x - 8.5).abs() < 0.05 && (y - 6.4).abs() < 0.05, "{x} {y}");
        for id in ["led-ON", "led-TX", "led-RX"] {
            assert!(uno.anchor(id).is_some(), "{id}");
        }
        // overhanging connectors put the drawing's origin left of the footprint
        assert!(uno.bounds().0 < -2.0);
        for (id, anchor) in [
            ("servo-sg90", "shaft"),
            ("potentiometer", "knob"),
            ("pushbutton", "cap"),
            ("led", "dome"),
            ("rgb-led", "dome"),
            ("dc-motor", "rotor"),
            ("stepper-28byj48", "shaft"),
            ("lcd-1602", "screen"),
            ("adafruit-ssd1306", "screen"),
            ("adafruit-neopixel-8", "ring"),
            ("resistor", "bands"),
            ("slide-switch", "slot"),
            ("capacitor", "body"),
            ("dc-supply", "display"),
            ("scope-probe", "body"),
            ("seeed-xiao-esp32c6", "led-L"),
            ("arduino-nano", "led-L"),
            ("arduino-mega-2560", "led-L"),
        ] {
            assert!(
                cache.art(&def(id), None).unwrap().anchor(anchor).is_some(),
                "{id}: {anchor}"
            );
        }
    }

    #[test]
    fn variants_recolour_without_touching_the_shared_art() {
        let mut cache = ArtCache::default();
        let d = def("led");
        let mut p = placed(&d);
        let red = cache.art(&d, Some(&p)).unwrap();
        p.props.insert("color".into(), "blue".into());
        let blue = cache.art(&d, Some(&p)).unwrap();
        assert_ne!(red.key, blue.key);
        let (rp, _) = cache.raster(&red, 20.0).unwrap();
        let (bp, _) = cache.raster(&blue, 20.0).unwrap();
        let (dx, dy, dw, dh) = red.anchor("dome").unwrap();
        let b = red.bounds();
        let at = |pm: &Pixmap| {
            let px = ((dx + dw * 0.7 - b.0) * 20.0) as u32;
            let py = ((dy + dh * 0.5 - b.1) * 20.0) as u32;
            pm.pixel(px, py).unwrap()
        };
        assert!(at(&rp).red() > at(&rp).blue());
        assert!(at(&bp).blue() > at(&bp).red());
    }

    #[test]
    fn rotated_parts_land_on_their_pins() {
        // a resistor turned 90° draws its lead ends where its pins are
        let d = def("resistor");
        let mut p = placed(&d);
        (p.x, p.y, p.rot) = (10.0, 10.0, 1);
        let mut pix = Pixmap::new(400, 400).unwrap();
        pix.fill(tiny_skia::Color::BLACK);
        let mut fonts = Fonts::new();
        let mut cache = ArtCache::default();
        let mut g = Gfx::new(pix.as_mut(), &mut fonts, 1.0, true);
        g.xf = Transform::from_scale(20.0, 20.0).pre_concat(part_transform(&p, &d));
        draw_part(&mut g, &p, &d, &mut cache, true);
        for pin in ["1", "2"] {
            let (wx, wy) = lowlvl_sim_core::project::pin_pos(&p, &d, pin).unwrap();
            let c = pix.pixel((wx * 20.0) as u32, (wy * 20.0) as u32).unwrap();
            assert!(
                c.red() > 120 && c.green() > 120,
                "pin {pin} at ({wx}, {wy}) is not on a lead"
            );
        }
    }

    #[test]
    fn imported_svg_renders_but_never_reads_local_files() {
        let dir = tempfile::tempdir().unwrap();
        // a file the art points at (an SVG, so it would render as vectors)
        let red = dir.path().join("red.svg");
        std::fs::write(
            &red,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##,
        )
        .unwrap();
        let href = red.display().to_string().replace('\\', "/");
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="0.4in" height="0.4in" viewBox="0 0 40 40">
                 <rect x="0" y="0" width="20" height="40" fill="#0000ff"/>
                 <image x="20" y="0" width="20" height="40" xlink:href="{href}"/>
               </svg>"##
        );
        let mut d = def("resistor");
        d.id = "fz-test".into();
        d.size = (4.0, 4.0);
        d.svg = Some(Arc::new(svg));
        let mut cache = ArtCache::default();
        let a = cache.art(&d, None).expect("parsed");
        let bounds = a.bounds();
        assert!((bounds.2 - 4.0).abs() < 1e-3 && (bounds.3 - 4.0).abs() < 1e-3);
        let (pix, b) = cache.raster(&a, 10.0).expect("rendered");
        let at = |x: f32, y: f32| pix.pixel((x * b) as u32, (y * b) as u32).unwrap();
        assert!(
            at(0.5, 2.0).blue() > 200,
            "the drawn part of the art renders"
        );
        assert_eq!(at(3.5, 2.0).alpha(), 0, "the file image must not load");
    }
}
