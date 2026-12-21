// SPDX-License-Identifier: Apache-2.0
//! Editor rendering: gutter (diagnostic icons + line numbers), syntax
//! colors, selection, cursor line, inline diagnostic text and the find bar.

use super::Editor;
use crate::style::Palette;
use lowlvl_core::diag::Severity;
use lowlvl_core::lex::TokenKind;
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthChar;

/// A diagnostic projected onto a line of the open file (0-based line).
#[derive(Debug, Clone)]
pub struct LineDiag {
    pub line: usize,
    pub severity: Severity,
    pub message: String,
}

pub struct ViewOpts<'a> {
    pub diags: &'a [LineDiag],
    pub syntax: bool,
    pub gutter_icons: bool,
    pub inline_text: bool,
    pub focused: bool,
    /// Breakpoint column (C/C++ and RTOS files, or while debugging).
    pub breakpoints: Option<&'a [usize]>,
    /// Line where the debugger stopped (0-based).
    pub exec_line: Option<usize>,
}

impl ViewOpts<'_> {
    /// Width of the icon column left of the line numbers.
    pub fn icon_width(&self) -> u16 {
        if self.gutter_icons || self.breakpoints.is_some() {
            2
        } else {
            0
        }
    }
}

fn char_width(c: char, col: usize, tab: usize) -> usize {
    if c == '\t' {
        tab - col % tab
    } else {
        c.width().unwrap_or(0)
    }
}

/// Display column of char index `col` in `line`.
pub fn display_col(line: &str, col: usize, tab: usize) -> usize {
    let mut w = 0;
    for c in line.chars().take(col) {
        w += char_width(c, w, tab);
    }
    w
}

fn severity_slot(s: Severity) -> Slot {
    match s {
        Severity::Error => Slot::DiagError,
        Severity::Warning => Slot::DiagWarning,
        _ => Slot::DiagInfo,
    }
}

pub fn render(ed: &mut Editor, f: &mut Frame, area: Rect, pal: &Palette, opts: &ViewOpts) {
    if area.width < 4 || area.height == 0 {
        return;
    }
    let find_rows = match &ed.find {
        Some(fs) if fs.replace_mode => 2,
        Some(_) => 1,
        None => 0,
    }
    .min(area.height.saturating_sub(1));
    let text_area = Rect {
        height: area.height - find_rows,
        ..area
    };
    let tab = ed.tab_width.max(1);

    let n_lines = ed.len_lines();
    let digits = n_lines.to_string().len().max(3) as u16;
    let icon_w: u16 = opts.icon_width();
    let gutter_w = (icon_w + digits + 1).min(text_area.width.saturating_sub(1));
    let text_w = (text_area.width - gutter_w) as usize;
    ed.view_height = text_area.height as usize;

    // Keep the cursor visible horizontally and vertically.
    ed.scroll_to_cursor();
    let (cur_line, cur_col) = ed.cursor_line_col();
    let cur_disp = display_col(&ed.line(cur_line), cur_col, tab);
    if cur_disp < ed.scroll_left {
        ed.scroll_left = cur_disp;
    } else if cur_disp >= ed.scroll_left + text_w.max(1) {
        ed.scroll_left = cur_disp + 1 - text_w.max(1);
    }

    let base = pal.base();
    let selection = ed.selection();
    let sel_style = pal.bg(Slot::UiSelectionBg);
    let cur_line_style = pal.bg(Slot::UiCursorLineBg);
    let mut lines: Vec<Line> = Vec::with_capacity(text_area.height as usize);

    for row in 0..text_area.height as usize {
        let i = ed.scroll_top + row;
        if i >= n_lines {
            lines.push(Line::from(Span::styled(
                " ".repeat(text_area.width as usize),
                base,
            )));
            continue;
        }
        let is_cur = i == cur_line;
        let line_text = ed.line(i).to_string();
        let tokens = ed.tokens(i);
        let line_start = ed.rope().line_to_char(i);
        let worst = opts
            .diags
            .iter()
            .filter(|d| d.line == i)
            .min_by_key(|d| d.severity);

        let mut spans: Vec<Span> = Vec::new();
        // gutter
        if icon_w > 0 {
            let bp = opts.breakpoints.is_some_and(|b| b.contains(&i));
            let (icon, st) = match worst {
                _ if opts.exec_line == Some(i) => (
                    if bp { "●▶" } else { " ▶" }.to_string(),
                    pal.fg(Slot::DiagWarning),
                ),
                _ if bp => ("● ".to_string(), pal.fg(Slot::DiagError)),
                Some(d) if opts.gutter_icons => (
                    format!("{} ", d.severity.icon()),
                    pal.fg(severity_slot(d.severity)),
                ),
                _ => ("  ".to_string(), base),
            };
            spans.push(Span::styled(icon, base.patch(st)));
        }
        let num_style = if is_cur {
            pal.fg(Slot::UiLineNumberActive)
        } else {
            pal.fg(Slot::UiLineNumber)
        };
        spans.push(Span::styled(
            format!("{:>w$} ", i + 1, w = digits as usize),
            base.patch(num_style),
        ));

        // text with per-char styles
        let row_base = if is_cur {
            base.patch(cur_line_style)
        } else {
            base
        };
        let mut tok_iter = tokens.iter().peekable();
        let mut disp = 0usize;
        let mut used = 0usize;
        let mut run = String::new();
        let mut run_style = row_base;
        for (ci, (bi, c)) in line_text.char_indices().enumerate() {
            while tok_iter.peek().is_some_and(|t| t.end <= bi) {
                tok_iter.next();
            }
            let kind = tok_iter.peek().filter(|t| t.start <= bi).map(|t| t.kind);
            let mut st = row_base;
            if let Some(k) = kind
                && opts.syntax
                && k != TokenKind::Whitespace
            {
                st = st.patch(pal.token(k));
            }
            let pos = line_start + ci;
            if selection.is_some_and(|(s, e)| pos >= s && pos < e) {
                st = st.patch(sel_style);
            }
            let w = char_width(c, disp, tab);
            let start = disp;
            disp += w;
            if start < ed.scroll_left {
                continue;
            }
            if used + w > text_w {
                break;
            }
            used += w;
            let shown: String = if c == '\t' {
                " ".repeat(w)
            } else {
                c.to_string()
            };
            if st != run_style && !run.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut run), run_style));
            }
            run_style = st;
            run.push_str(&shown);
        }
        // a selected newline shows as one highlighted cell
        let nl_pos = line_start + line_text.chars().count();
        if selection.is_some_and(|(s, e)| nl_pos >= s && nl_pos < e)
            && used < text_w
            && disp >= ed.scroll_left
        {
            if run_style != row_base.patch(sel_style) && !run.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut run), run_style));
            }
            run_style = row_base.patch(sel_style);
            run.push(' ');
            used += 1;
        }
        if !run.is_empty() {
            spans.push(Span::styled(run, run_style));
        }

        // inline virtual text
        let mut remaining = text_w.saturating_sub(used);
        if opts.inline_text
            && let Some(d) = worst
            && remaining > 6
        {
            let msg = format!("  {} {}", d.severity.icon(), d.message.replace('\n', " "));
            let clipped: String = clip(&msg, remaining);
            remaining -= display_width(&clipped);
            let icon_style = row_base.patch(pal.fg(severity_slot(d.severity)));
            let txt_style = row_base.patch(pal.fg(Slot::DiagInlineText));
            let (head, tail) = clipped.split_at(
                clipped
                    .char_indices()
                    .nth(4)
                    .map_or(clipped.len(), |(b, _)| b),
            );
            spans.push(Span::styled(head.to_string(), icon_style));
            spans.push(Span::styled(tail.to_string(), txt_style));
        }
        if remaining > 0 {
            spans.push(Span::styled(" ".repeat(remaining), row_base));
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines), text_area);

    if opts.focused && ed.find.is_none() {
        let row = cur_line.saturating_sub(ed.scroll_top);
        let x = text_area.x + gutter_w + (cur_disp - ed.scroll_left) as u16;
        if row < text_area.height as usize && x < text_area.x + text_area.width {
            f.set_cursor_position((x, text_area.y + row as u16));
        }
    }

    if find_rows > 0 {
        render_find_bar(
            ed,
            f,
            Rect {
                y: area.y + area.height - find_rows,
                height: find_rows,
                ..area
            },
            pal,
            opts.focused,
        );
    }
}

fn render_find_bar(ed: &Editor, f: &mut Frame, area: Rect, pal: &Palette, focused: bool) {
    let Some(fs) = &ed.find else { return };
    let bar = pal.bg(Slot::UiStatusBg).patch(pal.fg(Slot::UiStatusFg));
    let accent = bar.patch(pal.fg(Slot::UiAccent));
    let case = if fs.case_sensitive { "Aa" } else { "aa" };
    let mut rows = vec![Line::from(vec![
        Span::styled(" Find: ", accent),
        Span::styled(fs.query.clone(), bar),
        Span::styled(
            format!(
                "   [{case} {}+C] Enter next · Shift+Enter prev{} · Esc close  {}",
                crate::keybindings::ALT_LABEL,
                if fs.replace_mode {
                    " · Tab switch"
                } else {
                    ""
                },
                fs.message.as_deref().unwrap_or("")
            ),
            bar.patch(pal.fg(Slot::UiMuted)),
        ),
    ])];
    if fs.replace_mode {
        rows.push(Line::from(vec![
            Span::styled(" Replace: ", accent),
            Span::styled(fs.replacement.clone(), bar),
            Span::styled(
                crate::platform_hint("   Enter replace · Alt+A replace all"),
                bar.patch(pal.fg(Slot::UiMuted)),
            ),
        ]));
    }
    f.render_widget(Paragraph::new(rows).style(bar), area);
    if focused {
        let (label, text, row) = if fs.field == 1 && fs.replace_mode {
            (" Replace: ", &fs.replacement, 1)
        } else {
            (" Find: ", &fs.query, 0)
        };
        let x = area.x + (label.len() + display_width(text)) as u16;
        if x < area.x + area.width {
            f.set_cursor_position((x, area.y + row));
        }
    }
}

pub fn display_width(s: &str) -> usize {
    s.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// Clip to at most `w` display cells, adding `…` when cut.
pub fn clip(s: &str, w: usize) -> String {
    if display_width(s) <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if used + cw + 1 > w {
            break;
        }
        used += cw;
        out.push(c);
    }
    out.push('…');
    out
}

/// Style helper for callers that only need a plain base style.
pub fn plain(pal: &Palette) -> Style {
    pal.base()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns() {
        assert_eq!(display_col("\tab", 1, 4), 4);
        assert_eq!(display_col("a\tb", 2, 4), 4);
        assert_eq!(display_col("日本", 1, 4), 2);
        assert_eq!(clip("hello world", 6), "hello…");
        assert_eq!(clip("hi", 6), "hi");
    }
}
