// SPDX-License-Identifier: Apache-2.0
//! Documentation frames (`[fg, bg, bold, symbol]` per cell, row-major, as
//! written by scripts/capture-studio.py) → a Ratatui buffer, so the desktop
//! renderer can draw real captured screens into PNGs.

use crate::colors::hex;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

pub fn from_json(text: &str, cols: u16) -> Result<Buffer, String> {
    let cells: Vec<(String, String, serde_json::Value, String)> =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    if cols == 0 || cells.is_empty() || !cells.len().is_multiple_of(cols as usize) {
        return Err(format!("{} cells do not fill rows of {cols}", cells.len()));
    }
    let rows = (cells.len() / cols as usize) as u16;
    let mut buf = Buffer::empty(Rect::new(0, 0, cols, rows));
    let color = |s: &str| {
        hex(s).map_or(Color::Reset, |v| {
            Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        })
    };
    for (i, (fg, bg, bold, sym)) in cells.iter().enumerate() {
        let (x, y) = ((i % cols as usize) as u16, (i / cols as usize) as u16);
        let c = &mut buf[(x, y)];
        c.set_symbol(if sym.is_empty() { " " } else { sym });
        c.fg = color(fg);
        c.bg = color(bg);
        if bold == "1" || bold == 1 || bold == true {
            c.modifier = Modifier::BOLD;
        }
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    #[test]
    fn frames_round_trip_into_a_png() {
        let json = r##"[["#ff0000","#000000","1","A"],["#00ff00","#000000","0","⣿"],
                        ["#ffffff","#0000ff","0","─"],["#ffffff","#0000ff","0"," "]]"##;
        let buf = super::from_json(json, 2).unwrap();
        assert_eq!(buf.area.height, 2);
        assert!(
            buf[(0, 0)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD)
        );
        let canvas = crate::render::render_buffer(&buf, 20.);
        let png = crate::png::encode(&canvas).unwrap();
        let (w, h, raw) = crate::png::decode(&png);
        assert_eq!((w, h), (canvas.width, canvas.height));
        // Bottom-right cell is solid blue background in the PNG.
        let px = |x: usize, y: usize| {
            let o = y * (w * 3 + 1) + 1 + x * 3;
            (raw[o], raw[o + 1], raw[o + 2])
        };
        assert_eq!(px(w - 1, h - 1), (0, 0, 255));
        // The Braille cell has pure green dot pixels; the 'A' has red ones.
        let (cw, ch) = (w / 2, h / 2);
        assert!((cw..w).any(|x| (0..ch).any(|y| px(x, y) == (0, 255, 0))));
        assert!((0..cw).any(|x| (0..ch).any(|y| px(x, y) == (255, 0, 0))));
        assert!(super::from_json("[]", 2).is_err());
        assert!(super::from_json(json, 3).is_err());
    }
}
