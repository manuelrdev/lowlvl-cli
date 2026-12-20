// SPDX-License-Identifier: Apache-2.0
//! Build / run output window with an input line for running programs.

use crate::editor::view::clip;
use crate::style::Palette;
use crate::widgets::LineInput;
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::collections::VecDeque;

const MAX_LINES: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Normal,
    Error,
    Info,
    Success,
}

pub struct OutputView {
    pub progress: super::progress::TaskProgressView,
    pub title: String,
    lines: VecDeque<(String, LineKind)>,
    /// Lines scrolled up from the bottom (0 = follow).
    pub scroll_back: usize,
    pub input: LineInput,
    /// A running program accepts stdin.
    pub accepts_input: bool,
    pub job: Option<u64>,
    pub busy: bool,
    view_height: usize,
}

impl OutputView {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            progress: Default::default(),
            title: title.into(),
            lines: VecDeque::new(),
            scroll_back: 0,
            input: LineInput::default(),
            accepts_input: false,
            job: None,
            busy: false,
            view_height: 10,
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.progress = Default::default();
        self.scroll_back = 0;
    }

    pub fn push(&mut self, text: impl Into<String>, kind: LineKind) {
        let text: String = text.into();
        for l in text.split('\n') {
            // Strip control characters (except tab) that could corrupt the terminal.
            let clean: String = l
                .chars()
                .map(|c| if c == '\t' { ' ' } else { c })
                .filter(|c| !c.is_control())
                .take(4096)
                .collect();
            if self.busy {
                self.progress.observe(&clean);
            }
            let progress = |s: &str| {
                s.contains('%') && (s.contains("pages") || (s.contains('[') && s.contains(']')))
            };
            if progress(&clean) && self.lines.back().is_some_and(|(s, _)| progress(s)) {
                self.lines.pop_back();
            }
            self.lines.push_back((clean, kind));
            while self.lines.len() > MAX_LINES {
                self.lines.pop_front();
            }
        }
        if self.scroll_back > 0 {
            self.scroll_back += 1;
        }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn scroll(&mut self, delta: isize) {
        let max = self.lines.len().saturating_sub(self.view_height);
        self.scroll_back = (self.scroll_back as isize + delta).clamp(0, max as isize) as usize;
    }

    pub fn page(&self) -> isize {
        self.view_height.max(2) as isize - 1
    }

    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|(l, _)| l.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn render(
        &mut self,
        f: &mut Frame,
        area: Rect,
        pal: &Palette,
        focused: bool,
        spinner: &str,
    ) {
        let area =
            if self.job.is_some() && area.height >= 14 && area.width >= 32 && !self.accepts_input {
                self.progress
                    .draw(f, Rect { height: 9, ..area }, pal, &self.title);
                Rect {
                    y: area.y + 9,
                    height: area.height - 9,
                    ..area
                }
            } else {
                area
            };
        let input_rows = u16::from(self.accepts_input);
        let body = Rect {
            height: area.height.saturating_sub(input_rows + 1),
            ..area
        };
        self.view_height = body.height as usize;
        let base = pal.base();
        let header = format!(
            " {} {}{}",
            self.title,
            if self.busy { spinner } else { "" },
            if self.scroll_back > 0 {
                "  (scrolled, End to follow)".to_string()
            } else {
                String::new()
            }
        );
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                clip(&header, area.width as usize),
                pal.fg(Slot::UiAccent),
            )))
            .style(base),
            Rect { height: 1, ..area },
        );
        let body = Rect {
            y: body.y + 1,
            ..body
        };
        let total = self.lines.len();
        let h = body.height as usize;
        let end = total.saturating_sub(self.scroll_back);
        let start = end.saturating_sub(h);
        let lines: Vec<Line> = self
            .lines
            .range(start..end)
            .map(|(t, k)| {
                let st = match k {
                    LineKind::Normal => pal.fg(Slot::UiFg),
                    LineKind::Error => pal.fg(Slot::DiagError),
                    LineKind::Info => pal.fg(Slot::UiMuted),
                    LineKind::Success => pal.fg(Slot::UiAccent),
                };
                Line::from(Span::styled(clip(t, body.width as usize), st))
            })
            .collect();
        f.render_widget(Paragraph::new(lines).style(base), body);
        if input_rows == 1 {
            let row = Rect {
                y: area.y + area.height - 1,
                height: 1,
                ..area
            };
            let prompt = "stdin › ";
            f.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(prompt, pal.fg(Slot::UiAccent)),
                    Span::styled(self.input.text.clone(), pal.fg(Slot::UiFg)),
                ]))
                .style(pal.bg(Slot::UiStatusBg)),
                row,
            );
            if focused {
                let x = row.x + prompt.chars().count() as u16 + self.input.cursor_col() as u16;
                if x < row.x + row.width {
                    f.set_cursor_position((x, row.y));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_upload_progress() {
        let mut o = OutputView::new("Upload");
        for i in 1..=5 {
            o.push(format!("[===] {i}% ({i}/13 pages)"), LineKind::Normal);
        }
        assert_eq!(o.len(), 1);
        assert!(o.text().contains("5/13"));
    }
    #[test]
    fn ring_and_sanitising() {
        let mut o = OutputView::new("Build");
        for i in 0..(MAX_LINES + 50) {
            o.push(format!("l{i}"), LineKind::Normal);
        }
        assert_eq!(o.len(), MAX_LINES);
        o.clear();
        o.push("a\x1b[31mb\x07c", LineKind::Error);
        assert_eq!(o.text(), "a[31mbc");
    }
}
