// SPDX-License-Identifier: Apache-2.0
//! CPU drawing: tiny-skia shapes plus ab_glyph text with a glyph cache.
//! Everything is drawn in logical pixels and scaled by `Gfx::scale`.

use ab_glyph::{Font, FontRef};
use std::collections::HashMap;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapMut, PremultipliedColorU8, Rect,
    Stroke, Transform,
};

pub const FONT: &[u8] = include_bytes!("../../lowlvl-desktop/assets/fonts/DejaVuSansMono.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
    pub fn mix(self, o: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2))
    }
    pub fn luma(self) -> f32 {
        (0.299 * self.0 as f32 + 0.587 * self.1 as f32 + 0.114 * self.2 as f32) / 255.0
    }
    /// WCAG contrast ratio, 1 to 21.
    pub fn contrast(self, o: Rgb) -> f32 {
        let light = |c: Rgb| {
            let ch = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.0) + 0.7152 * ch(c.1) + 0.0722 * ch(c.2)
        };
        let (a, b) = (light(self), light(o));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    /// This colour as text on `bg`: moved towards black or white until it
    /// reads at 4.5:1.
    pub fn readable_on(self, bg: Rgb) -> Rgb {
        let (black, white) = (Rgb(0, 0, 0), Rgb(255, 255, 255));
        let end = if bg.contrast(white) > bg.contrast(black) {
            white
        } else {
            black
        };
        (0..=10)
            .map(|i| self.mix(end, i as f32 / 10.0))
            .find(|c| c.contrast(bg) >= 4.5)
            .unwrap_or(end)
    }
    fn paint(self, alpha: f32, aa: bool) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color_rgba8(
            self.0,
            self.1,
            self.2,
            (alpha.clamp(0.0, 1.0) * 255.0) as u8,
        );
        p.anti_alias = aa;
        p
    }
}

/// A rasterised glyph: coverage mask and metrics in device pixels.
struct Glyph {
    w: usize,
    h: usize,
    xmin: i32,
    ymin: i32,
    advance: f32,
    mask: Vec<u8>,
}

/// What lives across frames: the glyph cache and recent clip masks (a
/// full-frame mask is megabytes at 2x, too much to rebuild every frame).
/// The parsed font itself is shared and parsed once, so an empty `Fonts`
/// (as left behind by `std::mem::take`) costs nothing.
#[derive(Default)]
pub struct Fonts {
    cache: HashMap<(char, u32), Glyph>,
    masks: Vec<(MaskKey, std::rc::Rc<tiny_skia::Mask>)>,
}

/// A clip rectangle in device pixels plus the frame size.
type MaskKey = (i32, i32, i32, i32, u32, u32);
/// Clip masks kept across frames (the chrome uses a handful).
const MASKS_KEPT: usize = 2;

/// Glyphs are read out of the embedded file as they are needed; parsing all
/// of them up front would hold some 13 MB.
fn font() -> &'static FontRef<'static> {
    static FONT_DATA: std::sync::OnceLock<FontRef<'static>> = std::sync::OnceLock::new();
    FONT_DATA.get_or_init(|| FontRef::try_from_slice(FONT).expect("bundled font is valid"))
}

fn rasterize(c: char, px: f32) -> Glyph {
    let f = font();
    let em = f.units_per_em().unwrap_or(2048.0);
    // ab_glyph scales by line height, we size text by the em
    let scale = ab_glyph::PxScale::from(px * f.height_unscaled() / em);
    let id = f.glyph_id(c);
    let mut g = Glyph {
        w: 0,
        h: 0,
        xmin: 0,
        ymin: 0,
        advance: f.h_advance_unscaled(id) * px / em,
        mask: Vec::new(),
    };
    if let Some(o) = f.outline_glyph(id.with_scale(scale)) {
        let b = o.px_bounds();
        (g.w, g.h) = (b.width() as usize, b.height() as usize);
        (g.xmin, g.ymin) = (b.min.x as i32, -b.max.y as i32);
        g.mask = vec![0; g.w * g.h];
        o.draw(|x, y, v| {
            if let Some(m) = g.mask.get_mut(y as usize * g.w + x as usize) {
                *m = (v.clamp(0.0, 1.0) * 255.0) as u8;
            }
        });
    }
    g
}

impl Fonts {
    pub fn new() -> Self {
        Self::default()
    }

    fn glyph(&mut self, c: char, px: f32) -> &Glyph {
        let key = (c, (px * 4.0) as u32);
        if self.cache.len() > 4096 {
            self.cache.clear();
        }
        self.cache.entry(key).or_insert_with(|| rasterize(c, px))
    }

    /// Width of `s` at `px` device pixels.
    pub fn width(&mut self, s: &str, px: f32) -> f32 {
        s.chars().map(|c| self.glyph(c, px).advance).sum()
    }
}

/// A frame being drawn.
pub struct Gfx<'a> {
    pub pix: PixmapMut<'a>,
    pub fonts: &'a mut Fonts,
    pub scale: f32,
    pub aa: bool,
    /// Clip rectangle in logical pixels (x, y, w, h); set with [`Gfx::set_clip`].
    pub clip: Option<(f32, f32, f32, f32)>,
    clip_mask: Option<std::rc::Rc<tiny_skia::Mask>>,
    /// Extra transform applied before `scale` (world → logical pixels).
    pub xf: Transform,
    /// When set, chrome text that leaves its region is recorded here.
    pub audit: Option<Vec<Overflow>>,
    regions: Vec<(crate::draw_parts::Rect, &'static str)>,
}

/// Text drawn outside (or flush against the right edge of) its region.
#[derive(Debug, Clone, PartialEq)]
pub struct Overflow {
    pub region: &'static str,
    pub text: String,
    /// How far it reaches past the region, logical pixels.
    pub by: f32,
}

pub enum Align {
    Left,
    Center,
    Right,
}

impl<'a> Gfx<'a> {
    fn t(&self) -> Transform {
        self.xf.post_scale(self.scale, self.scale)
    }

    pub fn new(pix: PixmapMut<'a>, fonts: &'a mut Fonts, scale: f32, aa: bool) -> Self {
        Self {
            pix,
            fonts,
            scale,
            aa,
            clip: None,
            clip_mask: None,
            xf: Transform::identity(),
            audit: None,
            regions: Vec::new(),
        }
    }

    /// Text drawn until [`Gfx::pop_region`] must fit inside `r` (checked
    /// only when auditing).
    pub fn push_region(&mut self, r: (f32, f32, f32, f32), name: &'static str) {
        self.regions.push((r, name));
    }

    pub fn pop_region(&mut self) {
        self.regions.pop();
    }

    /// Uniform scale factor of `xf` (for text and hit sizes).
    pub fn xf_scale(&self) -> f32 {
        (self.xf.sx * self.xf.sy - self.xf.kx * self.xf.ky)
            .abs()
            .sqrt()
    }

    /// Map a point through `xf` to logical pixels.
    pub fn map(&self, x: f32, y: f32) -> (f32, f32) {
        let mut p = [tiny_skia::Point::from_xy(x, y)];
        self.xf.map_points(&mut p);
        (p[0].x, p[0].y)
    }

    /// Restrict drawing to a logical rectangle (`None` = whole frame).
    pub fn set_clip(&mut self, clip: Option<(f32, f32, f32, f32)>) {
        self.clip = clip;
        self.clip_mask = None;
    }

    /// The clip as a mask. Text clips by itself, so the mask (one byte per
    /// pixel of the frame) is only made once a shape needs it.
    fn mask(&mut self) -> Option<std::rc::Rc<tiny_skia::Mask>> {
        let (x, y, w, h) = self.clip?;
        if self.clip_mask.is_some() {
            return self.clip_mask.clone();
        }
        let (pw, ph) = (self.pix.width(), self.pix.height());
        let key = (
            (x * self.scale).round() as i32,
            (y * self.scale).round() as i32,
            (w * self.scale).round() as i32,
            (h * self.scale).round() as i32,
            pw,
            ph,
        );
        let masks = &mut self.fonts.masks;
        let m = if let Some(i) = masks.iter().position(|(k, _)| *k == key) {
            // most recent last
            let hit = masks.remove(i);
            let m = hit.1.clone();
            masks.push(hit);
            m
        } else {
            let mut m = tiny_skia::Mask::new(pw, ph)?;
            let r = Rect::from_xywh(key.0 as f32, key.1 as f32, key.2 as f32, key.3 as f32)?;
            m.fill_path(
                &PathBuilder::from_rect(r),
                FillRule::Winding,
                false,
                Transform::identity(),
            );
            let m = std::rc::Rc::new(m);
            if masks.len() >= MASKS_KEPT {
                masks.remove(0);
            }
            masks.push((key, m.clone()));
            m
        };
        self.clip_mask = Some(m.clone());
        Some(m)
    }

    pub fn clear(&mut self, c: Rgb) {
        self.pix
            .fill(tiny_skia::Color::from_rgba8(c.0, c.1, c.2, 255));
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        self.rect_a(x, y, w, h, c, 1.0);
    }

    pub fn rect_a(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        if let Some(r) = Rect::from_xywh(x, y, w.max(0.0), h.max(0.0)) {
            let aa = self.aa && !self.xf.is_identity();
            let mask = self.mask();
            self.pix
                .fill_rect(r, &c.paint(a, aa), self.t(), mask.as_deref());
        }
    }

    #[allow(clippy::too_many_arguments)] // rect, radius, colour, alpha/width
    pub fn rounded(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32) {
        if let Some(p) = rounded_path(x, y, w, h, r) {
            let mask = self.mask();
            self.pix.fill_path(
                &p,
                &c.paint(a, self.aa),
                FillRule::Winding,
                self.t(),
                mask.as_deref(),
            );
        }
    }

    #[allow(clippy::too_many_arguments)] // rect, radius, colour, alpha/width
    pub fn rounded_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, width: f32) {
        if let Some(p) = rounded_path(x, y, w, h, r) {
            let s = Stroke {
                width,
                ..Default::default()
            };
            let mask = self.mask();
            self.pix
                .stroke_path(&p, &c.paint(1.0, self.aa), &s, self.t(), mask.as_deref());
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, a: f32) {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r.max(0.01)) {
            let mask = self.mask();
            self.pix.fill_path(
                &p,
                &c.paint(a, self.aa),
                FillRule::Winding,
                self.t(),
                mask.as_deref(),
            );
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, width: f32) {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r.max(0.01)) {
            let s = Stroke {
                width,
                ..Default::default()
            };
            let mask = self.mask();
            self.pix
                .stroke_path(&p, &c.paint(1.0, self.aa), &s, self.t(), mask.as_deref());
        }
    }

    /// Soft radial glow (LEDs): concentric discs with falling alpha.
    pub fn glow(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, strength: f32) {
        let steps = if self.aa { 6 } else { 2 };
        for i in 0..steps {
            let k = 1.0 - i as f32 / steps as f32;
            self.circle(cx, cy, r * k, c, strength * 0.22 * (1.0 - k * 0.6));
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, width: f32) {
        self.polyline(&[(x0, y0), (x1, y1)], c, width, 1.0);
    }

    pub fn polyline(&mut self, pts: &[(f32, f32)], c: Rgb, width: f32, a: f32) {
        if pts.len() < 2 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0].0, pts[0].1);
        for p in &pts[1..] {
            pb.line_to(p.0, p.1);
        }
        self.stroke(pb, c, width, a);
    }

    /// A polyline with its corners rounded to radius `r` (or less, on
    /// short segments).
    pub fn rounded_polyline(&mut self, pts: &[(f32, f32)], r: f32, c: Rgb, width: f32, a: f32) {
        if pts.len() < 2 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0].0, pts[0].1);
        for i in 1..pts.len() - 1 {
            let (p, q, n) = (pts[i - 1], pts[i], pts[i + 1]);
            let (l1, l2) = (
                ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt(),
                ((n.0 - q.0).powi(2) + (n.1 - q.1).powi(2)).sqrt(),
            );
            let rr = r.min(l1 / 2.0).min(l2 / 2.0);
            if rr < 1e-3 {
                pb.line_to(q.0, q.1);
                continue;
            }
            let (u1, u2) = (
                ((q.0 - p.0) / l1, (q.1 - p.1) / l1),
                ((n.0 - q.0) / l2, (n.1 - q.1) / l2),
            );
            pb.line_to(q.0 - u1.0 * rr, q.1 - u1.1 * rr);
            pb.quad_to(q.0, q.1, q.0 + u2.0 * rr, q.1 + u2.1 * rr);
        }
        let last = pts[pts.len() - 1];
        pb.line_to(last.0, last.1);
        self.stroke(pb, c, width, a);
    }

    fn stroke(&mut self, pb: PathBuilder, c: Rgb, width: f32, a: f32) {
        if let Some(p) = pb.finish() {
            let s = Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            let mask = self.mask();
            self.pix
                .stroke_path(&p, &c.paint(a, self.aa), &s, self.t(), mask.as_deref());
        }
    }

    pub fn polygon(&mut self, pts: &[(f32, f32)], c: Rgb, a: f32) {
        if pts.len() < 3 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0].0, pts[0].1);
        for p in &pts[1..] {
            pb.line_to(p.0, p.1);
        }
        pb.close();
        if let Some(p) = pb.finish() {
            let mask = self.mask();
            self.pix.fill_path(
                &p,
                &c.paint(a, self.aa),
                FillRule::Winding,
                self.t(),
                mask.as_deref(),
            );
        }
    }

    /// Text with its top-left (or anchor per `align`) at `(x, y)`; returns width.
    pub fn text(&mut self, x: f32, y: f32, size: f32, c: Rgb, s: &str, align: Align) -> f32 {
        let (x, y) = self.map(x, y);
        let size = size * self.xf_scale();
        if size * self.scale < 4.0 {
            return 0.0;
        }
        let px = size * self.scale;
        let w = self.fonts.width(s, px);
        let mut pen = x * self.scale
            - match align {
                Align::Left => 0.0,
                Align::Center => w / 2.0,
                Align::Right => w,
            };
        if self.audit.is_some()
            && self.xf.is_identity()
            && let Some(&((rx, ry, rw, rh), region)) = self.regions.last()
        {
            // a positive right padding: text may not touch the right edge
            let (l, r) = (pen / self.scale, (pen + w) / self.scale);
            let by = (rx - l)
                .max(r - (rx + rw - 1.0))
                .max(ry - 1.0 - y)
                .max(y + size - (ry + rh + 1.0));
            if by > 0.0
                && let Some(a) = &mut self.audit
            {
                a.push(Overflow {
                    region,
                    text: s.to_string(),
                    by,
                });
            }
        }
        let baseline = y * self.scale + px * 0.8;
        let (pw, ph) = (self.pix.width() as i32, self.pix.height() as i32);
        let clip = self.clip.map(|(cx, cy, cw, ch)| {
            (
                (cx * self.scale) as i32,
                (cy * self.scale) as i32,
                ((cx + cw) * self.scale) as i32,
                ((cy + ch) * self.scale) as i32,
            )
        });
        let (x0c, y0c, x1c, y1c) = clip.unwrap_or((0, 0, pw, ph));
        for ch in s.chars() {
            let g = self.fonts.glyph(ch, px);
            let gx = pen.round() as i32 + g.xmin;
            let gy = baseline.round() as i32 - g.h as i32 - g.ymin;
            let pixels = self.pix.pixels_mut();
            for row in 0..g.h {
                let y = gy + row as i32;
                if y < y0c.max(0) || y >= y1c.min(ph) {
                    continue;
                }
                for col in 0..g.w {
                    let x = gx + col as i32;
                    if x < x0c.max(0) || x >= x1c.min(pw) {
                        continue;
                    }
                    let cov = g.mask[row * g.w + col] as u32;
                    if cov == 0 {
                        continue;
                    }
                    let i = (y * pw + x) as usize;
                    let d = pixels[i];
                    let blend = |src: u8, dst: u8| {
                        ((src as u32 * cov + dst as u32 * (255 - cov)) / 255) as u8
                    };
                    if let Some(p) = PremultipliedColorU8::from_rgba(
                        blend(c.0, d.red()),
                        blend(c.1, d.green()),
                        blend(c.2, d.blue()),
                        255,
                    ) {
                        pixels[i] = p;
                    }
                }
            }
            pen += g.advance;
        }
        w / self.scale
    }

    /// Break `text` into lines no wider than `max_px` logical pixels at
    /// `size`, measured with the real glyph advances; words longer than a
    /// line are split. Newlines start new paragraphs.
    pub fn wrap_text_to_px(&mut self, text: &str, size: f32, max_px: f32) -> Vec<String> {
        let mut out = Vec::new();
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ').filter(|w| !w.is_empty()) {
                let candidate = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if self.text_width(&candidate, size) <= max_px {
                    line = candidate;
                    continue;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                // a word wider than the line goes character by character
                for ch in word.chars() {
                    let mut next = line.clone();
                    next.push(ch);
                    if !line.is_empty() && self.text_width(&next, size) > max_px {
                        out.push(std::mem::replace(&mut line, ch.to_string()));
                    } else {
                        line = next;
                    }
                }
            }
            out.push(line);
        }
        out
    }

    /// `s` shortened with an ellipsis to fit `max_px`.
    pub fn fit(&mut self, s: &str, size: f32, max_px: f32) -> String {
        if self.text_width(s, size) <= max_px {
            return s.to_string();
        }
        let mut t: String = s.to_string();
        while !t.is_empty() && self.text_width(&format!("{t}…"), size) > max_px {
            t.pop();
        }
        if t.is_empty() {
            String::new()
        } else {
            format!("{}…", t.trim_end())
        }
    }

    pub fn text_width(&mut self, s: &str, size: f32) -> f32 {
        let k = self.xf_scale();
        self.fonts.width(s, size * k * self.scale) / self.scale / k.max(1e-6)
    }

    /// Text clipped to `max_w` with an ellipsis.
    pub fn text_fit(&mut self, x: f32, y: f32, size: f32, c: Rgb, s: &str, max_w: f32) {
        let t = self.fit(s, size, max_w);
        self.text(x, y, size, c, &t, Align::Left);
    }

    /// Draw a raster through `xf` and `local` (raster pixels → `xf`'s
    /// input space), blending its alpha; `smooth` filters bilinearly.
    pub fn pixmap(&mut self, img: &Pixmap, local: Transform, smooth: bool) {
        let paint = tiny_skia::PixmapPaint {
            quality: if smooth {
                tiny_skia::FilterQuality::Bilinear
            } else {
                tiny_skia::FilterQuality::Nearest
            },
            ..Default::default()
        };
        let mask = self.mask();
        self.pix.draw_pixmap(
            0,
            0,
            img.as_ref(),
            &paint,
            self.t().pre_concat(local),
            mask.as_deref(),
        );
    }

    /// Copy an opaque pixmap (already at device scale) to logical `(x, y)`.
    /// Without a clip this is a plain row copy that ignores alpha, far
    /// cheaper than the raster pipeline for the full-screen cached layer.
    pub fn blit(&mut self, img: &Pixmap, x: f32, y: f32) {
        let (dx, dy) = ((x * self.scale) as i64, (y * self.scale) as i64);
        if self.clip.is_none() && dx >= 0 && dy >= 0 {
            let (dx, dy) = (dx as usize, dy as usize);
            let (dw, dh) = (self.pix.width() as usize, self.pix.height() as usize);
            let sw = img.width() as usize;
            let w = sw.min(dw.saturating_sub(dx)) * 4;
            let rows = (img.height() as usize).min(dh.saturating_sub(dy));
            let src = img.data();
            let dst = self.pix.data_mut();
            for row in 0..rows {
                let s = row * sw * 4;
                let d = ((dy + row) * dw + dx) * 4;
                dst[d..d + w].copy_from_slice(&src[s..s + w]);
            }
            return;
        }
        let mask = self.mask();
        self.pix.draw_pixmap(
            (x * self.scale) as i32,
            (y * self.scale) as i32,
            img.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            mask.as_deref(),
        );
    }
}

/// Turn a frame drawn as RGBA bytes into softbuffer's `0RGB` words in place.
pub fn to_softbuffer(px: &mut [u32]) {
    for p in px {
        let [r, g, b, _] = p.to_ne_bytes();
        *p = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
    }
}

pub fn rounded_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Copy a pixmap into a softbuffer frame (0RGB), optionally upscaled by an
/// integer factor (legacy mode renders at 1× and doubles on HiDPI screens).
pub fn present(src: &Pixmap, dst: &mut [u32], dst_w: usize, dst_h: usize, factor: usize) {
    let sw = src.width() as usize;
    let sh = src.height() as usize;
    let px = src.pixels();
    let f = factor.max(1);
    if f == 1 && sw == dst_w && sh >= dst_h {
        for (o, p) in dst[..dst_w * dst_h].iter_mut().zip(px) {
            *o = (p.red() as u32) << 16 | (p.green() as u32) << 8 | p.blue() as u32;
        }
        return;
    }
    for y in 0..dst_h {
        let sy = (y / f).min(sh.saturating_sub(1));
        let row = &px[sy * sw..sy * sw + sw];
        let out = &mut dst[y * dst_w..y * dst_w + dst_w];
        for (x, o) in out.iter_mut().enumerate() {
            let p = row[(x / f).min(sw - 1)];
            *o = (p.red() as u32) << 16 | (p.green() as u32) << 8 | p.blue() as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_colours_read_on_every_grey() {
        for v in 0..=255u8 {
            let bg = Rgb(v, v, v);
            for c in [0xF87171, 0xFBBF24, 0x38BDF8, 0x188038, 0x7B88A1] {
                assert!(Rgb::hex(c).readable_on(bg).contrast(bg) >= 4.5, "{v}");
            }
        }
        // a colour that already reads is left alone
        let c = Rgb::hex(0x4ADE80);
        assert_eq!(c.readable_on(Rgb::hex(0x0C0E14)), c);
    }

    #[test]
    fn draws_text_and_shapes() {
        let mut pix = Pixmap::new(200, 60).unwrap();
        let mut fonts = Fonts::new();
        let mut g = Gfx::new(pix.as_mut(), &mut fonts, 1.0, true);
        g.clear(Rgb(0, 0, 0));
        let w = g.text(4.0, 4.0, 14.0, Rgb(255, 255, 255), "lowlvl", Align::Left);
        assert!(w > 30.0 && w < 70.0, "{w}");
        g.rounded(100.0, 10.0, 40.0, 20.0, 6.0, Rgb(0, 200, 120), 1.0);
        g.rounded_polyline(
            &[(10.0, 50.0), (100.0, 50.0), (190.0, 30.0)],
            8.0,
            Rgb(255, 0, 0),
            3.0,
            1.0,
        );
        let lit = pix
            .pixels()
            .iter()
            .filter(|p| p.red() > 128 && p.green() > 128)
            .count();
        assert!(lit > 20, "text pixels: {lit}");
        // an opaque image lands exactly where drawn, clipped to the target
        let mut img = Pixmap::new(30, 30).unwrap();
        img.fill(tiny_skia::Color::from_rgba8(0, 0, 255, 255));
        let mut g = Gfx::new(pix.as_mut(), &mut fonts, 1.0, true);
        g.blit(&img, 185.0, 50.0);
        let at = |x: u32, y: u32| pix.pixel(x, y).unwrap();
        assert_eq!((at(190, 55).blue(), at(190, 55).red()), (255, 0));
        assert_ne!(at(184, 55).blue(), 255);
        // a transformed raster blends its alpha instead of overwriting
        let mut dot = Pixmap::new(4, 4).unwrap();
        dot.fill(tiny_skia::Color::from_rgba8(255, 255, 255, 0));
        let mut g = Gfx::new(pix.as_mut(), &mut fonts, 1.0, true);
        g.xf = Transform::from_translate(185.0, 50.0);
        g.pixmap(&dot, Transform::from_scale(5.0, 5.0), true);
        assert_eq!(pix.pixel(190, 55).unwrap().blue(), 255);
        let mut same: Vec<u32> = bytemuck::pod_collect_to_vec(pix.data());
        to_softbuffer(&mut same);
        assert_eq!(same[15 * 200 + 110], 0x00C878);
        let mut out = vec![0u32; 400 * 120];
        present(&pix, &mut out, 400, 120, 2);
        assert_eq!(out[(2 * 15) * 400 + 2 * 110], 0x00C878);
    }
}
