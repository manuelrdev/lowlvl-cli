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
