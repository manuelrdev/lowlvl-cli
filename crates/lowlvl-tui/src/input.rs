// SPDX-License-Identifier: Apache-2.0
//! Terminal input: a dedicated reader thread and crossterm → [`KeyChord`] mapping.

use crate::msg::AppEvent;
use lowlvl_core::keymap::{ALT, CMD, CTRL, Key, KeyChord, SHIFT};
use ratatui::crossterm::event::{self, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

/// Shared switches for the reader thread.
#[derive(Clone, Default)]
pub struct InputControl {
    /// While set, the thread stops reading (an external program owns the TTY).
    pub paused: Arc<AtomicBool>,
    pub stop: Arc<AtomicBool>,
}

/// Blocking reads happen on their own thread so the async loop never stalls.
pub fn spawn_reader(tx: UnboundedSender<AppEvent>, ctl: InputControl) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("lowlvl-input".into())
        .spawn(move || {
            while !ctl.stop.load(Ordering::Relaxed) {
                if ctl.paused.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
                match event::poll(Duration::from_millis(50)) {
                    Ok(true) => match event::read() {
                        Ok(ev) => {
                            if tx.send(AppEvent::Term(ev)).is_err() {
                                break;
                            }
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(50)),
                    },
                    Ok(false) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })
        .map(|_| ())
}

/// Is this a key *press* (or repeat)? Releases are ignored.
pub fn is_press(k: &KeyEvent) -> bool {
    matches!(k.kind, KeyEventKind::Press | KeyEventKind::Repeat)
}

/// Map a crossterm key event to a keymap chord.
pub fn to_chord(k: &KeyEvent) -> Option<KeyChord> {
    let mut mods = 0u8;
    if k.modifiers.contains(KeyModifiers::CONTROL) {
        mods |= CTRL;
    }
    if k.modifiers.contains(KeyModifiers::ALT) || k.modifiers.contains(KeyModifiers::META) {
        mods |= ALT;
    }
    if k.modifiers.contains(KeyModifiers::SHIFT) {
        mods |= SHIFT;
    }
    if k.modifiers.contains(KeyModifiers::SUPER) {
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
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    if k.modifiers.contains(KeyModifiers::SUPER) {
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
