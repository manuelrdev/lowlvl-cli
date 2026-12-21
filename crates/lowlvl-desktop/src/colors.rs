// SPDX-License-Identifier: Apache-2.0
//! Ratatui colours → 0RGB. Themes use truecolour; the 16 ANSI colours and the
//! 256-colour palette use the xterm defaults.

use ratatui::style::Color;

pub const DEFAULT_FG: u32 = 0xE2E8F0;
pub const DEFAULT_BG: u32 = 0x0C0E14;

const ANSI: [u32; 16] = [
    0x000000, 0xCD3131, 0x0DBC79, 0xE5E510, 0x2472C8, 0xBC3FBC, 0x11A8CD, 0xE5E5E5, 0x666666,
    0xF14C4C, 0x23D18B, 0xF5F543, 0x3B8EEA, 0xD670D6, 0x29B8DB, 0xFFFFFF,
];

pub fn indexed(i: u8) -> u32 {
    match i {
        0..=15 => ANSI[i as usize],
        16..=231 => {
            let n = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v as u32 };
            (level(n / 36) << 16) | (level((n / 6) % 6) << 8) | level(n % 6)
        }
        _ => {
            let g = 8 + 10 * (i - 232) as u32;
            (g << 16) | (g << 8) | g
        }
    }
}

pub fn rgb(c: Color, default: u32) -> u32 {
    match c {
        Color::Reset => default,
        Color::Black => ANSI[0],
        Color::Red => ANSI[1],
        Color::Green => ANSI[2],
        Color::Yellow => ANSI[3],
        Color::Blue => ANSI[4],
        Color::Magenta => ANSI[5],
        Color::Cyan => ANSI[6],
        Color::Gray => ANSI[7],
        Color::DarkGray => ANSI[8],
        Color::LightRed => ANSI[9],
        Color::LightGreen => ANSI[10],
        Color::LightYellow => ANSI[11],
        Color::LightBlue => ANSI[12],
        Color::LightMagenta => ANSI[13],
        Color::LightCyan => ANSI[14],
        Color::White => ANSI[15],
        Color::Rgb(r, g, b) => ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
        Color::Indexed(i) => indexed(i),
    }
}

/// `#rrggbb` → 0RGB (frames captured for documentation).
pub fn hex(s: &str) -> Option<u32> {
    let s = s.strip_prefix('#')?;
    (s.len() == 6)
        .then(|| u32::from_str_radix(s, 16).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette() {
        assert_eq!(rgb(Color::Rgb(1, 2, 3), 0), 0x010203);
        assert_eq!(rgb(Color::Reset, 7), 7);
        assert_eq!(indexed(16), 0);
        assert_eq!(indexed(231), 0xFFFFFF);
        assert_eq!(indexed(196), 0xFF0000);
        assert_eq!(indexed(232), 0x080808);
        assert_eq!(hex("#0c0e14"), Some(0x0C0E14));
        assert_eq!(hex("0c0e14"), None);
    }
}
