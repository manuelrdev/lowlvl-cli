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

    /// Style of the selected row of a list. `st` is the row's normal style:
    /// its color is kept while it reads at 4.5:1 (WCAG AA) on the fill, else
    /// the theme's text color or the better of white and near-black is used. The fill always stands out
    /// from the page, even where a theme's `ui.selection_bg` nearly matches it.
    pub fn selected(&self, st: Style) -> Style {
        const PAGE: (u8, u8, u8) = (12, 14, 20);
        const TEXT: (u8, u8, u8) = (226, 232, 240);
        let page = channels(self.bg_color(Slot::UiBg), PAGE);
        let text_color = self.fg(Slot::UiFg).fg.unwrap_or(Color::Reset);
        let own = self.bg_color(Slot::UiSelectionBg);
        let mut fill = channels(own, PAGE);
        let mut bg = own;
        if contrast(fill, page) < MIN_FILL {
            if let Color::Rgb(..) = own {
                let accent = channels(self.fg(Slot::UiAccent).fg.unwrap_or(text_color), TEXT);
                let start = fill;
                for step in 1..=20 {
                    let mix = |a: u8, b: u8| {
                        ((u32::from(a) * (20 - step) + u32::from(b) * step) / 20) as u8
                    };
                    fill = (
                        mix(start.0, accent.0),
                        mix(start.1, accent.1),
                        mix(start.2, accent.2),
                    );
                    if contrast(fill, page) >= MIN_FILL {
                        break;
                    }
                }
                bg = Color::Rgb(fill.0, fill.1, fill.2);
            } else {
                // 16/256-color terminal: swap text and page
                bg = text_color;
                if bg == Color::Reset {
                    bg = Color::Gray;
                }
                fill = channels(bg, TEXT);
            }
        }
        let ratio = |c: Color| contrast(channels(c, TEXT), fill);
        let fg = st
            .fg
            .filter(|c| ratio(*c) >= MIN_TEXT)
            .or(Some(text_color).filter(|c| ratio(*c) >= MIN_TEXT))
            .unwrap_or_else(|| {
                let light = contrast((255, 255, 255), fill) >= contrast(PAGE, fill);
                match bg {
                    Color::Rgb(..) => {
                        let ink = Color::Rgb(PAGE.0, PAGE.1, PAGE.2);
                        let white = Color::Rgb(255, 255, 255);
                        // A mid tone can leave both just under 4.5:1; pure
                        // black is then always enough.
                        if light && ratio(white) >= MIN_TEXT {
                            white
                        } else if ratio(ink) >= MIN_TEXT {
                            ink
                        } else {
                            Color::Rgb(0, 0, 0)
                        }
                    }
                    // 16/256-color terminal: its own white and black
                    _ if light => Color::White,
                    _ => Color::Black,
                }
            });
        Style::default()
            .fg(fg)
            .bg(bg)
            .add_modifier(st.add_modifier | Modifier::BOLD)
    }

    /// `selected(st)` for the active row, `st` for every other one.
    pub fn row(&self, active: bool, st: Style) -> Style {
        if active { self.selected(st) } else { st }
    }

    pub fn border(&self, focused: bool) -> Style {
        self.fg(if focused {
            Slot::UiBorderFocused
        } else {
            Slot::UiBorder
        })
    }

    /// Panel title: text, so it stays readable where the border is faint.
    pub fn title(&self, focused: bool) -> Style {
        self.fg(if focused {
            Slot::UiBorderFocused
        } else {
            Slot::UiMuted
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

/// Lowest contrast between a selected row and the page.
pub const MIN_FILL: f64 = 1.6;
/// Lowest contrast between a selected row's text and its fill (WCAG AA).
pub const MIN_TEXT: f64 = 4.5;

fn channels(c: Color, default: (u8, u8, u8)) -> (u8, u8, u8) {
    match rgb(c, default) {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => default,
    }
}

/// WCAG contrast ratio (1–21).
pub fn contrast(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let lum = |(r, g, b): (u8, u8, u8)| {
        let f = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
    };
    let (a, b) = (lum(a), lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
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

#[cfg(test)]
mod tests {
    use super::*;
    use lowlvl_core::theme::ThemeRegistry;

    fn check(pal: &Palette, name: &str) {
        for slot in [
            Slot::UiFg,
            Slot::UiMuted,
            Slot::UiAccent,
            Slot::UiAccent2,
            Slot::UiOk,
            Slot::DiagError,
            Slot::DiagWarning,
        ] {
            let s = pal.selected(pal.fg(slot));
            let (fg, bg) = (
                channels(s.fg.unwrap(), (0, 0, 0)),
                channels(s.bg.unwrap(), (0, 0, 0)),
            );
            // A 16-color terminal chooses its own shades: these are nominal.
            let min = if matches!(s.bg, Some(Color::Rgb(..))) {
                MIN_TEXT
            } else {
                3.0
            };
            assert!(
                contrast(fg, bg) >= min,
                "{name} {slot:?}: {:.2}",
                contrast(fg, bg)
            );
        }
    }

    #[test]
    fn selected_rows_read_in_every_built_in_theme() {
        let reg = ThemeRegistry::load(None);
        assert!(reg.themes().len() >= 14);
        for t in reg.themes() {
            check(&Palette::new(t.clone()), &t.name);
        }
    }

    #[test]
    fn selected_rows_read_in_careless_themes() {
        let theme = |page: &str, text: &str, accent: &str, fill: &str| {
            let toml = format!(
                "name = \"Bad\"\n[ui]\nbg = \"{page}\"\nfg = \"{text}\"\nmuted = \"{text}\"\naccent = \"{accent}\"\nselection_bg = \"{fill}\"\n"
            );
            Palette::new(Theme::from_toml(&toml).unwrap().0)
        };
        for (page, text, accent, fill) in [
            // everything alike
            ("#000000", "#000000", "#000000", "#000000"),
            ("#ffffff", "#ffffff", "#ffffff", "#ffffff"),
            ("#777777", "#777777", "#777777", "#777777"),
            // loud colors on loud fills
            ("#000000", "#ff0000", "#0000ff", "#ff0000"),
            ("#ffff00", "#ffffff", "#00ff00", "#ffff66"),
            // 16-color names
            ("black", "white", "yellow", "white"),
        ] {
            check(&theme(page, text, accent, fill), fill);
        }
        // Every gray fill: near 46% neither white nor near-black reaches 4.5:1.
        for v in 0..=255u8 {
            let fill = format!("#{v:02x}{v:02x}{v:02x}");
            check(&theme("#000000", "#808080", "#808080", &fill), &fill);
        }
    }
}
