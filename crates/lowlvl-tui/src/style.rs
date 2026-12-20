// SPDX-License-Identifier: Apache-2.0
//! Theme → ratatui styles.

use lowlvl_core::lex::TokenKind;
use lowlvl_core::theme::{Color as TColor, Slot, SlotStyle, Theme};
use ratatui::style::{Color, Modifier, Style};

pub fn color(c: TColor) -> Color {
    match c {
        TColor::Reset => Color::Reset,
        TColor::Indexed(i) => Color::Indexed(i),
        TColor::Rgb(r, g, b) => Color::Rgb(r, g, b),
        TColor::Ansi(i) => match i {
            0 => Color::Black,
            1 => Color::Red,
            2 => Color::Green,
            3 => Color::Yellow,
            4 => Color::Blue,
            5 => Color::Magenta,
            6 => Color::Cyan,
            7 => Color::Gray,
            8 => Color::DarkGray,
            9 => Color::LightRed,
            10 => Color::LightGreen,
            11 => Color::LightYellow,
            12 => Color::LightBlue,
            13 => Color::LightMagenta,
            14 => Color::LightCyan,
            _ => Color::White,
        },
    }
}

fn mods(s: &SlotStyle) -> Modifier {
    let mut m = Modifier::empty();
    if s.bold {
        m |= Modifier::BOLD;
    }
    if s.italic {
        m |= Modifier::ITALIC;
    }
    if s.underline {
        m |= Modifier::UNDERLINED;
    }
    if s.reverse {
        m |= Modifier::REVERSED;
    }
    m
}

/// Resolved styles for the current theme (cheap to copy around while rendering).
#[derive(Debug, Clone)]
pub struct Palette {
    pub theme: Theme,
}

impl Palette {
    pub fn new(theme: Theme) -> Self {
        Self { theme }
    }

    /// Slot used as a foreground (its `bg` attribute, if any, is applied too).
    pub fn fg(&self, slot: Slot) -> Style {
        let s = self.theme.style(slot);
        let mut st = Style::default().add_modifier(mods(&s));
        if let Some(c) = s.color {
            st = st.fg(color(c));
        }
        if let Some(b) = s.bg {
            st = st.bg(color(b));
        }
        st
    }

    /// Slot used as a background color.
    pub fn bg(&self, slot: Slot) -> Style {
        let s = self.theme.style(slot);
        let mut st = Style::default().add_modifier(mods(&s));
        if let Some(c) = s.color {
            st = st.bg(color(c));
        }
        st
    }

    pub fn bg_color(&self, slot: Slot) -> Color {
        self.theme.style(slot).color.map_or(Color::Reset, color)
    }

    pub fn base(&self) -> Style {
        self.bg(Slot::UiBg).patch(self.fg(Slot::UiFg))
    }

    pub fn border(&self, focused: bool) -> Style {
        self.fg(if focused {
            Slot::UiBorderFocused
        } else {
            Slot::UiBorder
        })
    }

    pub fn token(&self, kind: TokenKind) -> Style {
        let slot = match kind {
            TokenKind::Keyword => Slot::SynKeyword,
            TokenKind::Type => Slot::SynType,
            TokenKind::Function => Slot::SynFunction,
            TokenKind::ArduinoBuiltin => Slot::SynArduinoBuiltin,
            TokenKind::Identifier | TokenKind::Whitespace => Slot::SynIdentifier,
            TokenKind::String | TokenKind::Char => Slot::SynString,
            TokenKind::Number => Slot::SynNumber,
            TokenKind::Comment => Slot::SynComment,
            TokenKind::Preprocessor => Slot::SynPreprocessor,
            TokenKind::Operator => Slot::SynOperator,
            TokenKind::Punctuation => Slot::SynPunctuation,
        };
        self.fg(slot)
    }

    pub fn series(&self, i: usize) -> Color {
        let s = self.theme.series();
        s.get(i % s.len().max(1))
            .copied()
            .map_or(Color::Reset, color)
    }
}

pub fn rgb(c: Color, default: (u8, u8, u8)) -> Color {
    use Color::*;
    let index = match c {
        Rgb(..) => return c,
        Reset => return Rgb(default.0, default.1, default.2),
        Indexed(i) => i,
        Black => 0,
        Red => 1,
        Green => 2,
        Yellow => 3,
        Blue => 4,
        Magenta => 5,
        Cyan => 6,
        Gray => 7,
        DarkGray => 8,
        LightRed => 9,
        LightGreen => 10,
        LightYellow => 11,
        LightBlue => 12,
        LightMagenta => 13,
        LightCyan => 14,
        White => 15,
    };
    if index < 16 {
        let (r, g, b) = [
            (12, 14, 20),
            (190, 50, 60),
            (44, 170, 96),
            (207, 165, 70),
            (74, 118, 210),
            (168, 89, 187),
            (44, 174, 178),
            (196, 204, 218),
            (107, 116, 132),
            (255, 110, 120),
            (90, 230, 142),
            (255, 210, 95),
            (112, 166, 255),
            (214, 151, 253),
            (101, 232, 241),
            (242, 245, 250),
        ][index as usize];
        Rgb(r, g, b)
    } else if index < 232 {
        let n = index - 16;
        let unit = |x: u8| if x == 0 { 0 } else { 55 + x * 40 };
        Rgb(unit(n / 36), unit(n / 6 % 6), unit(n % 6))
    } else {
        let v = 8 + (index - 232) * 10;
        Rgb(v, v, v)
    }
}
