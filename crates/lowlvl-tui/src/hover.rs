// SPDX-License-Identifier: Apache-2.0
//! Mouse hover: which clickable thing the pointer is over.
//!
//! While a frame renders, every clickable control registers its rectangle
//! ([`button`], [`rows`]) and every popup registers itself as a layer
//! ([`modal`]). After the frame, [`HitMap::at`] answers "what is under
//! (col, row)" with modal z-order: only the topmost popup is live, so nothing
//! behind a popup ever lights up. The app redraws only when that answer
//! changes, so moving the mouse over the same control costs no frame at all.
//! Keyboard selection is untouched: hover is a separate, lighter tint.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier};
use ratatui::widgets::Clear;
use std::cell::RefCell;

/// What a hit is, which decides its tint and the desktop pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A button, tab, chip or card: tint plus underline, hand pointer.
    Button,
    /// One row of a list: tint only, hand pointer.
    Row,
}

/// One clickable rectangle and the popup layer it was drawn on (0 = workspace).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub rect: Rect,
    pub kind: Kind,
    pub layer: u16,
}

/// Every clickable area of the last frame, in paint order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HitMap {
    /// Popup areas, bottom to top.
    pub layers: Vec<Rect>,
    pub hits: Vec<Hit>,
    /// Lists registered with [`rows`]; split into rows once the frame is drawn.
    lists: Vec<Hit>,
    /// A strip that stays live under popups (the workspace tabs while the
    /// Library & Package Manager or Preferences is open).
    pub pinned: Option<Rect>,
}

thread_local! {
    static FRAME: RefCell<Option<HitMap>> = const { RefCell::new(None) };
}

/// Start collecting a frame's hits (the render thread only).
pub fn begin() {
    FRAME.with(|f| *f.borrow_mut() = Some(HitMap::default()));
}

/// Stop collecting and return what the frame registered.
pub fn finish() -> HitMap {
    FRAME.with(|f| f.borrow_mut().take().unwrap_or_default())
}

fn with(f: impl FnOnce(&mut HitMap)) {
    FRAME.with(|cell| {
        if let Some(map) = cell.borrow_mut().as_mut() {
            f(map);
        }
    });
}

/// Clear a popup's area and make it the live layer.
pub fn modal(f: &mut Frame, area: Rect) {
    f.render_widget(Clear, area);
    with(|m| m.layers.push(area));
}

/// A clickable button, tab, chip or card.
pub fn button(rect: Rect) {
    add(rect, Kind::Button);
}

/// One list entry that spans several rows (tint only, no underline).
pub fn item(rect: Rect) {
    add(rect, Kind::Row);
}

/// A list: each non-blank row of `rect` is clickable.
pub fn rows(rect: Rect) {
    if rect.area() > 0 {
        with(|m| {
            let layer = m.layers.len() as u16;
            m.lists.push(Hit {
                rect,
                kind: Kind::Row,
                layer,
            });
        });
    }
}

fn add(rect: Rect, kind: Kind) {
    if rect.area() > 0 {
        with(|m| {
            let layer = m.layers.len() as u16;
            m.hits.push(Hit { rect, kind, layer });
        });
    }
}

impl HitMap {
    /// Finish a frame against what it drew: split lists into their non-blank
    /// rows, and find the `[Key] Label` buttons of the topmost popup.
    pub fn settle(&mut self, buf: &Buffer) {
        let mut rows = Vec::new();
        for list in std::mem::take(&mut self.lists) {
            let r = list.rect.intersection(buf.area);
            for y in r.top()..r.bottom() {
                let row = Rect::new(r.x, y, r.width, 1);
                if !blank(buf, row) {
                    rows.push(Hit { rect: row, ..list });
                }
            }
        }
        // Rows first: a button drawn inside a row wins.
        self.hits.splice(0..0, rows);
        if let Some(&top) = self.layers.last() {
            let layer = self.layers.len() as u16;
            let inner = top.intersection(buf.area);
            for y in inner.top()..inner.bottom() {
                for (x0, x1) in bracket_buttons(buf, y, inner.left(), inner.right()) {
                    self.hits.push(Hit {
                        rect: Rect::new(x0, y, x1 - x0, 1),
                        kind: Kind::Button,
                        layer,
                    });
                }
            }
        }
    }

    /// The live layer at `p`: the topmost popup if `p` is on it, the workspace
    /// when no popup is open, nothing when `p` is behind a popup.
    fn live_layer(&self, p: Position) -> Option<u16> {
        match self.layers.last() {
            None => Some(0),
            Some(top) if top.contains(p) => Some(self.layers.len() as u16),
            Some(_) => None,
        }
    }

    /// The topmost clickable thing under `(x, y)`.
    pub fn at(&self, x: u16, y: u16) -> Option<Hit> {
        let p = Position::new(x, y);
        if self.pinned.is_some_and(|r| r.contains(p)) {
            return self.hits.iter().rev().find(|h| h.rect.contains(p)).copied();
        }
        let layer = self.live_layer(p)?;
        self.hits
            .iter()
            .rev()
            .find(|h| h.layer == layer && h.rect.contains(p))
            .copied()
    }
}

fn blank(buf: &Buffer, r: Rect) -> bool {
    (r.left()..r.right()).all(|x| buf[(x, r.y)].symbol().trim().is_empty())
}

fn sym(buf: &Buffer, x: u16, y: u16) -> &str {
    buf[(x, y)].symbol()
}

fn word_char(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || "/().,+-_&'…▸".contains(c))
}

/// `[Y] Yes`, `[Enter] Open Log`, `[Esc] Close`, `[+]`: a bracketed key of at
/// most 16 cells, plus its label up to the next double space or bracket.
pub fn bracket_buttons(buf: &Buffer, y: u16, left: u16, right: u16) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    let mut x = left;
    while x < right {
        if sym(buf, x, y) != "[" {
            x += 1;
            continue;
        }
        let close = (x + 1..right.min(x + 18))
            .take_while(|&c| sym(buf, c, y) != "[")
            .find(|&c| sym(buf, c, y) == "]");
        let Some(close) = close.filter(|&c| c > x + 1) else {
            x += 1;
            continue;
        };
        let mut end = close + 1;
        // Label words separated by single spaces.
        while end + 1 < right && sym(buf, end, y) == " " && word_char(sym(buf, end + 1, y)) {
            end += 1;
            while end < right && word_char(sym(buf, end, y)) {
                end += 1;
            }
        }
        out.push((x, end));
        x = end;
    }
    out
}

/// Paint the hover tint over `hit`: a lighter surface toward the accent, and
/// an underline on buttons. Works on any theme because it blends with what
/// is already there instead of picking a fixed color.
pub fn paint(buf: &mut Buffer, hit: Hit, accent: (u8, u8, u8), fg: (u8, u8, u8)) {
    let r = hit.rect.intersection(buf.area);
    for y in r.top()..r.bottom() {
        for x in r.left()..r.right() {
            let cell = &mut buf[(x, y)];
            let bg = rgb(cell.bg).unwrap_or((12, 14, 20));
            // On a background that is already accent-colored (keyboard
            // selection, filled buttons), lift toward the text color instead.
            let toward = if distance(bg, accent) < 90 {
                fg
            } else {
                accent
            };
            let (r, g, b) = mix(bg, toward, 0.16);
            cell.bg = Color::Rgb(r, g, b);
            if hit.kind == Kind::Button && !cell.symbol().trim().is_empty() {
                cell.modifier.insert(Modifier::UNDERLINED);
            }
        }
    }
}

fn rgb(c: Color) -> Option<(u8, u8, u8)> {
    match c {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    }
}

fn distance(a: (u8, u8, u8), b: (u8, u8, u8)) -> u32 {
    let d = |x: u8, y: u8| u32::from(x.abs_diff(y));
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::text::Line;
    use ratatui::widgets::Widget;

    fn buffer(lines: &[&str]) -> Buffer {
        let w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as u16;
        let mut buf = Buffer::empty(Rect::new(0, 0, w, lines.len() as u16));
        for (y, l) in lines.iter().enumerate() {
            Line::from(*l).render(Rect::new(0, y as u16, w, 1), &mut buf);
        }
        buf
    }

    #[test]
    fn finds_key_buttons_with_their_labels() {
        let buf = buffer(&[" [Y] Yes  [N] No   Update now?  [Enter / Esc] Close [+]"]);
        let got: Vec<String> = bracket_buttons(&buf, 0, 0, buf.area.width)
            .into_iter()
            .map(|(a, b)| (a..b).map(|x| sym(&buf, x, 0)).collect())
            .collect();
        assert_eq!(got, ["[Y] Yes", "[N] No", "[Enter / Esc] Close", "[+]"]);
        // Code such as `a[i]` inside a popup body is a short token, still a
        // bracket; an unclosed or empty bracket is not a button.
        let none = buffer(&["[ unclosed", "[]"]);
        assert!(bracket_buttons(&none, 0, 0, none.area.width).is_empty());
        assert!(bracket_buttons(&none, 1, 0, none.area.width).is_empty());
    }

    fn map_with(hits: &[(Rect, u16)], layers: &[Rect]) -> HitMap {
        HitMap {
            layers: layers.to_vec(),
            hits: hits
                .iter()
                .map(|&(rect, layer)| Hit {
                    rect,
                    kind: Kind::Button,
                    layer,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn popups_hide_what_is_behind_them() {
        let tab = Rect::new(0, 0, 10, 1);
        let card = Rect::new(2, 5, 20, 4);
        let popup = Rect::new(10, 3, 30, 10);
        let yes = Rect::new(12, 11, 7, 1);
        // No popup: the card under the pointer is hovered.
        let plain = map_with(&[(tab, 0), (card, 0)], &[]);
        assert_eq!(plain.at(3, 6).map(|h| h.rect), Some(card));
        assert_eq!(plain.at(30, 20), None);
        // A popup over the card: the overlapped part of the card is dead,
        // the popup's own button is live, and nothing outside it reacts.
        let open = map_with(&[(tab, 0), (card, 0), (yes, 1)], &[popup]);
        assert_eq!(open.at(15, 6), None);
        assert_eq!(open.at(13, 11).map(|h| h.rect), Some(yes));
        assert_eq!(open.at(3, 6), None);
        assert_eq!(open.at(1, 0), None);
        // Tabs stay live above Preferences / Library & Package Manager.
        let pinned = HitMap {
            pinned: Some(Rect::new(0, 0, 80, 1)),
            ..open
        };
        assert_eq!(pinned.at(1, 0).map(|h| h.rect), Some(tab));
    }

    #[test]
    fn lists_become_their_non_blank_rows() {
        let buf = buffer(&["header", "  row one", "", "  row two"]);
        begin();
        rows(Rect::new(0, 1, 9, 3));
        let mut map = finish();
        map.settle(&buf);
        let ys: Vec<u16> = map.hits.iter().map(|h| h.rect.y).collect();
        assert_eq!(ys, [1, 3]);
        assert_eq!(map.at(4, 2), None);
        assert_eq!(map.at(4, 3).map(|h| h.kind), Some(Kind::Row));
    }

    #[test]
    fn tint_differs_from_selection_and_underlines_buttons() {
        let mut buf = buffer(&["[A] All"]);
        for x in 0..7 {
            buf[(x, 0)].bg = Color::Rgb(20, 20, 30);
        }
        let hit = Hit {
            rect: Rect::new(0, 0, 7, 1),
            kind: Kind::Button,
            layer: 0,
        };
        paint(&mut buf, hit, (120, 160, 250), (230, 230, 230));
        assert_ne!(buf[(0, 0)].bg, Color::Rgb(20, 20, 30));
        assert!(buf[(0, 0)].modifier.contains(Modifier::UNDERLINED));
        assert!(!buf[(3, 0)].modifier.contains(Modifier::UNDERLINED));
    }
}
