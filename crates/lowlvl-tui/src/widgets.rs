// SPDX-License-Identifier: Apache-2.0
//! Small reusable UI pieces: fuzzy matching, a single-line text input,
//! centered popups and selectable lists.

use crate::editor::view::{clip, display_width};
use crate::input::{has_control, typed_char};
use crate::style::Palette;
use lowlvl_core::theme::Slot;
use ratatui::Frame;
#[cfg(test)]
use ratatui::crossterm::event::KeyModifiers;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

/// Subsequence fuzzy match. Higher is better; `None` means no match.
pub fn fuzzy_score(needle: &str, hay: &str) -> Option<i64> {
    if needle.is_empty() {
        return Some(0);
    }
    let hay_l: Vec<char> = hay.to_lowercase().chars().collect();
    let mut score = 0i64;
    let mut pos = 0usize;
    let mut prev: Option<usize> = None;
    for nc in needle.to_lowercase().chars() {
        if nc == ' ' {
            continue;
        }
        let found = hay_l[pos..].iter().position(|&c| c == nc)? + pos;
        score += 10;
        if prev.is_some_and(|p| p + 1 == found) {
            score += 15; // consecutive
        }
        if found == 0 || !hay_l[found - 1].is_alphanumeric() {
            score += 20; // word start
        }
        score -= (found - pos) as i64;
        prev = Some(found);
        pos = found + 1;
    }
    Some(score - hay_l.len() as i64 / 8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputResult {
    Changed,
    Moved,
    Submit,
    Cancel,
    Ignored,
}

/// Single-line text field.
#[derive(Debug, Clone, Default)]
pub struct LineInput {
    pub text: String,
    cursor: usize,
}

impl LineInput {
    pub fn click_col(&mut self, col: usize) {
        self.cursor = self
            .text
            .chars()
            .scan(0, |width, c| {
                *width += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
                Some(*width)
            })
            .take_while(|w| *w <= col)
            .count();
    }
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.chars().count();
        Self { text, cursor }
    }

    pub fn set(&mut self, text: impl Into<String>) {
        *self = Self::new(text);
    }

    fn byte(&self, ci: usize) -> usize {
        self.text
            .char_indices()
            .nth(ci)
            .map_or(self.text.len(), |(b, _)| b)
    }

    pub fn insert_str(&mut self, s: &str) {
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        let b = self.byte(self.cursor);
        self.text.insert_str(b, &clean);
        self.cursor += clean.chars().count();
    }

    pub fn handle(&mut self, k: &KeyEvent) -> InputResult {
        if let Some(c) = typed_char(k) {
            self.insert_str(&c.to_string());
            return InputResult::Changed;
        }
        let ctrl = has_control(k);
        match k.code {
            KeyCode::Enter => InputResult::Submit,
            KeyCode::Esc => InputResult::Cancel,
            KeyCode::Backspace if self.cursor > 0 => {
                let (a, b) = (self.byte(self.cursor - 1), self.byte(self.cursor));
                self.text.replace_range(a..b, "");
                self.cursor -= 1;
                InputResult::Changed
            }
            KeyCode::Delete if self.cursor < self.text.chars().count() => {
                let (a, b) = (self.byte(self.cursor), self.byte(self.cursor + 1));
                self.text.replace_range(a..b, "");
                InputResult::Changed
            }
            KeyCode::Left if self.cursor > 0 => {
                self.cursor -= 1;
                InputResult::Moved
            }
            KeyCode::Right if self.cursor < self.text.chars().count() => {
                self.cursor += 1;
                InputResult::Moved
            }
            KeyCode::Home => {
                self.cursor = 0;
                InputResult::Moved
            }
            KeyCode::End => {
                self.cursor = self.text.chars().count();
                InputResult::Moved
            }
            KeyCode::Char('u') if ctrl => {
                self.text.clear();
                self.cursor = 0;
                InputResult::Changed
            }
            _ => InputResult::Ignored,
        }
    }

    /// Display column of the cursor.
    pub fn cursor_col(&self) -> usize {
        display_width(&self.text.chars().take(self.cursor).collect::<String>())
    }
}

/// A rect of `w`×`h` centred in `r` (clamped).
pub fn centered(r: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(r.width);
    let h = h.min(r.height);
    Rect {
        x: r.x + (r.width - w) / 2,
        y: r.y + (r.height - h) / 2,
        width: w,
        height: h,
    }
}

pub fn popup_block<'a>(title: &'a str, pal: &Palette) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(pal.border(true))
        .title(Span::styled(format!(" {title} "), pal.fg(Slot::UiAccent)))
        .style(pal.base())
}

/// Marker in front of a list row; both forms are two columns wide.
pub fn mark(selected: bool) -> &'static str {
    if selected { "▸ " } else { "  " }
}

/// First visible row that keeps `sel` inside a list of `height` rows.
pub fn scroll_to(sel: usize, height: usize) -> usize {
    (sel + 1).saturating_sub(height.max(1))
}

/// Render a popup with an input line on top and a selectable list below.
pub struct ListPopup<'a, S = String> {
    pub title: &'a str,
    pub input: Option<&'a LineInput>,
    pub items: &'a [(S, S)],
    pub selected: usize,
    pub footer: &'a str,
}

impl<S: AsRef<str>> ListPopup<'_, S> {
    pub fn render(&self, f: &mut Frame, area: Rect, pal: &Palette) {
        crate::hover::modal(f, area);
        let block = popup_block(self.title, pal).title_bottom(Span::styled(
            format!(" {} ", self.footer),
            pal.fg(Slot::UiMuted),
        ));
        let inner = block.inner(area);
        f.render_widget(block, area);
        let mut lines = Vec::new();
        let mut list_rows = inner.height as usize;
        if let Some(inp) = self.input {
            lines.push(Line::from(vec![
                Span::styled("› ", pal.fg(Slot::UiAccent)),
                Span::styled(inp.text.clone(), pal.fg(Slot::UiFg)),
            ]));
            list_rows = list_rows.saturating_sub(1);
            let x = inner.x + 2 + inp.cursor_col() as u16;
            if x < inner.x + inner.width {
                f.set_cursor_position((x, inner.y));
            }
        }
        let sel = self.selected.min(self.items.len().saturating_sub(1));
        let start = sel.saturating_sub(list_rows.saturating_sub(1));
        let w = inner.width as usize;
        for (i, (label, hint)) in self.items.iter().enumerate().skip(start).take(list_rows) {
            let (label, hint) = (label.as_ref(), hint.as_ref());
            let hint_w = display_width(hint);
            let label_c = clip(label, w.saturating_sub(hint_w + 4));
            let pad = w.saturating_sub(display_width(&label_c) + hint_w + 3);
            let text = format!("{}{label_c}{}{hint} ", mark(i == sel), " ".repeat(pad));
            let st = pal.row(i == sel, pal.fg(Slot::UiFg));
            lines.push(Line::from(Span::styled(text, st)));
        }
        if !self.items.is_empty() {
            let top = inner.y + u16::from(self.input.is_some());
            crate::hover::rows(Rect::new(
                inner.x,
                top,
                inner.width,
                inner.bottom().saturating_sub(top),
            ));
        }
        if self.items.is_empty() {
            lines.push(Line::from(Span::styled(
                "  (nothing here)",
                pal.fg(Slot::UiMuted),
            )));
        }
        f.render_widget(Paragraph::new(lines), inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy() {
        assert!(
            fuzzy_score("svmn", "Serial Monitor").is_none()
                || fuzzy_score("srmon", "Serial Monitor").is_some()
        );
        assert!(
            fuzzy_score("smon", "Serial Monitor").unwrap()
                > fuzzy_score("smon", "Show sketch folder monitor").unwrap_or(i64::MIN)
        );
        assert!(fuzzy_score("xyz", "Verify").is_none());
        assert_eq!(fuzzy_score("", "x"), Some(0));
    }

    #[test]
    fn line_input_editing() {
        let mut i = LineInput::new("héllo");
        i.handle(&KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(i.text, "héll");
        i.handle(&KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
        i.handle(&KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(i.text, "xhéll");
        assert_eq!(
            i.handle(&KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            InputResult::Submit
        );
        i.insert_str("a\nb");
        assert_eq!(i.text, "xabhéll");
    }
}
