// SPDX-License-Identifier: Apache-2.0
use std::borrow::Cow;
pub const ALT_LABEL: &str = if cfg!(target_os = "macos") {
    "Opt"
} else {
    "Alt"
};
pub fn labels(s: String) -> String {
    native(&s, cfg!(target_os = "macos"))
}
fn native(s: &str, mac: bool) -> String {
    let mut out = s.replace("Cmd+", "Ctrl+").replace("Primary+", "Ctrl+");
    if mac {
        out = out.replace("Alt+", "Opt+");
        for key in ["N", "O", "W", ","] {
            out = out.replace(&format!("Ctrl+{key}"), &format!("Opt+{key}"))
        }
        for k in ["F1", "F4", "F8"] {
            out = out
                .replace(k, &format!("Opt+{k}"))
                .replace("Opt+Opt+", "Opt+");
        }
        for n in 0..=9 {
            out = out.replace(&format!("Opt+F1{n}"), &format!("F1{n}"))
        }
    } else {
        out = out.replace("Opt+", "Alt+")
    }
    out
}
/// macOS terminals that do not treat Option as Alt (Ghostty without
/// `macos-option-as-alt`, Terminal.app without "Use Option as Meta") send the
/// US-layout Option symbol instead of `Alt+key`. Returns the key it stands for
/// and whether the symbol is also an ordinary character on some keyboard
/// layout (`ß`, `ø`, `å`...), in which case it stays text while typing.
pub fn option_symbol(c: char) -> Option<(char, bool)> {
    const SYMBOLS: &[(char, char)] = &[
        ('™', '2'),
        ('¢', '4'),
        ('∞', '5'),
        ('¶', '7'),
        ('•', '8'),
        ('∫', 'b'),
        ('∂', 'd'),
        ('´', 'e'),
        ('˙', 'h'),
        ('ˆ', 'i'),
        ('∆', 'j'),
        ('˚', 'k'),
        ('¬', 'l'),
        ('˜', 'n'),
        ('π', 'p'),
        ('®', 'r'),
        ('†', 't'),
        ('¨', 'u'),
        ('√', 'v'),
        ('∑', 'w'),
        ('≈', 'x'),
        ('Ω', 'z'),
        ('≤', ','),
        ('≥', '.'),
        ('÷', '/'),
        ('…', ';'),
        ('¡', '1'),
        ('£', '3'),
        ('§', '6'),
        ('ª', '9'),
        ('º', '0'),
    ];
    const LETTERS: &[(char, char)] = &[
        ('å', 'a'),
        ('ç', 'c'),
        ('ƒ', 'f'),
        ('©', 'g'),
        ('µ', 'm'),
        ('ø', 'o'),
        ('œ', 'q'),
        ('ß', 's'),
        ('¥', 'y'),
        ('æ', '\''),
    ];
    SYMBOLS
        .iter()
        .map(|&(s, k)| (s, k, false))
        .chain(LETTERS.iter().map(|&(s, k)| (s, k, true)))
        .find(|&(s, _, _)| s == c)
        .map(|(_, k, letter)| (k, letter))
}
/// Rewrite an Option symbol into the `Alt+key` the user meant. `typing`
/// keeps symbols that are real letters on other layouts as text.
pub fn option_as_alt(k: &mut ratatui::crossterm::event::KeyEvent, typing: bool) -> bool {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};
    let KeyCode::Char(c) = k.code else {
        return false;
    };
    if k.modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
    {
        return false;
    }
    match option_symbol(c) {
        Some((key, letter)) if !(typing && letter) => {
            k.code = KeyCode::Char(key);
            k.modifiers = KeyModifiers::ALT;
            true
        }
        _ => false,
    }
}
pub const fn mod_key() -> &'static str {
    "Ctrl"
}
pub const TABS: &str = "Ctrl+1..8  ";
pub fn platform_hint(text: &'static str) -> Cow<'static, str> {
    native(text, cfg!(target_os = "macos")).into()
}
#[test]
fn option_symbols() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    for (c, key) in [
        ('¡', '1'),
        ('™', '2'),
        ('£', '3'),
        ('∑', 'w'),
        ('π', 'p'),
        ('ß', 's'),
    ] {
        let mut k = KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        assert!(option_as_alt(&mut k, false), "{c}");
        assert_eq!(
            (k.code, k.modifiers),
            (KeyCode::Char(key), KeyModifiers::ALT)
        );
    }
    // Real letters on other layouts stay text while typing; symbols never do.
    let mut k = KeyEvent::new(KeyCode::Char('ß'), KeyModifiers::NONE);
    assert!(!option_as_alt(&mut k, true));
    assert_eq!(k.code, KeyCode::Char('ß'));
    let mut k = KeyEvent::new(KeyCode::Char('™'), KeyModifiers::NONE);
    assert!(option_as_alt(&mut k, true));
    let mut k = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
    assert!(!option_as_alt(&mut k, false));
}
#[test]
fn bindings() {
    assert_eq!(
        native("Cmd+N Ctrl+O F1 F4 F8 F12", true),
        "Opt+N Opt+O Opt+F1 Opt+F4 Opt+F8 F12"
    );
    assert_eq!(native("Cmd+N F1", false), "Ctrl+N F1");
}
use lowlvl_core::keymap::{ALT, CMD, CTRL, Key, KeyChord, SHIFT};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
/// Is this a key *press* (or repeat)? Releases are ignored.
pub fn is_press(k: &KeyEvent) -> bool {
    k.kind == KeyEventKind::Press
        || (k.kind == KeyEventKind::Repeat
            && matches!(
                k.code,
                KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::PageUp
                    | KeyCode::PageDown
                    | KeyCode::Backspace
                    | KeyCode::Delete
            ))
}

pub fn has_control(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::CONTROL)
        || (cfg!(target_os = "macos") && k.modifiers.contains(KeyModifiers::SUPER))
}

pub fn has_alt(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::ALT)
}

pub fn has_meta(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::META)
}

pub fn has_shift(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::SHIFT)
}

pub fn has_command(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::SUPER)
}

/// Map a crossterm key event to a keymap chord.
pub fn to_chord(k: &KeyEvent) -> Option<KeyChord> {
    let mut mods = 0u8;
    if k.modifiers.contains(KeyModifiers::CONTROL) {
        mods |= CTRL;
    }
    if has_alt(k) || has_meta(k) {
        mods |= ALT;
    }
    if has_shift(k) {
        mods |= SHIFT;
    }
    if has_command(k) {
        mods |= CMD;
    }
    let key = match k.code {
        KeyCode::Char(' ') => Key::Space,
        KeyCode::Char(c) => {
            if c.is_ascii_uppercase() {
                mods |= SHIFT;
            } else if !c.is_ascii_alphabetic() && mods & (CTRL | ALT | CMD) == 0 {
                // A shifted symbol (`?`, `+`) carries its own meaning.
                mods &= !SHIFT;
            }
            Key::Char(c.to_ascii_lowercase())
        }
        KeyCode::F(n) => Key::F(n),
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => {
            mods |= SHIFT;
            Key::Tab
        }
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Insert => Key::Insert,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        _ => return None,
    };
    Some(KeyChord { mods, key })
}

/// Printable character typed without Ctrl/Alt (AltGr on Windows reports both; allow it).
pub fn typed_char(k: &KeyEvent) -> Option<char> {
    let KeyCode::Char(c) = k.code else {
        return None;
    };
    let ctrl = has_control(k);
    let alt = has_alt(k);
    if has_command(k) {
        return None;
    }
    let altgr = ctrl && alt && cfg!(windows);
    if (ctrl || alt) && !altgr {
        return None;
    }
    (!c.is_control()).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, m)
    }

    #[test]
    fn command_is_a_control_fallback_on_macos() {
        let command = ev(KeyCode::Char('k'), KeyModifiers::SUPER);
        assert_eq!(has_control(&command), cfg!(target_os = "macos"));
        assert_eq!(to_chord(&command), Some(KeyChord::parse("cmd+k").unwrap()));
    }

    #[test]
    fn chords() {
        let c = |s: &str| KeyChord::parse(s).unwrap();
        assert_eq!(
            to_chord(&ev(KeyCode::Char('1'), KeyModifiers::CONTROL)),
            Some(c("ctrl+1"))
        );
        assert_eq!(
            to_chord(&ev(KeyCode::Char('3'), KeyModifiers::ALT)),
            Some(c("alt+3"))
        );
        assert_eq!(
            to_chord(&ev(
                KeyCode::Char('P'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(c("ctrl+shift+p"))
        );
        assert_eq!(
            to_chord(&ev(KeyCode::BackTab, KeyModifiers::SHIFT)),
            Some(c("shift+tab"))
        );
        assert_eq!(
            to_chord(&ev(KeyCode::Char('?'), KeyModifiers::SHIFT)),
            Some(KeyChord::new(0, Key::Char('?')))
        );
        assert_eq!(
            to_chord(&ev(KeyCode::F(8), KeyModifiers::NONE)),
            Some(c("f8"))
        );
        assert_eq!(
            to_chord(&ev(KeyCode::Char(','), KeyModifiers::CONTROL)),
            Some(c("ctrl+,"))
        );
    }

    #[test]
    fn typed() {
        assert_eq!(
            typed_char(&ev(KeyCode::Char('a'), KeyModifiers::NONE)),
            Some('a')
        );
        assert_eq!(
            typed_char(&ev(KeyCode::Char('A'), KeyModifiers::SHIFT)),
            Some('A')
        );
        assert_eq!(
            typed_char(&ev(KeyCode::Char('s'), KeyModifiers::CONTROL)),
            None
        );
        assert_eq!(
            typed_char(&ev(KeyCode::Char('é'), KeyModifiers::NONE)),
            Some('é')
        );
    }
}
