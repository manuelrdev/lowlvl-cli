// SPDX-License-Identifier: Apache-2.0
//! Diagnostics store + presenters: bottom banner, toast card and drawer.
//! (Gutter icons and inline text are drawn by the editor view.)
//!
//! Every presenter reads the same ordered list and shares one cursor, so the
//! `(1/3)` counters agree across styles.

use crate::editor::view::{LineDiag, clip, display_width};
use crate::style::Palette;
use crate::widgets::fuzzy_score;
use lowlvl_core::config::DiagnosticStyle;
use lowlvl_core::diag::{Diagnostic, Severity, Source};
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Which producer a batch came from. Compiler output replaces the whole
/// project's compiler diagnostics; clangd replaces per file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    Build,
    Check,
    Lsp(PathBuf),
}

#[derive(Default)]
pub struct DiagStore {
    sets: BTreeMap<Origin, Vec<Diagnostic>>,
    merged: Vec<Diagnostic>,
    pub cursor: usize,
    pub banner_dismissed: bool,
    pub toast_until: Option<Instant>,
    pub toast_expanded: bool,
    pub drawer_open: bool,
    pub drawer_focused: bool,
    pub drawer_filter: String,
    pub drawer_sel: usize,
}

/// Canonical form used to compare compiler paths with editor paths.
pub fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

impl DiagStore {
    pub fn set(&mut self, origin: Origin, mut diags: Vec<Diagnostic>, toast_ms: u32) {
        // Bound retained diagnostics even for repeated failures from generated files.
        diags.truncate(256);
        diags.shrink_to_fit();
        if !self.sets.contains_key(&origin)
            && self.sets.len() >= 12
            && let Some(key) = self
                .sets
                .keys()
                .find(|k| matches!(k, Origin::Lsp(_)))
                .cloned()
        {
            self.sets.remove(&key);
        }
        for d in &mut diags {
            if let Some(p) = &d.path {
                d.path = Some(canon(p));
            }
        }
        let had_errors = diags.iter().any(|d| d.severity <= Severity::Warning);
        let is_build = !matches!(origin, Origin::Lsp(_));
        if diags.is_empty() {
            self.sets.remove(&origin);
        } else {
            self.sets.insert(origin, diags);
        }
        self.rebuild();
        if is_build {
            self.cursor = 0;
            self.banner_dismissed = false;
            self.drawer_sel = 0;
            if had_errors {
                self.toast_until =
                    Some(Instant::now() + Duration::from_millis(u64::from(toast_ms)));
                self.toast_expanded = false;
            }
        }
    }

    /// Drop build/check results (e.g. before a new build starts).
    pub fn clear_origin(&mut self, origin: &Origin) {
        self.sets.remove(origin);
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let mut all: Vec<Diagnostic> = self
            .sets
            .values()
            .flatten()
            .filter(|d| d.severity <= Severity::Warning)
            .cloned()
            .collect();
        all.sort_by(|a, b| {
            a.severity
                .cmp(&b.severity)
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| a.span.cmp(&b.span))
        });
        // clangd and the compiler often report the same problem; they differ
        // only in capitalisation. The sort is stable, so the build copy wins.
        all.dedup_by(|a, b| {
            a.path == b.path && a.span == b.span && a.message.eq_ignore_ascii_case(&b.message)
        });
        self.merged = all;
        if self.cursor >= self.merged.len() {
            self.cursor = 0;
        }
    }

    pub fn all(&self) -> &[Diagnostic] {
        &self.merged
    }

    pub fn current(&self) -> Option<&Diagnostic> {
        self.merged.get(self.cursor)
    }

    pub fn count(&self, s: Severity) -> usize {
        self.merged.iter().filter(|d| d.severity == s).count()
    }

    pub fn step(&mut self, forward: bool) -> Option<&Diagnostic> {
        if self.merged.is_empty() {
            return None;
        }
        let n = self.merged.len();
        self.cursor = if forward {
            (self.cursor + 1) % n
        } else {
            (self.cursor + n - 1) % n
        };
        self.banner_dismissed = false;
        self.merged.get(self.cursor)
    }

    /// Diagnostics for one file, projected to 0-based lines.
    pub fn for_file(&self, path: &Path) -> Vec<LineDiag> {
        let c = canon(path);
        self.merged
            .iter()
            .filter(|d| d.path.as_deref() == Some(c.as_path()))
            .filter_map(|d| {
                Some(LineDiag {
                    line: d.span?.line.saturating_sub(1) as usize,
                    severity: d.severity,
                    message: d.message.clone(),
                })
            })
            .collect()
    }

    pub fn error_count_for(&self, path: &Path) -> usize {
        let c = canon(path);
        self.merged
            .iter()
            .filter(|d| d.severity == Severity::Error && d.path.as_deref() == Some(c.as_path()))
            .count()
    }

    pub fn tick(&mut self) -> bool {
        if let Some(t) = self.toast_until
            && Instant::now() >= t
            && !self.toast_expanded
        {
            self.toast_until = None;
            return true;
        }
        false
    }

    pub fn banner_visible(&self, styles: &[DiagnosticStyle]) -> bool {
        styles.contains(&DiagnosticStyle::Banner)
            && !self.banner_dismissed
            && self.current().is_some()
    }

    /// Indexes into `all()` matching the drawer filter, best first.
    pub fn drawer_items(&self) -> Vec<usize> {
        let mut scored: Vec<(i64, usize)> = self
            .merged
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                if self.drawer_filter.is_empty() {
                    return Some((0, i));
                }
                let hay = format!("{} {}", d.location(), d.message);
                fuzzy_score(&self.drawer_filter, &hay).map(|s| (-s, i))
            })
            .collect();
        scored.sort();
        scored.into_iter().map(|(_, i)| i).collect()
    }
}

fn sev_slot(s: Severity) -> Slot {
    match s {
        Severity::Error => Slot::DiagError,
        Severity::Warning => Slot::DiagWarning,
        _ => Slot::DiagInfo,
    }
}

fn source_label(s: Source) -> &'static str {
    match s {
        Source::Compiler => "compiler",
        Source::Linker => "linker",
        Source::Clangd => "clangd",
        Source::ClangTidy => "clang-tidy",
        Source::Cppcheck => "cppcheck",
    }
}

/// `✖ ERROR [blink.ino:42:15] expected ';' … — [Enter: Jump | F8: Next (1/3) | Esc: Dismiss]`
pub fn render_banner(store: &DiagStore, f: &mut Frame, area: Rect, pal: &Palette) {
    let Some(d) = store.current() else { return };
    let (bg, fg) = if d.severity == Severity::Error {
        (Slot::DiagBannerErrorBg, Slot::DiagBannerErrorFg)
    } else {
        (Slot::DiagBannerWarningBg, Slot::DiagBannerWarningFg)
    };
    let st = pal.bg(bg).patch(pal.fg(fg));
    let label = if d.severity == Severity::Error {
        "ERROR"
    } else {
        "WARNING"
    };
    let (n, total) = (store.cursor + 1, store.all().len());
    let head = format!(" {} {label} [{}] ", d.severity.icon(), d.location());
    let width = area.width as usize;
    let message = d.message.replace('\n', " ");
    // Narrow windows get a shorter hint, then none, rather than a cut-off one.
    let hints = [
        format!("  —  [Enter: Jump | F8: Next ({n}/{total}) | Esc: Dismiss]"),
        format!("  · Enter jump · F8 next {n}/{total}"),
        String::new(),
    ];
    let wanted = display_width(&message).min(24);
    let hint = hints
        .iter()
        .find(|h| display_width(&head) + wanted + display_width(h) <= width)
        .cloned()
        .unwrap_or_default();
    let room = width.saturating_sub(display_width(&head) + display_width(&hint));
    let msg = clip(&message, room.max(8));
    let mut text = format!("{head}{msg}{hint}");
    text = clip(&text, width);
    let pad = width.saturating_sub(display_width(&text));
    text.push_str(&" ".repeat(pad));
    f.render_widget(Paragraph::new(Line::from(Span::styled(text, st))), area);
}

/// Corner card summarising the latest build; auto-dismisses unless expanded.
pub fn render_toast(store: &DiagStore, f: &mut Frame, screen: Rect, pal: &Palette) {
    if store.toast_until.is_none() && !store.toast_expanded {
        return;
    }
    let Some(first) = store.all().first() else {
        return;
    };
    let errors = store.count(Severity::Error);
    let warnings = store.count(Severity::Warning);
    let w = (screen.width / 2).clamp(30, 70).min(screen.width);
    let shown: Vec<&Diagnostic> = if store.toast_expanded {
        store.all().iter().take(8).collect()
    } else {
        vec![first]
    };
    let h = (shown.len() as u16 * 2 + 3).min(screen.height.saturating_sub(2));
    let area = Rect {
        x: screen.x + screen.width - w,
        y: screen.y + 1,
        width: w,
        height: h,
    };
    let title = format!(
        " {} {errors} errors · {warnings} warnings ",
        first.severity.icon()
    );
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(pal.fg(sev_slot(first.severity)))
        .title(Span::styled(title, pal.fg(sev_slot(first.severity))))
        .title_bottom(Span::styled(
            if store.toast_expanded {
                " Esc close "
            } else {
                " F7 expand "
            },
            pal.fg(Slot::UiMuted),
        ))
        .style(pal.base());
    let mut lines = Vec::new();
    for d in shown {
        lines.push(Line::from(Span::styled(
            format!("{} {}", d.severity.icon(), d.location()),
            pal.fg(sev_slot(d.severity)),
        )));
        lines.push(Line::from(Span::styled(
            format!("  {}", d.message),
            pal.fg(Slot::UiFg),
        )));
    }
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Bottom panel listing everything, with a fuzzy filter.
pub fn render_drawer(store: &DiagStore, f: &mut Frame, area: Rect, pal: &Palette) {
    let items = store.drawer_items();
    let title = format!(
        " Problems: {} errors, {} warnings {}",
        store.count(Severity::Error),
        store.count(Severity::Warning),
        if store.drawer_focused {
            std::borrow::Cow::Borrowed("· type to filter · Enter jump · Esc close ")
        } else {
            crate::platform_hint("· Primary+J focus ")
        }
    );
    let block = Block::default()
        .borders(Borders::TOP)
        .border_style(pal.border(store.drawer_focused))
        .title_style(pal.title(store.drawer_focused))
        .title(Span::styled(title, pal.fg(Slot::UiAccent)))
        .style(pal.base());
    let inner = block.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(block, area);
    if inner.height == 0 {
        return;
    }
    let mut lines = vec![Line::from(vec![
        Span::styled(" filter: ", pal.fg(Slot::UiMuted)),
        Span::styled(store.drawer_filter.clone(), pal.fg(Slot::UiFg)),
    ])];
    let visible = inner.height.saturating_sub(1) as usize;
    let sel = store.drawer_sel.min(items.len().saturating_sub(1));
    let start = sel.saturating_sub(visible.saturating_sub(1));
    for (row, &i) in items.iter().enumerate().skip(start).take(visible) {
        let d = &store.all()[i];
        let mut st = pal.fg(sev_slot(d.severity));
        if row == sel && store.drawer_focused {
            st = pal.selected(st);
        }
        let text = format!(
            "{}{} {:<24} {}  ({})",
            crate::widgets::mark(row == sel),
            d.severity.icon(),
            d.location(),
            d.message.replace('\n', " "),
            source_label(d.source)
        );
        lines.push(Line::from(Span::styled(
            clip(&text, inner.width as usize),
            st,
        )));
    }
    if items.is_empty() {
        lines.push(Line::from(Span::styled(
            "  no problems",
            pal.fg(Slot::UiMuted),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);
    if store.drawer_focused {
        let x = inner.x + 9 + display_width(&store.drawer_filter) as u16;
        if x < inner.x + inner.width {
            f.set_cursor_position((x, inner.y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lowlvl_core::diag::Span as DSpan;

    fn d(sev: Severity, path: &str, line: u32, msg: &str) -> Diagnostic {
        let mut x = Diagnostic::new(Source::Compiler, sev, msg);
        x.path = Some(path.into());
        x.span = Some(DSpan { line, col: Some(1) });
        x
    }

    #[test]
    fn merge_order_and_cursor() {
        let mut s = DiagStore::default();
        s.set(
            Origin::Build,
            vec![
                d(Severity::Warning, "/x/a.c", 3, "w"),
                d(Severity::Error, "/x/b.c", 1, "e"),
            ],
            1000,
        );
        assert_eq!(s.all()[0].message, "e");
        assert!(s.toast_until.is_some());
        s.set(
            Origin::Lsp("/x/a.c".into()),
            vec![d(Severity::Error, "/x/a.c", 9, "lsp")],
            1000,
        );
        assert_eq!(s.all().len(), 3);
        s.set(
            Origin::Lsp("/x/b.c".into()),
            vec![d(Severity::Error, "/x/b.c", 1, "E")],
            1000,
        );
        assert_eq!(s.all().len(), 3, "same problem from clangd is merged");
        s.clear_origin(&Origin::Lsp("/x/b.c".into()));
        // errors first, then by path: a.c (lsp) sorts before b.c (build)
        assert_eq!(s.all()[0].message, "lsp");
        assert_eq!(s.step(true).unwrap().message, "e");
        assert_eq!(s.step(false).unwrap().message, "lsp");
        assert_eq!(s.for_file(Path::new("/x/a.c")).len(), 2);
        s.set(Origin::Build, vec![], 1000);
        assert_eq!(s.all().len(), 1);
        assert!(s.banner_visible(&[DiagnosticStyle::Banner]));
        s.banner_dismissed = true;
        assert!(!s.banner_visible(&[DiagnosticStyle::Banner]));
    }

    #[test]
    fn drawer_filter() {
        let mut s = DiagStore::default();
        s.set(
            Origin::Build,
            vec![
                d(Severity::Error, "/x/blink.ino", 1, "expected ';'"),
                d(Severity::Error, "/x/main.cpp", 2, "undeclared foo"),
            ],
            0,
        );
        s.drawer_filter = "foo".into();
        let items = s.drawer_items();
        assert_eq!(items.len(), 1);
        assert_eq!(s.all()[items[0]].message, "undeclared foo");
    }
}
