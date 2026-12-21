// SPDX-License-Identifier: Apache-2.0
//! CPU renderer: Ratatui cells → 0RGB pixels.
//!
//! Each frame is compared with the previous one cell by cell; only cells
//! whose symbol, colours or style changed are repainted, and the damaged
//! rectangles are returned so the window presents just those. Glyphs come
//! from the bundled DejaVu Sans Mono via `fontdue` (one face; bold is a
//! one-pixel horizontal dilation, which keeps memory to a single parsed font;
//! ASCII pre-rasterised in a
//! flat table, other characters in a bounded 512-entry LRU); Braille, box
//! drawing and blocks are drawn procedurally (see [`crate::glyphs`]).
//! Blending is integer-only: `(fg * a + bg * (256 - a)) >> 8`.

use crate::colors::{DEFAULT_BG, DEFAULT_FG, rgb};
use ratatui::buffer::Buffer;
use ratatui::style::Modifier;
use std::collections::HashMap;

pub const REGULAR: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono.ttf");
const LRU: usize = 512;

/// A coverage mask placed relative to the cell's top-left corner.
#[derive(Debug, Clone)]
pub struct Glyph {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub cov: Vec<u8>,
}

pub struct Font {
    regular: fontdue::Font,
    pub px: f32,
    pub cell_w: usize,
    pub cell_h: usize,
    baseline: i32,
    ascii: Vec<Option<Glyph>>,
    misc: HashMap<(char, bool), (Glyph, u64)>,
    clock: u64,
}

impl Font {
    pub fn new(px: f32) -> Self {
        let settings = fontdue::FontSettings {
            scale: px.max(6.),
            ..Default::default()
        };
        let regular = fontdue::Font::from_bytes(REGULAR, settings).expect("bundled font");
        let px = px.max(6.);
        let advance = regular.metrics('M', px).advance_width;
        let line = regular
            .horizontal_line_metrics(px)
            .map_or((px * 0.8, px * -0.2, 0.), |l| {
                (l.ascent, l.descent, l.line_gap)
            });
        let cell_w = advance.round().max(1.) as usize;
        let cell_h = (line.0 - line.1 + line.2).round().max(2.) as usize;
        let baseline = (line.0 + line.2 / 2.).round() as i32;
        let mut f = Self {
            regular,
            px,
            cell_w,
            cell_h,
            baseline,
            ascii: Vec::new(),
            misc: HashMap::new(),
            clock: 0,
        };
        // ASCII in a flat table: O(1) for almost every cell of an IDE.
        f.ascii = (0..190)
            .map(|i| {
                let ch = char::from(0x20 + (i / 2) as u8);
                Some(f.rasterize(ch, i % 2 == 1))
            })
            .collect();
        f
    }

    fn rasterize(&self, ch: char, bold: bool) -> Glyph {
        if let Some(cov) = crate::glyphs::procedural(ch, self.cell_w, self.cell_h) {
            return Glyph {
                x: 0,
                y: 0,
                w: self.cell_w,
                h: self.cell_h,
                cov,
            };
        }
        if self.regular.lookup_glyph_index(ch) == 0 && ch != ' ' {
            return self.missing();
        }
        let (m, mut cov) = self.regular.rasterize(ch, self.px);
        let mut w = m.width;
        if bold && w > 0 {
            // Synthetic bold: widen every stroke by one pixel to the right.
            let h = m.height;
            let mut out = vec![0u8; (w + 1) * h];
            for y in 0..h {
                for x in 0..=w {
                    let here = if x < w { cov[y * w + x] } else { 0 };
                    let left = if x > 0 { cov[y * w + x - 1] } else { 0 };
                    out[y * (w + 1) + x] = here.max(left);
                }
            }
            cov = out;
            w += 1;
        }
        Glyph {
            x: m.xmin,
            y: self.baseline - (m.ymin + m.height as i32),
            w,
            h: m.height,
            cov,
        }
    }

    /// A hollow box for characters the font does not have.
    fn missing(&self) -> Glyph {
        let (w, h) = (self.cell_w, self.cell_h);
        let mut cov = vec![0; w * h];
        let (x0, y0, x1, y1) = (1, h / 5, w.saturating_sub(2), h - h / 5);
        for y in y0..y1 {
            for x in x0..=x1 {
                if y == y0 || y + 1 == y1 || x == x0 || x == x1 {
                    cov[y * w + x] = 160;
                }
            }
        }
        Glyph {
            x: 0,
            y: 0,
            w,
            h,
            cov,
        }
    }

    pub fn glyph(&mut self, ch: char, bold: bool) -> &Glyph {
        let c = ch as u32;
        if (0x20..0x7F).contains(&c) {
            let i = (c as usize - 0x20) * 2 + usize::from(bold);
            return self.ascii[i].as_ref().expect("pre-rasterised");
        }
        self.clock += 1;
        let now = self.clock;
        if !self.misc.contains_key(&(ch, bold)) {
            if self.misc.len() >= LRU {
                // Evict the least recently used entry.
                if let Some(old) = self
                    .misc
                    .iter()
                    .min_by_key(|(_, (_, t))| *t)
                    .map(|(k, _)| *k)
                {
                    self.misc.remove(&old);
                }
            }
            let g = self.rasterize(ch, bold);
            self.misc.insert((ch, bold), (g, now));
        }
        let e = self.misc.get_mut(&(ch, bold)).expect("inserted");
        e.1 = now;
        &e.0
    }

    pub fn cached(&self) -> usize {
        self.misc.len()
    }
}

/// A 0RGB framebuffer.
#[derive(Debug, Clone, Default)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![DEFAULT_BG; width * height],
        }
    }
    pub fn get(&self, x: usize, y: usize) -> u32 {
        self.pixels[y * self.width + x]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Painted {
    symbol: String,
    fg: u32,
    bg: u32,
    style: u16,
    cursor: bool,
}

/// A damaged pixel rectangle `(x, y, w, h)`.
pub type Damage = (usize, usize, usize, usize);

#[inline]
fn blend(fg: u32, bg: u32, a: u8) -> u32 {
    // 0..=255 → 0..=256 so full coverage is exactly the foreground.
    let a = a as u32 + (a as u32 >> 7);
    let ch = |s: u32| {
        let f = (fg >> s) & 0xFF;
        let b = (bg >> s) & 0xFF;
        ((f * a + b * (256 - a)) >> 8) << s
    };
    ch(16) | ch(8) | ch(0)
}

pub struct Renderer {
    pub font: Font,
    prev: Vec<Painted>,
    cols: usize,
    rows: usize,
    /// Cells repainted by the last [`Renderer::paint`] (for tests and stats).
    pub repainted: usize,
}

impl Renderer {
    pub fn new(px: f32) -> Self {
        Self {
            font: Font::new(px),
            prev: Vec::new(),
            cols: 0,
            rows: 0,
            repainted: 0,
        }
    }
    pub fn cell(&self) -> (usize, usize) {
        (self.font.cell_w, self.font.cell_h)
    }
    /// Grid that fits a window of `w × h` pixels.
    pub fn grid(&self, w: usize, h: usize) -> (u16, u16) {
        (
            (w / self.font.cell_w).clamp(1, u16::MAX as usize) as u16,
            (h / self.font.cell_h).clamp(1, u16::MAX as usize) as u16,
        )
    }
    /// Forget what is on screen: the next paint redraws every cell.
    pub fn invalidate(&mut self) {
        self.prev.clear();
    }

    /// Paint what changed since the last call. Returns damaged rectangles.
    pub fn paint(
        &mut self,
        buf: &Buffer,
        cursor: Option<(u16, u16)>,
        canvas: &mut Canvas,
    ) -> Vec<Damage> {
        let (cw, ch) = self.cell();
        let (cols, rows) = (buf.area.width as usize, buf.area.height as usize);
        let mut damage = Vec::new();
        if self.prev.len() != cols * rows || self.cols != cols || self.rows != rows {
            self.prev = vec![
                Painted {
                    symbol: "\u{0}".into(),
                    ..Default::default()
                };
                cols * rows
            ];
            self.cols = cols;
            self.rows = rows;
            canvas.pixels.fill(DEFAULT_BG);
            damage.push((0, 0, canvas.width, canvas.height));
        }
        self.repainted = 0;
        for y in 0..rows {
            let mut span: Option<(usize, usize)> = None;
            for x in 0..cols {
                let cell = &buf[(x as u16, y as u16)];
                let reversed = cell.modifier.contains(Modifier::REVERSED);
                let mut fg = rgb(cell.fg, DEFAULT_FG);
                let mut bg = rgb(cell.bg, DEFAULT_BG);
                if reversed {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if cell.modifier.contains(Modifier::DIM) {
                    fg = blend(fg, bg, 140);
                }
                let at_cursor = cursor == Some((x as u16, y as u16));
                let now = Painted {
                    symbol: cell.symbol().to_string(),
                    fg,
                    bg,
                    style: cell.modifier.bits(),
                    cursor: at_cursor,
                };
                let i = y * cols + x;
                if self.prev[i] == now {
                    if let Some(s) = span.take() {
                        damage.push((s.0 * cw, y * ch, (s.1 - s.0) * cw, ch));
                    }
                    continue;
                }
                self.draw_cell(canvas, x, y, &now, cell.modifier);
                self.prev[i] = now;
                self.repainted += 1;
                span = Some(span.map_or((x, x + 1), |(a, _)| (a, x + 1)));
            }
            if let Some(s) = span {
                let right = if s.1 == cols { canvas.width } else { s.1 * cw };
                let bottom = if y + 1 == rows {
                    canvas.height
                } else {
                    (y + 1) * ch
                };
                let (x0, y0) = (s.0 * cw, y * ch);
                if x0 < canvas.width && y0 < canvas.height {
                    damage.push((
                        x0,
                        y0,
                        right.min(canvas.width) - x0,
                        bottom.min(canvas.height) - y0,
                    ));
                }
            }
        }
        damage
    }

    fn draw_cell(&mut self, canvas: &mut Canvas, cx: usize, cy: usize, p: &Painted, m: Modifier) {
        let (cw, ch) = self.cell();
        let (x0, y0) = (cx * cw, cy * ch);
        if x0 >= canvas.width || y0 >= canvas.height {
            return;
        }
        // The window is rarely a whole number of cells: edge cells also
        // paint the leftover strip with their background, so no seam shows.
        let (cols, rows) = (self.cols, self.rows);
        let right = if cx + 1 == cols {
            canvas.width
        } else {
            x0 + cw
        };
        let bottom = if cy + 1 == rows {
            canvas.height
        } else {
            y0 + ch
        };
        for y in y0..bottom.min(canvas.height) {
            canvas.pixels[y * canvas.width + x0..y * canvas.width + right.min(canvas.width)]
                .fill(p.bg);
        }
        let (fg, bg) = if p.cursor { (p.bg, p.fg) } else { (p.fg, p.bg) };
        let w = cw.min(canvas.width - x0);
        let h = ch.min(canvas.height - y0);
        for y in y0..y0 + h {
            canvas.pixels[y * canvas.width + x0..y * canvas.width + x0 + w].fill(bg);
        }
        if m.contains(Modifier::HIDDEN) {
            return;
        }
        let mut chars = p.symbol.chars();
        let Some(c) = chars.next() else { return };
        if c != ' ' {
            // Wide characters may use two cells; everything is clipped there.
            let span = unicode_width::UnicodeWidthStr::width(p.symbol.as_str()).clamp(1, 2);
            let clip_w = (cw * span).min(canvas.width - x0);
            let g = self.font.glyph(c, m.contains(Modifier::BOLD)).clone();
            for gy in 0..g.h {
                let py = y0 as i32 + g.y + gy as i32;
                if py < y0 as i32 || py >= (y0 + h) as i32 {
                    continue;
                }
                for gx in 0..g.w {
                    let a = g.cov[gy * g.w + gx];
                    if a == 0 {
                        continue;
                    }
                    let px = x0 as i32 + g.x + gx as i32;
                    if px < x0 as i32 || px >= (x0 + clip_w) as i32 {
                        continue;
                    }
                    let i = py as usize * canvas.width + px as usize;
                    canvas.pixels[i] = blend(fg, canvas.pixels[i], a);
                }
            }
        }
        let line = |canvas: &mut Canvas, y: usize| {
            if y < y0 + h {
                canvas.pixels[y * canvas.width + x0..y * canvas.width + x0 + w].fill(fg);
            }
        };
        if m.contains(Modifier::UNDERLINED) {
            line(canvas, y0 + h.saturating_sub((ch / 10).max(1) + 1));
        }
        if m.contains(Modifier::CROSSED_OUT) {
            line(canvas, y0 + h / 2);
        }
    }
}

/// Render a whole buffer into a new canvas (screenshots and tests).
pub fn render_buffer(buf: &Buffer, px: f32) -> Canvas {
    let mut r = Renderer::new(px);
    let (cw, ch) = r.cell();
    let mut canvas = Canvas::new(buf.area.width as usize * cw, buf.area.height as usize * ch);
    r.paint(buf, None, &mut canvas);
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::style::{Color, Style};

    #[test]
    fn blend_is_exact_at_the_ends() {
        assert_eq!(blend(0xFFFFFF, 0x000000, 255), 0xFFFFFF);
        assert_eq!(blend(0xFFFFFF, 0x000000, 0), 0x000000);
        assert_eq!(blend(0x204060, 0x204060, 77), 0x204060);
        let mid = blend(0xFF0000, 0x0000FF, 128);
        assert_eq!((mid >> 16) & 0xFF, 128);
        assert_eq!(mid & 0xFF, 126);
    }

    #[test]
    fn only_changed_cells_are_repainted() {
        let mut r = Renderer::new(16.);
        let (cw, ch) = r.cell();
        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);
        buf.set_string(
            0,
            0,
            "lowlvl ⣿─│",
            Style::default().fg(Color::Rgb(0, 200, 120)),
        );
        let mut c = Canvas::new(20 * cw, 5 * ch);
        let first = r.paint(&buf, None, &mut c);
        assert_eq!(first[0], (0, 0, c.width, c.height), "first frame is full");
        assert_eq!(r.repainted, 100);
        // Identical frame: nothing to do, nothing to present.
        assert!(r.paint(&buf, None, &mut c).is_empty());
        assert_eq!(r.repainted, 0);
        // One cell changes: one cell-sized rectangle.
        buf.set_string(3, 2, "x", Style::default());
        let d = r.paint(&buf, None, &mut c);
        assert_eq!(d, vec![(3 * cw, 2 * ch, cw, ch)]);
        assert_eq!(r.repainted, 1);
        // The cursor moving repaints the cell it leaves and the one it enters.
        r.paint(&buf, Some((5, 4)), &mut c);
        assert_eq!(r.repainted, 1);
        r.paint(&buf, Some((6, 4)), &mut c);
        assert_eq!(r.repainted, 2);
        // Glyph pixels use the cell's colours.
        let green = (0..ch)
            .flat_map(|y| (0..cw).map(move |x| (x, y)))
            .any(|(x, y)| c.get(x, y) == 0x00C878);
        assert!(green, "the 'l' is drawn in its foreground colour");
        // Box drawing reaches both cell edges in the same rows (no gaps).
        let bx = 8 * cw;
        let row = (0..ch)
            .find(|&y| c.get(bx, y) == 0x00C878)
            .expect("─ drawn");
        assert_eq!(c.get(bx + cw - 1, row), 0x00C878);
    }

    #[test]
    fn ascii_is_preloaded_and_the_lru_is_bounded() {
        let mut f = Font::new(14.);
        assert!(f.cell_w >= 6 && f.cell_h > f.cell_w);
        assert!(f.glyph('A', false).w > 0);
        assert_eq!(f.cached(), 0, "ASCII never touches the LRU");
        for c in (0x4E00u32..0x4E00 + 700).filter_map(char::from_u32) {
            f.glyph(c, false);
        }
        assert_eq!(f.cached(), LRU);
        assert!(f.glyph('★', true).w > 0);
        let thin = f
            .glyph('l', false)
            .cov
            .iter()
            .map(|&a| a as u32)
            .sum::<u32>();
        let bold = f
            .glyph('l', true)
            .cov
            .iter()
            .map(|&a| a as u32)
            .sum::<u32>();
        assert!(bold > thin, "bold strokes are wider");
        assert!(f.glyph('⣿', false).cov.contains(&255));
    }
}
