// SPDX-License-Identifier: Apache-2.0
//! Window input → the same crossterm events the terminal build receives.
//! Only key presses (and repeats) are forwarded; releases never repeat an
//! action. macOS Command arrives as `SUPER` and Option as `ALT`, so the
//! keymap's native Cmd/Opt chords work without terminal interception.

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};

/// Keys the window knows by name (a subset of winit's `NamedKey`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Enter,
    Tab,
    Backspace,
    Delete,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Space,
    F(u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// Command on macOS, the Windows / Super key elsewhere.
    pub logo: bool,
}

impl Mods {
    pub fn crossterm(self) -> KeyModifiers {
        let mut m = KeyModifiers::NONE;
        if self.shift {
            m |= KeyModifiers::SHIFT;
        }
        if self.ctrl {
            m |= KeyModifiers::CONTROL;
        }
        if self.alt {
            m |= KeyModifiers::ALT;
        }
        if self.logo {
            m |= KeyModifiers::SUPER;
        }
        m
    }
    /// The platform's primary shortcut modifier (Cmd on macOS, Ctrl elsewhere).
    pub fn primary(self, mac: bool) -> bool {
        if mac { self.logo } else { self.ctrl }
    }
}

/// Build a key press. `text` is what the key typed; `base` is the same key
/// without modifiers (so Opt+5 is `Alt+5`, not `∞`).
pub fn key(
    named: Option<Named>,
    text: Option<&str>,
    base: Option<char>,
    mods: Mods,
) -> Option<KeyEvent> {
    let mut m = mods.crossterm();
    let code = match named {
        Some(Named::Enter) => KeyCode::Enter,
        Some(Named::Tab) if mods.shift => KeyCode::BackTab,
        Some(Named::Tab) => KeyCode::Tab,
        Some(Named::Backspace) => KeyCode::Backspace,
        Some(Named::Delete) => KeyCode::Delete,
        Some(Named::Escape) => KeyCode::Esc,
        Some(Named::Up) => KeyCode::Up,
        Some(Named::Down) => KeyCode::Down,
        Some(Named::Left) => KeyCode::Left,
        Some(Named::Right) => KeyCode::Right,
        Some(Named::Home) => KeyCode::Home,
        Some(Named::End) => KeyCode::End,
        Some(Named::PageUp) => KeyCode::PageUp,
        Some(Named::PageDown) => KeyCode::PageDown,
        Some(Named::Insert) => KeyCode::Insert,
        Some(Named::Space) => KeyCode::Char(' '),
        Some(Named::F(n)) if (1..=24).contains(&n) => KeyCode::F(n),
        Some(Named::F(_)) => return None,
        None => {
            let chord = mods.ctrl || mods.alt || mods.logo;
            let c = if chord {
                let b = base.or_else(|| text.and_then(|t| t.chars().next()))?;
                if mods.shift && b.is_ascii_alphabetic() {
                    b.to_ascii_uppercase()
                } else {
                    b.to_ascii_lowercase()
                }
            } else {
                let c = text.and_then(|t| t.chars().next()).or(base)?;
                if c.is_control() {
                    return None;
                }
                // The typed character already carries Shift.
                if !c.is_ascii_alphabetic() {
                    m.remove(KeyModifiers::SHIFT);
                }
                c
            };
            KeyCode::Char(c)
        }
    };
    Some(KeyEvent {
        code,
        modifiers: m,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    })
}

/// Window pixel → cell, clamped to the grid.
pub fn cell(px: f64, py: f64, cell: (usize, usize), grid: (u16, u16)) -> (u16, u16) {
    let x = (px.max(0.) as usize / cell.0.max(1)).min(grid.0.saturating_sub(1) as usize);
    let y = (py.max(0.) as usize / cell.1.max(1)).min(grid.1.saturating_sub(1) as usize);
    (x as u16, y as u16)
}

pub fn mouse(kind: MouseEventKind, at: (u16, u16), mods: Mods) -> MouseEvent {
    MouseEvent {
        kind,
        column: at.0,
        row: at.1,
        modifiers: mods.crossterm(),
    }
}

/// Mouse button index: 0 left, 1 right, 2 middle.
pub type MouseButtonT = u8;

pub fn button(b: MouseButtonT) -> MouseButton {
    match b {
        1 => MouseButton::Right,
        2 => MouseButton::Middle,
        _ => MouseButton::Left,
    }
}

/// Wheel lines (positive = up) → scroll events, at most 10 per notch.
pub fn wheel(lines: f64) -> Vec<MouseEventKind> {
    let n = lines.abs().round().clamp(0., 10.) as usize;
    let kind = if lines > 0. {
        MouseEventKind::ScrollUp
    } else {
        MouseEventKind::ScrollDown
    };
    vec![kind; n]
}

/// Turns wheel input into whole scroll steps for every platform:
/// `LineDelta` (Windows / Linux wheels, 1.0 per notch) and `PixelDelta`
/// (macOS and Wayland trackpads, divided by the cell height) both arrive as
/// lines. Fractions are kept until they add up to a step, so slow trackpad
/// motion is not lost; a reversal drops the leftover; at most 10 steps per
/// event so one fling cannot flood the IDE.
#[derive(Debug, Default)]
pub struct Wheel {
    rest: f64,
}

impl Wheel {
    pub fn steps(&mut self, lines: f64) -> Vec<MouseEventKind> {
        if !lines.is_finite() || lines == 0. {
            return Vec::new();
        }
        if self.rest * lines < 0. {
            self.rest = 0.;
        }
        self.rest = (self.rest + lines).clamp(-10., 10.);
        let whole = self.rest.trunc();
        self.rest -= whole;
        wheel(whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(
        named: Option<Named>,
        text: Option<&str>,
        base: Option<char>,
        mods: Mods,
    ) -> (KeyCode, KeyModifiers) {
        let e = key(named, text, base, mods).unwrap();
        assert_eq!(e.kind, KeyEventKind::Press);
        (e.code, e.modifiers)
    }

    #[test]
    fn keys_match_the_terminal_build() {
        let none = Mods::default();
        let shift = Mods {
            shift: true,
            ..none
        };
        let ctrl = Mods { ctrl: true, ..none };
        let alt = Mods { alt: true, ..none };
        let cmd = Mods { logo: true, ..none };
        assert_eq!(
            k(None, Some("a"), Some('a'), none),
            (KeyCode::Char('a'), KeyModifiers::NONE)
        );
        assert_eq!(
            k(None, Some("A"), Some('a'), shift),
            (KeyCode::Char('A'), KeyModifiers::SHIFT)
        );
        assert_eq!(
            k(None, Some("!"), Some('1'), shift),
            (KeyCode::Char('!'), KeyModifiers::NONE)
        );
        // Opt+5 on macOS types "∞"; it must stay the Alt+5 shortcut.
        assert_eq!(
            k(None, Some("∞"), Some('5'), alt),
            (KeyCode::Char('5'), KeyModifiers::ALT)
        );
        assert_eq!(
            k(None, Some("\u{13}"), Some('s'), ctrl),
            (KeyCode::Char('s'), KeyModifiers::CONTROL)
        );
        assert_eq!(
            k(None, None, Some('k'), cmd),
            (KeyCode::Char('k'), KeyModifiers::SUPER)
        );
        assert_eq!(
            k(
                None,
                Some("P"),
                Some('p'),
                Mods {
                    ctrl: true,
                    shift: true,
                    ..none
                }
            ),
            (
                KeyCode::Char('P'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )
        );
        assert_eq!(k(Some(Named::Tab), None, None, shift).0, KeyCode::BackTab);
        assert_eq!(k(Some(Named::F(5)), None, None, none).0, KeyCode::F(5));
        assert_eq!(
            k(Some(Named::Space), Some(" "), None, none).0,
            KeyCode::Char(' ')
        );
        assert_eq!(k(Some(Named::Escape), None, None, none).0, KeyCode::Esc);
        assert!(key(None, Some("\u{7}"), None, none).is_none());
        assert!(cmd.primary(true) && !cmd.primary(false) && ctrl.primary(false));
    }

    #[test]
    fn pixels_map_to_cells_exactly() {
        let c = (10, 20);
        assert_eq!(cell(0., 0., c, (80, 24)), (0, 0));
        assert_eq!(cell(9.99, 19.99, c, (80, 24)), (0, 0));
        assert_eq!(cell(10., 20., c, (80, 24)), (1, 1));
        assert_eq!(cell(795., 479., c, (80, 24)), (79, 23));
        assert_eq!(
            cell(5000., 5000., c, (80, 24)),
            (79, 23),
            "clamped to the grid"
        );
        assert_eq!(cell(-4., -1., c, (80, 24)), (0, 0));
        let m = mouse(MouseEventKind::Down(button(0)), (3, 4), Mods::default());
        assert_eq!(
            (m.column, m.row, m.kind),
            (3, 4, MouseEventKind::Down(MouseButton::Left))
        );
        assert_eq!(wheel(2.).len(), 2);
        assert_eq!(wheel(-1.), vec![MouseEventKind::ScrollDown]);
        assert!(wheel(0.2).is_empty());
        // Trackpad: small pixel deltas add up instead of being dropped.
        let mut w = Wheel::default();
        let got: usize = (0..10).map(|_| w.steps(0.25).len()).sum();
        assert_eq!(got, 2);
        // A reversal forgets the leftover; non-finite input is ignored.
        w.steps(0.75);
        assert_eq!(w.steps(-1.0), vec![MouseEventKind::ScrollDown]);
        assert!(w.steps(f64::NAN).is_empty() && w.steps(f64::INFINITY).is_empty());
        // A fling is capped per event.
        assert_eq!(w.steps(500.).len(), 10);
    }
}
