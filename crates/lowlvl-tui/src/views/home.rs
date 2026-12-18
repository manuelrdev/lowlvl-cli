// SPDX-License-Identifier: Apache-2.0
//! Window 1: the pinned Home page hub.

use crate::editor::view::clip;
use crate::style::Palette;
use lowlvl_core::keymap::{Action, Keymap};
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeAction {
    Act(Action),
    Recent(String),
}

#[derive(Debug, Clone)]
pub struct HomeItem {
    pub section: &'static str,
    pub label: String,
    pub badge: String,
    pub action: HomeAction,
}

/// Build the Home list. `recent` holds (path, badge) pairs.
pub fn items(recent: &[(String, String)]) -> Vec<HomeItem> {
    let act = |section, label: &str, a| HomeItem {
        section,
        label: label.into(),
        badge: String::new(),
        action: HomeAction::Act(a),
    };
    let mut v = vec![
        act("Create", "New Arduino Sketch", Action::NewSketch),
        act("Create", "New C/C++ Project", Action::NewProject),
        act("Create", "New Single C/C++ File", Action::NewFile),
        act("Open", "Open Project / Sketchbook…", Action::Open),
        act("Open", "Import platformio.ini…", Action::ImportPio),
    ];
    for (path, badge) in recent.iter().take(8) {
        v.push(HomeItem {
            section: "Recent",
            label: path.clone(),
            badge: badge.clone(),
            action: HomeAction::Recent(path.clone()),
        });
    }
    v.extend([
        act("Tools", "Boards Manager", Action::BoardsManager),
        act("Tools", "Library Manager", Action::LibraryManager),
        act("Tools", "Select Board & Port", Action::SelectBoardPort),
        act("Tools", "Serial Monitor", Action::SerialMonitor),
        act("Tools", "Serial Plotter", Action::SerialPlotter),
        act(
            "Tools",
            "Firmware Memory Inspector",
            Action::MemoryInspector,
        ),
        act("Tools", "Theme Picker", Action::ThemePicker),
        act("Tools", "Theme Creator / Duplicator", Action::ThemeCreator),
        act("Tools", "Download Theme", Action::ThemeDownload),
        act("Tools", "Environment Doctor", Action::Doctor),
        act("Tools", "Preferences", Action::Preferences),
        act("Help", "Keyboard Shortcuts", Action::KeyHelp),
        act("Help", "Check for Updates", Action::CheckUpdates),
        act("Help", "About, License & Disclaimer", Action::About),
    ]);
    v
}

pub struct HomeStatus {
    pub lines: Vec<(String, bool)>,
    pub enhanced_keys: bool,
}

pub fn render(
    f: &mut Frame,
    area: Rect,
    pal: &Palette,
    list: &[HomeItem],
    sel: usize,
    km: &Keymap,
    status: &HomeStatus,
) {
    let base = pal.base();
    f.render_widget(Block::default().style(base), area);
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);

    // left: actions
    let mut lines = vec![
        Line::from(Span::styled(
            " ▌lowlvl-cli",
            pal.fg(Slot::UiAccent).patch(pal.fg(Slot::UiTabActiveFg)),
        )),
        Line::from(Span::styled(
            " Arduino & C/C++ in your terminal",
            pal.fg(Slot::UiMuted),
        )),
        Line::from(""),
    ];
    let mut row_of_sel = 0usize;
    let mut last_section = "";
    let w = cols[0].width.saturating_sub(2) as usize;
    for (i, it) in list.iter().enumerate() {
        if it.section != last_section {
            if !last_section.is_empty() {
                lines.push(Line::from(""));
            }
            lines.push(Line::from(Span::styled(
                format!(" {}", it.section.to_uppercase()),
                pal.fg(Slot::UiMuted),
            )));
            last_section = it.section;
        }
        let hint = match &it.action {
            HomeAction::Act(a) => km
                .best_chord(*a, !status.enhanced_keys)
                .map(|c| c.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let right = if it.badge.is_empty() {
            hint
        } else {
            format!("[{}]", it.badge)
        };
        let label = clip(&it.label, w.saturating_sub(right.chars().count() + 6));
        let pad = w.saturating_sub(label.chars().count() + right.chars().count() + 4);
        let selected = i == sel;
        let st = if selected {
            pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiFg))
        } else {
            pal.fg(Slot::UiFg)
        };
        if selected {
            row_of_sel = lines.len();
        }
        lines.push(Line::from(vec![
            Span::styled(if selected { " ▸ " } else { "   " }, pal.fg(Slot::UiAccent)),
            Span::styled(format!("{label}{} ", " ".repeat(pad)), st),
            Span::styled(right, pal.fg(Slot::UiMuted)),
        ]));
    }
    let h = cols[0].height as usize;
    let scroll = row_of_sel.saturating_sub(h.saturating_sub(3)) as u16;
    f.render_widget(
        Paragraph::new(lines).style(base).scroll((scroll, 0)),
        cols[0],
    );

    // right: status
    let block = Block::default()
        .borders(Borders::LEFT)
        .border_type(BorderType::Plain)
        .border_style(pal.border(false))
        .style(base);
    let mut s = vec![Line::from(Span::styled(" STATUS", pal.fg(Slot::UiMuted)))];
    for (text, ok) in &status.lines {
        let (icon, st) = if *ok {
            ("●", pal.fg(Slot::UiAccent))
        } else {
            ("○", pal.fg(Slot::DiagWarning))
        };
        s.push(Line::from(vec![
            Span::styled(format!(" {icon} "), st),
            Span::styled(text.clone(), pal.fg(Slot::UiFg)),
        ]));
    }
    s.push(Line::from(""));
    s.push(Line::from(Span::styled(" KEYS", pal.fg(Slot::UiMuted))));
    for (k, what) in [
        (
            format!("{} / {}", km.hint(Action::FocusWindow(1)), "…9"),
            "switch windows",
        ),
        (km.hint(Action::CommandPalette), "command palette"),
        (km.hint(Action::Verify), "verify / compile"),
        (km.hint(Action::Upload), "upload / run"),
        (km.hint(Action::Quit), "quit"),
    ] {
        s.push(Line::from(vec![
            Span::styled(format!(" {k:<22}"), pal.fg(Slot::UiAccent)),
            Span::styled(what, pal.fg(Slot::UiFg)),
        ]));
    }
    if !status.enhanced_keys {
        s.push(Line::from(""));
        s.push(Line::from(Span::styled(
            " This terminal does not report Ctrl+digit or Ctrl+Shift keys: use Alt+1..9 and the Alt/F-key fallbacks.",
            pal.fg(Slot::DiagWarning),
        )));
    }
    f.render_widget(
        Paragraph::new(s).block(block).wrap(Wrap { trim: false }),
        cols[1],
    );
}
