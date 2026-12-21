// SPDX-License-Identifier: Apache-2.0
//! Braille (U+2800–U+28FF), box drawing (U+2500–U+257F) and block elements
//! (U+2580–U+259F) drawn from the cell size with integer pixel math, instead
//! of font outlines. Lines reach the cell edges exactly, so borders,
//! oscilloscope traces and emblems join without hairline gaps at any size.

/// Coverage mask (`w * h`, 0..=255) for a procedurally drawn character.
pub fn procedural(ch: char, w: usize, h: usize) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    let c = ch as u32;
    let mut m = Mask {
        w,
        h,
        px: vec![0; w * h],
    };
    match c {
        0x2800..=0x28FF => m.braille((c - 0x2800) as u8),
        0x2580..=0x259F => m.block(c),
        0x2500..=0x257F => {
            if !m.boxes(c) {
                return None;
            }
        }
        _ => return None,
    }
    Some(m.px)
}

struct Mask {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

/// Integer split points: `part(n, k, d)` = k/d of n, rounded down.
fn part(n: usize, k: usize, d: usize) -> usize {
    n * k / d
}

impl Mask {
    fn fill(&mut self, x0: usize, y0: usize, x1: usize, y1: usize, a: u8) {
        for y in y0.min(self.h)..y1.min(self.h) {
            for x in x0.min(self.w)..x1.min(self.w) {
                let p = &mut self.px[y * self.w + x];
                *p = (*p).max(a);
            }
        }
    }
    fn plot(&mut self, x: usize, y: usize, a: u8) {
        if x < self.w && y < self.h {
            let p = &mut self.px[y * self.w + x];
            *p = (*p).max(a);
        }
    }

    /// Dots 1-2-3-7 run down the left column, 4-5-6-8 down the right.
    fn braille(&mut self, bits: u8) {
        const DOTS: [(usize, usize); 8] = [
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 1),
            (1, 2),
            (0, 3),
            (1, 3),
        ];
        for (bit, &(col, row)) in DOTS.iter().enumerate() {
            if bits & (1 << bit) == 0 {
                continue;
            }
            let (x0, x1) = (part(self.w, col, 2), part(self.w, col + 1, 2));
            let (y0, y1) = (part(self.h, row, 4), part(self.h, row + 1, 4));
            // Square dots, centred in their sub-cell; never thinner than 1 px.
            let side = ((x1 - x0).min(y1 - y0) * 3 / 4).max(1);
            let cx = x0 + (x1 - x0 - side.min(x1 - x0)) / 2;
            let cy = y0 + (y1 - y0 - side.min(y1 - y0)) / 2;
            self.fill(cx, cy, cx + side, cy + side, 255);
        }
    }

    fn block(&mut self, c: u32) {
        let (w, h) = (self.w, self.h);
        let q = |m: &mut Mask, ul: bool, ur: bool, ll: bool, lr: bool| {
            let (mx, my) = (part(w, 1, 2), part(h, 1, 2));
            if ul {
                m.fill(0, 0, mx, my, 255);
            }
            if ur {
                m.fill(mx, 0, w, my, 255);
            }
            if ll {
                m.fill(0, my, mx, h, 255);
            }
            if lr {
                m.fill(mx, my, w, h, 255);
            }
        };
        match c {
            0x2580 => self.fill(0, 0, w, part(h, 1, 2), 255),
            0x2581..=0x2588 => {
                let k = (c - 0x2580) as usize;
                self.fill(0, part(h, 8 - k, 8), w, h, 255);
            }
            0x2589..=0x258F => {
                let k = (0x2590 - c) as usize;
                self.fill(0, 0, part(w, k, 8), h, 255);
            }
            0x2590 => self.fill(part(w, 1, 2), 0, w, h, 255),
            0x2591 => self.fill(0, 0, w, h, 64),
            0x2592 => self.fill(0, 0, w, h, 128),
            0x2593 => self.fill(0, 0, w, h, 192),
            0x2594 => self.fill(0, 0, w, part(h, 1, 8).max(1), 255),
            0x2595 => self.fill(w - part(w, 1, 8).max(1), 0, w, h, 255),
            0x2596 => q(self, false, false, true, false),
            0x2597 => q(self, false, false, false, true),
            0x2598 => q(self, true, false, false, false),
            0x2599 => q(self, true, false, true, true),
            0x259A => q(self, true, false, false, true),
            0x259B => q(self, true, true, true, false),
            0x259C => q(self, true, true, false, true),
            0x259D => q(self, false, true, false, false),
            0x259E => q(self, false, true, true, false),
            0x259F => q(self, false, true, true, true),
            _ => {}
        }
    }

    fn thickness(&self) -> usize {
        ((self.w + 4) / 9).max(1)
    }

    /// Arms are `(left, up, right, down)`: 0 none, 1 light, 2 heavy, 3 double.
    fn boxes(&mut self, c: u32) -> bool {
        if let Some(arms) = arms(c) {
            self.arms(arms);
            if let Some(n) = dashes(c) {
                self.dash(n, matches!(arms, (_, 0, _, 0)));
            }
            return true;
        }
        match c {
            0x256D..=0x2570 => {
                // ╭ ╮ ╯ ╰: rounded corners
                let (dx, dy): (i32, i32) = match c {
                    0x256D => (1, 1),
                    0x256E => (-1, 1),
                    0x256F => (-1, -1),
                    _ => (1, -1),
                };
                self.round(dx, dy);
                true
            }
            0x2571 => {
                self.line(self.w as f32, 0., 0., self.h as f32);
                true
            }
            0x2572 => {
                self.line(0., 0., self.w as f32, self.h as f32);
                true
            }
            0x2573 => {
                self.line(self.w as f32, 0., 0., self.h as f32);
                self.line(0., 0., self.w as f32, self.h as f32);
                true
            }
            _ => false,
        }
    }

    fn arms(&mut self, (l, u, r, d): (u8, u8, u8, u8)) {
        let (w, h) = (self.w, self.h);
        let t1 = self.thickness();
        let width = |k: u8| if k == 2 { t1 * 2 } else { t1 };
        // Centre stroke positions (top-left of a stroke of thickness t).
        let cx = |t: usize| (w - t.min(w)) / 2;
        let cy = |t: usize| (h - t.min(h)) / 2;
        let gap = t1.max(1);
        // How far horizontal arms reach past the centre to meet vertical ones.
        let vt = width(u.max(d));
        let ht = width(l.max(r));
        let vx = cx(vt);
        let hy = cy(ht);
        let double_v = u == 3 || d == 3;
        let double_h = l == 3 || r == 3;
        let reach_x = if double_v { gap + t1 } else { vt };
        let reach_y = if double_h { gap + t1 } else { ht };
        for (k, from, to) in [
            (l, 0, vx + reach_x),
            (r, vx.saturating_sub(if double_v { gap } else { 0 }), w),
        ] {
            match k {
                0 => {}
                3 => {
                    let y = cy(t1);
                    self.fill(
                        from,
                        y.saturating_sub(gap),
                        to,
                        y.saturating_sub(gap) + t1,
                        255,
                    );
                    self.fill(from, y + gap, to, y + gap + t1, 255);
                }
                _ => {
                    let t = width(k);
                    let y = cy(t);
                    self.fill(from, y, to, y + t, 255);
                }
            }
        }
        for (k, from, to) in [
            (u, 0, hy + reach_y),
            (d, hy.saturating_sub(if double_h { gap } else { 0 }), h),
        ] {
            match k {
                0 => {}
                3 => {
                    let x = cx(t1);
                    self.fill(
                        x.saturating_sub(gap),
                        from,
                        x.saturating_sub(gap) + t1,
                        to,
                        255,
                    );
                    self.fill(x + gap, from, x + gap + t1, to, 255);
                }
                _ => {
                    let t = width(k);
                    let x = cx(t);
                    self.fill(x, from, x + t, to, 255);
                }
            }
        }
    }

    /// Cut `n` gaps into a straight dashed line.
    fn dash(&mut self, n: usize, horizontal: bool) {
        let len = if horizontal { self.w } else { self.h };
        for i in 0..n {
            let start = part(len, 2 * i + 1, 2 * n);
            let end = part(len, 2 * i + 2, 2 * n);
            for p in start..end {
                if horizontal {
                    for y in 0..self.h {
                        self.px[y * self.w + p] = 0;
                    }
                } else {
                    for x in 0..self.w {
                        self.px[p * self.w + x] = 0;
                    }
                }
            }
        }
    }

    /// A quarter circle joining the arms toward `dx` (right +1) and `dy` (down +1).
    fn round(&mut self, dx: i32, dy: i32) {
        let t = self.thickness() as f32;
        let (w, h) = (self.w as f32, self.h as f32);
        let sx = (self.w - self.thickness().min(self.w)) as f32 / 2. + t / 2.;
        let sy = (self.h - self.thickness().min(self.h)) as f32 / 2. + t / 2.;
        let r = (w.min(h) / 2.).max(1.);
        let (ox, oy) = (sx + dx as f32 * r, sy + dy as f32 * r);
        for y in 0..self.h {
            for x in 0..self.w {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let in_x = (px - ox) * dx as f32 <= 0.;
                let in_y = (py - oy) * dy as f32 <= 0.;
                let a = if in_x && in_y {
                    let dist = ((px - ox).powi(2) + (py - oy).powi(2)).sqrt() - r;
                    (t / 2. + 0.5 - dist.abs()).clamp(0., 1.)
                } else if !in_x && in_y && (py - sy).abs() <= t / 2. {
                    // straight horizontal part beyond the arc
                    1.
                } else if in_x && !in_y && (px - sx).abs() <= t / 2. {
                    1.
                } else {
                    0.
                };
                if a > 0. {
                    self.plot(x, y, (a * 255.) as u8);
                }
            }
        }
    }

    /// Anti-aliased diagonal from (x0, y0) to (x1, y1).
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let t = self.thickness() as f32;
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt().max(1e-3);
        for y in 0..self.h {
            for x in 0..self.w {
                let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                let dist = (px * dy - py * dx).abs() / len;
                let a = (t / 2. + 0.5 - dist).clamp(0., 1.);
                if a > 0. {
                    self.plot(x, y, (a * 255.) as u8);
                }
            }
        }
    }
}

/// Dashed lines: number of gaps.
fn dashes(c: u32) -> Option<usize> {
    match c {
        0x2504..=0x2507 => Some(3),
        0x2508..=0x250B => Some(4),
        0x254C..=0x254F => Some(2),
        _ => None,
    }
}

/// `(left, up, right, down)` weights for the straight box-drawing characters.
fn arms(c: u32) -> Option<(u8, u8, u8, u8)> {
    const T: [(u32, [u8; 4]); 128] = {
        let mut t = [(0u32, [0u8; 4]); 128];
        let list: [[u8; 4]; 76] = [
            [1, 0, 1, 0], // ─ 2500
            [2, 0, 2, 0], // ━
            [0, 1, 0, 1], // │
            [0, 2, 0, 2], // ┃
            [1, 0, 1, 0], // ┄ 2504
            [2, 0, 2, 0], // ┅
            [0, 1, 0, 1], // ┆
            [0, 2, 0, 2], // ┇
            [1, 0, 1, 0], // ┈ 2508
            [2, 0, 2, 0], // ┉
            [0, 1, 0, 1], // ┊
            [0, 2, 0, 2], // ┋
            [0, 0, 1, 1], // ┌ 250C
            [0, 0, 2, 1],
            [0, 0, 1, 2],
            [0, 0, 2, 2], // ┏
            [1, 0, 0, 1], // ┐ 2510
            [2, 0, 0, 1],
            [1, 0, 0, 2],
            [2, 0, 0, 2], // ┓
            [0, 1, 1, 0], // └ 2514
            [0, 1, 2, 0],
            [0, 2, 1, 0],
            [0, 2, 2, 0], // ┗
            [1, 1, 0, 0], // ┘ 2518
            [2, 1, 0, 0],
            [1, 2, 0, 0],
            [2, 2, 0, 0], // ┛
            [0, 1, 1, 1], // ├ 251C
            [0, 1, 2, 1],
            [0, 2, 1, 1],
            [0, 1, 1, 2],
            [0, 2, 1, 2], // ┠ 2520
            [0, 2, 2, 1],
            [0, 1, 2, 2],
            [0, 2, 2, 2], // ┣
            [1, 1, 0, 1], // ┤ 2524
            [2, 1, 0, 1],
            [1, 2, 0, 1],
            [1, 1, 0, 2],
            [1, 2, 0, 2], // ┨ 2528
            [2, 2, 0, 1],
            [2, 1, 0, 2],
            [2, 2, 0, 2], // ┫
            [1, 0, 1, 1], // ┬ 252C
            [2, 0, 1, 1],
            [1, 0, 2, 1],
            [2, 0, 2, 1],
            [1, 0, 1, 2], // ┰ 2530
            [2, 0, 1, 2],
            [1, 0, 2, 2],
            [2, 0, 2, 2], // ┳
            [1, 1, 1, 0], // ┴ 2534
            [2, 1, 1, 0],
            [1, 1, 2, 0],
            [2, 1, 2, 0],
            [1, 2, 1, 0], // ┸ 2538
            [2, 2, 1, 0],
            [1, 2, 2, 0],
            [2, 2, 2, 0], // ┻
            [1, 1, 1, 1], // ┼ 253C
            [2, 1, 1, 1],
            [1, 1, 2, 1],
            [2, 1, 2, 1],
            [1, 2, 1, 1], // ╀ 2540
            [1, 1, 1, 2],
            [1, 2, 1, 2],
            [2, 2, 1, 1],
            [1, 2, 2, 1], // ╄ 2544
            [2, 1, 1, 2],
            [1, 1, 2, 2],
            [2, 2, 2, 1],
            [2, 1, 2, 2], // ╈ 2548
            [2, 2, 1, 2],
            [1, 2, 2, 2],
            [2, 2, 2, 2], // ╋ 254B
        ];
        let mut i = 0;
        while i < 76 {
            t[i] = (0x2500 + i as u32, list[i]);
            i += 1;
        }
        let tail: [(u32, [u8; 4]); 49] = [
            (0x254C, [1, 0, 1, 0]),
            (0x254D, [2, 0, 2, 0]),
            (0x254E, [0, 1, 0, 1]),
            (0x254F, [0, 2, 0, 2]),
            (0x2550, [3, 0, 3, 0]),
            (0x2551, [0, 3, 0, 3]),
            (0x2552, [0, 0, 3, 1]),
            (0x2553, [0, 0, 1, 3]),
            (0x2554, [0, 0, 3, 3]),
            (0x2555, [3, 0, 0, 1]),
            (0x2556, [1, 0, 0, 3]),
            (0x2557, [3, 0, 0, 3]),
            (0x2558, [0, 1, 3, 0]),
            (0x2559, [0, 3, 1, 0]),
            (0x255A, [0, 3, 3, 0]),
            (0x255B, [3, 1, 0, 0]),
            (0x255C, [1, 3, 0, 0]),
            (0x255D, [3, 3, 0, 0]),
            (0x255E, [0, 1, 3, 1]),
            (0x255F, [0, 3, 1, 3]),
            (0x2560, [0, 3, 3, 3]),
            (0x2561, [3, 1, 0, 1]),
            (0x2562, [1, 3, 0, 3]),
            (0x2563, [3, 3, 0, 3]),
            (0x2564, [3, 0, 3, 1]),
            (0x2565, [1, 0, 1, 3]),
            (0x2566, [3, 0, 3, 3]),
            (0x2567, [3, 1, 3, 0]),
            (0x2568, [1, 3, 1, 0]),
            (0x2569, [3, 3, 3, 0]),
            (0x256A, [3, 1, 3, 1]),
            (0x256B, [1, 3, 1, 3]),
            (0x256C, [3, 3, 3, 3]),
            (0x2574, [1, 0, 0, 0]),
            (0x2575, [0, 1, 0, 0]),
            (0x2576, [0, 0, 1, 0]),
            (0x2577, [0, 0, 0, 1]),
            (0x2578, [2, 0, 0, 0]),
            (0x2579, [0, 2, 0, 0]),
            (0x257A, [0, 0, 2, 0]),
            (0x257B, [0, 0, 0, 2]),
            (0x257C, [1, 0, 2, 0]),
            (0x257D, [0, 1, 0, 2]),
            (0x257E, [2, 0, 1, 0]),
            (0x257F, [0, 2, 0, 1]),
            (0, [0, 0, 0, 0]),
            (0, [0, 0, 0, 0]),
            (0, [0, 0, 0, 0]),
            (0, [0, 0, 0, 0]),
        ];
        let mut j = 0;
        while j < 49 {
            t[76 + j] = tail[j];
            j += 1;
        }
        t
    };
    T.iter()
        .find(|(cp, _)| *cp == c && c != 0)
        .map(|(_, a)| (a[0], a[1], a[2], a[3]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(m: &[u8], w: usize, x: usize, y: usize) -> u8 {
        m[y * w + x]
    }

    #[test]
    fn braille_dots_land_in_their_sub_cells() {
        let (w, h) = (10, 20);
        let full = procedural('⣿', w, h).unwrap();
        let empty = procedural('\u{2800}', w, h).unwrap();
        assert!(empty.iter().all(|&a| a == 0));
        for (col, row) in [(0, 0), (1, 0), (0, 3), (1, 3)] {
            let (x, y) = (col * 5 + 2, row * 5 + 2);
            assert_eq!(at(&full, w, x, y), 255, "dot {col},{row}");
        }
        // Dot 1 only (top-left); dot 8 only (bottom-right).
        let one = procedural('⠁', w, h).unwrap();
        assert_eq!(at(&one, w, 2, 2), 255);
        assert_eq!(at(&one, w, 7, 17), 0);
        let eight = procedural('⢀', w, h).unwrap();
        assert_eq!(at(&eight, w, 7, 17), 255);
        assert_eq!(at(&eight, w, 2, 2), 0);
        // Same pixel math at every scale: even a 1×1 sub-cell keeps a dot.
        assert!(procedural('⣿', 2, 4).unwrap().iter().all(|&a| a == 255));
    }

    #[test]
    fn box_lines_touch_every_edge_without_gaps() {
        for (w, h) in [(8, 17), (9, 18), (16, 34), (21, 44)] {
            let cross = procedural('┼', w, h).unwrap();
            // Every row has the vertical stroke and every column the horizontal one.
            assert!(
                (0..h).all(|y| (0..w).any(|x| at(&cross, w, x, y) == 255)),
                "{w}x{h}"
            );
            assert!(
                (0..w).all(|x| (0..h).any(|y| at(&cross, w, x, y) == 255)),
                "{w}x{h}"
            );
            // Horizontal strokes of neighbours meet: same rows touch both edges.
            let horiz = procedural('─', w, h).unwrap();
            let rows: Vec<usize> = (0..h).filter(|&y| at(&horiz, w, 0, y) == 255).collect();
            assert!(!rows.is_empty());
            assert!(rows.iter().all(|&y| at(&horiz, w, w - 1, y) == 255));
            assert_eq!(
                rows,
                (0..h)
                    .filter(|&y| at(&cross, w, 0, y) == 255)
                    .collect::<Vec<_>>()
            );
            // Corners join the stroke of a straight line exactly.
            let corner = procedural('┌', w, h).unwrap();
            assert!(rows.iter().all(|&y| at(&corner, w, w - 1, y) == 255));
            assert!((0..w).any(|x| at(&corner, w, x, h - 1) == 255));
            assert!((0..w).all(|x| at(&corner, w, x, 0) == 0), "nothing above ┌");
        }
        let heavy = procedural('━', 16, 34).unwrap();
        let light = procedural('─', 16, 34).unwrap();
        let ink = |m: &[u8]| m.iter().filter(|&&a| a == 255).count();
        assert!(ink(&heavy) > ink(&light));
        assert!(procedural('═', 16, 34).is_some() && procedural('╭', 16, 34).is_some());
        let dashed = procedural('┄', 16, 34).unwrap();
        assert!(ink(&dashed) < ink(&light) && ink(&dashed) > 0);
        assert!(procedural('a', 8, 16).is_none());
    }

    #[test]
    fn blocks_split_on_integer_boundaries() {
        let (w, h) = (9, 19);
        let half = procedural('▀', w, h).unwrap();
        assert_eq!(at(&half, w, 0, 8), 255);
        assert_eq!(at(&half, w, 0, 9), 0);
        let full = procedural('█', w, h).unwrap();
        assert!(full.iter().all(|&a| a == 255));
        let lower = procedural('▄', w, h).unwrap();
        // ▀ and ▄ tile the cell exactly once.
        assert!((0..w * h).all(|i| (half[i] == 255) ^ (lower[i] == 255)));
        let shade = procedural('▒', w, h).unwrap();
        assert!(shade.iter().all(|&a| a == 128));
        let quad = procedural('▚', w, h).unwrap();
        assert_eq!(at(&quad, w, 0, 0), 255);
        assert_eq!(at(&quad, w, w - 1, 0), 0);
        assert_eq!(at(&quad, w, w - 1, h - 1), 255);
    }
}
