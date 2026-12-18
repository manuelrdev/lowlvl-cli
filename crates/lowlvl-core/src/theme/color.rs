// SPDX-License-Identifier: Apache-2.0
//! Theme colors, terminal color-depth detection and downsampling.

use std::fmt;

/// A theme color. `Reset` inherits the terminal's own color (and transparency).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Color {
    Reset,
    /// ANSI 16 palette index, `0..=15`.
    Ansi(u8),
    /// xterm-256 palette index.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

const ANSI_NAMES: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright_black",
    "bright_red",
    "bright_green",
    "bright_yellow",
    "bright_blue",
    "bright_magenta",
    "bright_cyan",
    "bright_white",
];

/// xterm default RGB values for the 16 ANSI colors (used for nearest-match only).
const ANSI_RGB: [(u8, u8, u8); 16] = [
    (0, 0, 0),
    (205, 0, 0),
    (0, 205, 0),
    (205, 205, 0),
    (0, 0, 238),
    (205, 0, 205),
    (0, 205, 205),
    (229, 229, 229),
    (127, 127, 127),
    (255, 0, 0),
    (0, 255, 0),
    (255, 255, 0),
    (92, 92, 255),
    (255, 0, 255),
    (0, 255, 255),
    (255, 255, 255),
];

const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

impl Color {
    /// Parse `"reset"`, an ANSI name, or `#RRGGBB`.
    pub fn parse_str(s: &str) -> Result<Self, String> {
        let t = s.trim();
        let lower = t.to_ascii_lowercase().replace(['-', ' '], "_");
        if lower == "reset" || lower == "default" {
            return Ok(Color::Reset);
        }
        if let Some(hex) = t.strip_prefix('#') {
            if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                let p = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
                return Ok(Color::Rgb(p(0), p(2), p(4)));
            }
            return Err(format!("'{t}' is not a #RRGGBB hex color"));
        }
        let alias = match lower.as_str() {
            "gray" | "grey" => "white",
            "dark_gray" | "dark_grey" => "bright_black",
            other => other,
        };
        ANSI_NAMES
            .iter()
            .position(|n| *n == alias)
            .map(|i| Color::Ansi(i as u8))
            .ok_or_else(|| {
                format!("unknown color '{t}' (use reset, an ANSI name, 0-255, or #RRGGBB)")
            })
    }

    pub fn from_index(i: i64) -> Result<Self, String> {
        u8::try_from(i)
            .map(Color::Indexed)
            .map_err(|_| format!("color index {i} is outside 0-255"))
    }

    /// Approximate RGB for distance calculations. `Reset` has none.
    pub fn rgb(self) -> Option<(u8, u8, u8)> {
        match self {
            Color::Reset => None,
            Color::Ansi(i) => ANSI_RGB.get(usize::from(i)).copied(),
            Color::Rgb(r, g, b) => Some((r, g, b)),
            Color::Indexed(i) => Some(index_rgb(i)),
        }
    }

    /// Adapt this color to what the terminal can display.
    pub fn downsample(self, depth: ColorDepth) -> Self {
        match (self, depth) {
            (Color::Reset, _) | (_, ColorDepth::TrueColor) | (Color::Ansi(_), _) => self,
            (Color::Indexed(_), ColorDepth::Indexed256) => self,
            (Color::Rgb(r, g, b), ColorDepth::Indexed256) => Color::Indexed(nearest_256(r, g, b)),
            (Color::Indexed(i), ColorDepth::Ansi16) if i < 16 => Color::Ansi(i),
            (c, ColorDepth::Ansi16) => {
                let (r, g, b) = c.rgb().unwrap_or((0, 0, 0));
                Color::Ansi(nearest_16(r, g, b))
            }
        }
    }
}

impl fmt::Display for Color {
    /// TOML literal form (strings quoted, indexes bare).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Color::Reset => write!(f, "\"reset\""),
            Color::Ansi(i) => write!(f, "\"{}\"", ANSI_NAMES[usize::from(*i) & 15]),
            Color::Indexed(i) => write!(f, "{i}"),
            Color::Rgb(r, g, b) => write!(f, "\"#{r:02x}{g:02x}{b:02x}\""),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColorDepth {
    Ansi16,
    Indexed256,
    TrueColor,
}

impl ColorDepth {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "16" | "ansi" | "ansi16" => Some(ColorDepth::Ansi16),
            "256" | "indexed" => Some(ColorDepth::Indexed256),
            "truecolor" | "24bit" | "rgb" => Some(ColorDepth::TrueColor),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ColorDepth::Ansi16 => "16",
            ColorDepth::Indexed256 => "256",
            ColorDepth::TrueColor => "truecolor",
        }
    }

    /// Detect from environment variables (`COLORTERM`, `TERM`, `WT_SESSION`, …).
    pub fn detect(env: impl Fn(&str) -> Option<String>) -> Self {
        if let Some(forced) = env("LOWLVL_COLORS").and_then(|v| Self::parse(&v)) {
            return forced;
        }
        let colorterm = env("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        if colorterm.contains("truecolor") || colorterm.contains("24bit") {
            return ColorDepth::TrueColor;
        }
        if env("WT_SESSION").is_some() {
            return ColorDepth::TrueColor;
        }
        let program = env("TERM_PROGRAM").unwrap_or_default();
        if matches!(
            program.as_str(),
            "iTerm.app" | "WezTerm" | "vscode" | "ghostty" | "Hyper"
        ) {
            return ColorDepth::TrueColor;
        }
        let term = env("TERM").unwrap_or_default();
        if ["kitty", "alacritty", "foot", "wezterm", "ghostty", "direct"]
            .iter()
            .any(|t| term.contains(t))
        {
            return ColorDepth::TrueColor;
        }
        if term.contains("256") {
            return ColorDepth::Indexed256;
        }
        if term.is_empty() && cfg!(windows) {
            // Modern conhost supports VT + truecolor; legacy consoles are rare now.
            return ColorDepth::TrueColor;
        }
        ColorDepth::Ansi16
    }
}

fn index_rgb(i: u8) -> (u8, u8, u8) {
    match i {
        0..=15 => ANSI_RGB[usize::from(i)],
        16..=231 => {
            let n = i - 16;
            (
                CUBE[usize::from(n / 36)],
                CUBE[usize::from((n / 6) % 6)],
                CUBE[usize::from(n % 6)],
            )
        }
        _ => {
            let v = 8 + 10 * (i - 232);
            (v, v, v)
        }
    }
}

fn dist((r1, g1, b1): (u8, u8, u8), (r2, g2, b2): (u8, u8, u8)) -> u32 {
    let d = |a: u8, b: u8| {
        let x = i32::from(a) - i32::from(b);
        (x * x) as u32
    };
    // Weighted for perceived brightness (cheap redmean-free approximation).
    2 * d(r1, r2) + 4 * d(g1, g2) + 3 * d(b1, b2)
}

fn nearest_256(r: u8, g: u8, b: u8) -> u8 {
    let level = |v: u8| -> u8 {
        CUBE.iter()
            .enumerate()
            .min_by_key(|(_, c)| (i32::from(**c) - i32::from(v)).abs())
            .map(|(i, _)| i as u8)
            .unwrap_or(0)
    };
    let (ri, gi, bi) = (level(r), level(g), level(b));
    let cube_idx = 16 + 36 * ri + 6 * gi + bi;
    let avg = ((u16::from(r) + u16::from(g) + u16::from(b)) / 3) as u8;
    let gray_step = if avg < 8 { 0 } else { ((avg - 8) / 10).min(23) };
    let gray_idx = 232 + gray_step;
    let target = (r, g, b);
    if dist(index_rgb(gray_idx), target) < dist(index_rgb(cube_idx), target) {
        gray_idx
    } else {
        cube_idx
    }
}

fn nearest_16(r: u8, g: u8, b: u8) -> u8 {
    ANSI_RGB
        .iter()
        .enumerate()
        .min_by_key(|(_, c)| dist(**c, (r, g, b)))
        .map(|(i, _)| i as u8)
        .unwrap_or(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_forms() {
        assert_eq!(Color::parse_str("reset"), Ok(Color::Reset));
        assert_eq!(Color::parse_str("Bright-Blue"), Ok(Color::Ansi(12)));
        assert_eq!(Color::parse_str("dark_gray"), Ok(Color::Ansi(8)));
        assert_eq!(Color::parse_str("#FF8000"), Ok(Color::Rgb(255, 128, 0)));
        assert!(Color::parse_str("#ff80").is_err());
        assert!(Color::parse_str("#gg0000").is_err());
        assert!(Color::parse_str("chartreuse").is_err());
        assert_eq!(Color::from_index(42), Ok(Color::Indexed(42)));
        assert!(Color::from_index(256).is_err());
        assert!(Color::from_index(-1).is_err());
    }

    #[test]
    fn display_round_trips() {
        for c in [
            Color::Reset,
            Color::Ansi(9),
            Color::Indexed(200),
            Color::Rgb(1, 2, 255),
        ] {
            let lit = c.to_string();
            let back = if let Some(s) = lit.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                Color::parse_str(s).unwrap()
            } else {
                Color::from_index(lit.parse().unwrap()).unwrap()
            };
            assert_eq!(back, c);
        }
    }

    #[test]
    fn downsampling() {
        assert_eq!(
            Color::Rgb(255, 0, 0).downsample(ColorDepth::Indexed256),
            Color::Indexed(196)
        );
        assert_eq!(
            Color::Rgb(128, 128, 128).downsample(ColorDepth::Indexed256),
            Color::Indexed(244)
        );
        assert_eq!(
            Color::Rgb(250, 10, 10).downsample(ColorDepth::Ansi16),
            Color::Ansi(9)
        );
        assert_eq!(
            Color::Indexed(4).downsample(ColorDepth::Ansi16),
            Color::Ansi(4)
        );
        assert_eq!(Color::Reset.downsample(ColorDepth::Ansi16), Color::Reset);
        assert_eq!(
            Color::Rgb(1, 2, 3).downsample(ColorDepth::TrueColor),
            Color::Rgb(1, 2, 3)
        );
        // every 256 index maps somewhere valid in 16 colors
        for i in 0..=255u8 {
            assert!(
                matches!(Color::Indexed(i).downsample(ColorDepth::Ansi16), Color::Ansi(x) if x < 16)
            );
        }
    }

    #[test]
    fn depth_detection() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(a, _)| *a == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(
            ColorDepth::detect(env(&[("COLORTERM", "truecolor")])),
            ColorDepth::TrueColor
        );
        assert_eq!(
            ColorDepth::detect(env(&[("TERM", "xterm-256color")])),
            ColorDepth::Indexed256
        );
        assert_eq!(
            ColorDepth::detect(env(&[("TERM", "xterm-kitty")])),
            ColorDepth::TrueColor
        );
        assert_eq!(
            ColorDepth::detect(env(&[("TERM", "linux")])),
            ColorDepth::Ansi16
        );
        assert_eq!(
            ColorDepth::detect(env(&[("LOWLVL_COLORS", "16"), ("COLORTERM", "truecolor")])),
            ColorDepth::Ansi16
        );
    }
}
