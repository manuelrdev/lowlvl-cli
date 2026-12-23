// SPDX-License-Identifier: Apache-2.0
//! Interactive dependency list for the Environment Doctor.

use crate::editor::view::clip;
use crate::style::Palette;
use lowlvl_core::theme::Slot;
use lowlvl_engine::doctor::{Check, DoctorReport, Status};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use std::collections::BTreeSet;

pub struct DoctorView {
    pub report: Option<DoctorReport>,
    pub selected: usize,
    pub managed: BTreeSet<String>,
}

impl DoctorView {
    pub fn new() -> Self {
        Self {
            report: None,
            selected: 0,
            managed: BTreeSet::new(),
        }
    }

    pub fn select(&mut self, delta: isize) {
        let len = self.report.as_ref().map_or(0, |report| report.checks.len());
        if len > 0 {
            self.selected = (self.selected as isize + delta).clamp(0, len as isize - 1) as usize;
        }
    }

    pub fn selected_check(&self) -> Option<&Check> {
        self.report.as_ref()?.checks.get(self.selected)
    }

    pub fn render(&self, f: &mut Frame, area: Rect, pal: &Palette) {
        let base = pal.base();
        let Some(report) = &self.report else {
            f.render_widget(
                Paragraph::new("Checking tools and environment…").style(base),
                area,
            );
            return;
        };
        let header = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2),
                Constraint::Min(1),
                Constraint::Length(2),
            ])
            .split(area);
        let summary = format!(
            "Environment Doctor · {} · {} · {} checks",
            crate::terminal_env::name(),
            report.os.label(),
            report.checks.len()
        );
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                clip(&summary, area.width as usize),
                pal.fg(Slot::UiAccent),
            )))
            .style(base),
            header[0],
        );
        if area.width >= 95 {
            let columns = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(52),
                    Constraint::Length(1),
                    Constraint::Min(0),
                ])
                .split(header[1]);
            render_checks(f, columns[0], pal, report, self.selected, &self.managed);
            render_detail(f, columns[2], pal, self.selected_check());
        } else {
            render_checks(f, header[1], pal, report, self.selected, &self.managed);
        }
        let action = self.selected_check().map_or(
            "[↑/↓ or j/k] Select · [Esc] Back".to_string(),
            |check| {
                if !is_dependency(report, check) {
                    return "[↑/↓ or j/k] Select · [Esc] Back".to_string();
                }
                let operation = if check.status == Status::Ok {
                    if lowlvl_engine::doctor::install_plan(report.os, &check.id).is_some() {
                        "[Enter] Repair · [D] Uninstall if managed"
                    } else if self.managed.contains(&check.id) {
                        "[D] Uninstall"
                    } else {
                        "[System Managed]"
                    }
                } else if lowlvl_engine::doctor::install_plan(report.os, &check.id).is_some() {
                    "[Enter] Install · [D] Uninstall if managed"
                } else {
                    "[Manual fix in Details · D to uninstall if managed]"
                };
                format!("[↑/↓ or j/k] Select · {operation} · [Esc] Back")
            },
        );
        let footer = Block::default()
            .borders(Borders::TOP)
            .border_style(pal.border(false))
            .title_style(pal.title(false));
        f.render_widget(
            Paragraph::new(clip(&action, area.width.saturating_sub(2) as usize))
                .style(pal.fg(Slot::UiMuted))
                .block(footer),
            header[2],
        );
    }
}

pub fn is_dependency(report: &DoctorReport, check: &Check) -> bool {
    check.id == "cores"
        || report.toolchains.tools.contains_key(&check.id)
        || lowlvl_engine::toolchain::TOOLS
            .iter()
            .any(|tool| tool.id == check.id.as_str())
}

impl Default for DoctorView {
    fn default() -> Self {
        Self::new()
    }
}

/// Width of the widest action label, `[System Managed]` / `[Enter: Install]`.
const ACTION_SLOT: usize = 16;

/// Paths under the home folder as `~/…`: shorter, and the same as `--doctor`.
fn tilde_paths(text: &str) -> String {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let Some(home) = home.as_deref().and_then(|h| h.to_str()) else {
        return text.to_owned();
    };
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return text.to_owned();
    }
    let sep = std::path::MAIN_SEPARATOR;
    text.replace(&format!("{home}{sep}"), &format!("~{sep}"))
}

fn render_checks(
    f: &mut Frame,
    area: Rect,
    pal: &Palette,
    report: &DoctorReport,
    selected: usize,
    managed: &BTreeSet<String>,
) {
    let visible = area.height.saturating_sub(2) as usize;
    let start = selected.saturating_sub(visible.saturating_sub(1));
    let rows = report
        .checks
        .iter()
        .enumerate()
        .skip(start)
        .take(visible)
        .map(|(index, check)| {
            let (icon, style) = match check.status {
                Status::Ok => ("✔", pal.fg(Slot::UiAccent)),
                Status::Info => ("·", pal.fg(Slot::UiMuted)),
                Status::Warn => ("⚠", pal.fg(Slot::DiagWarning)),
                Status::Fail => ("✖", pal.fg(Slot::DiagError)),
            };
            let active = index == selected;
            let selected_style = pal.row(active, pal.base());
            let style = pal.row(active, style);
            let is_dependency = is_dependency(report, check);
            let action = if index != selected {
                String::new()
            } else if check.status == Status::Ok && is_dependency {
                if managed.contains(&check.id) {
                    "[D: Uninstall]"
                } else {
                    "[System Managed]"
                }
                .to_string()
            } else if is_dependency
                && check.status != Status::Ok
                && lowlvl_engine::doctor::install_plan(report.os, &check.id).is_some()
            {
                "[Enter: Install]".to_string()
            } else if is_dependency && check.status != Status::Ok {
                "[Manual]".to_string()
            } else {
                String::new()
            };
            let tag_width = crate::editor::view::display_width(check.status.tag());
            // Every row reserves the same action slot, so the status tags stay
            // in one column whichever row is selected (narrow panes drop it).
            let action_slot = if area.width >= 48 { ACTION_SLOT } else { 0 };
            let action = if action_slot == 0 {
                String::new()
            } else {
                let pad = action_slot.saturating_sub(crate::editor::view::display_width(&action));
                format!("{action}{}", " ".repeat(pad))
            };
            let suffix_width =
                2 + tag_width + 3 + if action_slot == 0 { 0 } else { action_slot + 2 };
            let title_width = (area.width.saturating_sub(4) as usize).saturating_sub(suffix_width);
            let title = clip(&check.title, title_width);
            let title_padding =
                title_width.saturating_sub(crate::editor::view::display_width(&title));
            Line::from(vec![
                Span::styled(format!("{}{icon} ", crate::widgets::mark(active)), style),
                Span::styled(title, selected_style),
                Span::styled(" ".repeat(title_padding + 2), selected_style),
                Span::styled(check.status.tag(), style),
                Span::styled(
                    if action_slot == 0 {
                        " ".to_string()
                    } else {
                        format!("  {action} ")
                    },
                    selected_style,
                ),
            ])
        })
        .collect::<Vec<_>>();
    f.render_widget(
        Paragraph::new(rows).block(
            Block::default()
                .title(" Dependencies ")
                .borders(Borders::ALL)
                .border_style(pal.border(false))
                .title_style(pal.title(false)),
        ),
        area,
    );
}

fn render_detail(f: &mut Frame, area: Rect, pal: &Palette, check: Option<&Check>) {
    let lines = check.map_or_else(
        || vec![Line::from("No dependency selected")],
        |check| {
            let mut lines = vec![
                Line::from(Span::styled(
                    &check.title,
                    pal.fg(Slot::UiAccent)
                        .add_modifier(ratatui::style::Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Version / binary path / check result",
                    pal.fg(Slot::UiAccent),
                )),
                Line::from(tilde_paths(&check.detail)),
            ];
            lines.push(Line::from(format!(
                "Status · {:?}   Host · {}",
                check.status,
                std::env::consts::OS
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "IDE impact",
                pal.fg(Slot::UiAccent),
            )));
            lines.push(Line::from(match check.id.as_str() {
                "cppcheck" | "clang-tidy" => "Static analysis for C/C++ source files",
                "clangd" => "Live diagnostics and navigation in the editor",
                "arduino-cli" => "Board discovery, sketch builds and upload",
                "clang-format" => "C/C++ formatting and format on save",
                "pio" | "platformio" => "PlatformIO projects and board environments",
                "git" => "Version control and source checkouts",
                "python" | "python3" => "Python-based tools and optional package runners",
                _ => "Environment dependency or local configuration check",
            }));
            if let Some(fix) = &check.fix {
                lines.push(Line::from(""));
                lines.push(Line::from("Suggested action:"));
                lines.extend(fix.lines().map(|line| Line::from(tilde_paths(line))));
            }
            lines
        },
    );
    f.render_widget(
        Paragraph::new(lines)
            .wrap(ratatui::widgets::Wrap { trim: false })
            .block(
                Block::default()
                    .title(" Details ")
                    .borders(Borders::ALL)
                    .border_style(pal.border(false))
                    .title_style(pal.title(false)),
            ),
        area,
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lowlvl_engine::doctor::Os;

    fn screen_at(view: &DoctorView, width: u16, height: u16) -> String {
        let reg = lowlvl_core::theme::ThemeRegistry::load(None);
        let pal = Palette::new(reg.resolve("Lowlvl Dark").0);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| view.render(frame, frame.area(), &pal))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn screen(view: &DoctorView) -> String {
        screen_at(view, 100, 16)
    }

    pub(crate) fn view() -> DoctorView {
        DoctorView {
            report: Some(DoctorReport {
                version: "0.3.0".into(),
                target: "test".into(),
                os: Os::MacOs,
                checks: ["config", "cppcheck"]
                    .into_iter()
                    .map(|id| {
                        let dependency = id == "cppcheck";
                        Check {
                            id: id.into(),
                            title: if dependency {
                                "cppcheck"
                            } else {
                                "Config file"
                            }
                            .into(),
                            status: if dependency { Status::Warn } else { Status::Ok },
                            detail: if dependency { "missing" } else { "loaded" }.into(),
                            fix: None,
                        }
                    })
                    .collect(),
                toolchains: Default::default(),
                ports: Vec::new(),
            }),
            selected: 0,
            managed: BTreeSet::new(),
        }
    }

    #[test]
    fn action_pills_only_apply_to_dependencies() {
        let view = view();
        let config = screen(&view);
        assert!(config.contains("Config file"));
        assert!(!config.contains("[Enter: Install]"));
        assert!(!config.contains("[Enter] Repair"));

        let mut view = view;
        view.selected = 1;
        let dependency = screen(&view);
        assert!(dependency.contains("[Enter: Install]"), "{dependency}");
    }

    #[test]
    fn arrow_selection_stays_within_report_rows() {
        let mut view = view();
        view.select(-1);
        assert_eq!(view.selected, 0);
        view.select(1);
        assert_eq!(view.selected, 1);
        view.select(1);
        assert_eq!(view.selected, 1);
        assert_eq!(
            view.selected_check().map(|check| check.id.as_str()),
            Some("cppcheck")
        );
    }

    #[test]
    fn selected_action_stays_inside_the_dependencies_column() {
        let mut view = view();
        view.selected = 1;
        for width in [95, 96, 100, 120, 160] {
            let screen = screen_at(&view, width, 20);
            let row = screen
                .lines()
                .find(|line| line.contains("[Enter: Install]"))
                .unwrap_or_else(|| panic!("action missing at width {width}:\n{screen}"));
            let action = row.find("[Enter: Install]").unwrap();
            let dependencies_border = row
                .match_indices('│')
                .nth(1)
                .map(|(index, _)| index)
                .unwrap_or_else(|| panic!("left pane border missing:\n{screen}"));
            assert!(
                action + "[Enter: Install]".len() < dependencies_border,
                "action collided with Details at width {width}:\n{row}"
            );
        }
    }

    #[test]
    fn status_tags_line_up_whichever_row_is_selected() {
        for selected in [0, 1] {
            let mut view = view();
            view.selected = selected;
            let screen = screen_at(&view, 120, 16);
            let col = |needle: &str| {
                screen
                    .lines()
                    .find(|l| l.contains(needle))
                    .and_then(|l| {
                        let tag = l.find(if needle.contains("Config file") {
                            "[ OK ]"
                        } else {
                            "[WARN]"
                        })?;
                        Some(l[..tag].chars().count())
                    })
                    .unwrap_or_else(|| panic!("row {needle} missing:\n{screen}"))
            };
            assert_eq!(
                col("✔ Config file"),
                col("⚠ cppcheck"),
                "selected {selected}:\n{screen}"
            );
        }
    }

    #[test]
    fn home_paths_are_shortened() {
        let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            tilde_paths(&format!("1.6.1 ({home}{sep}Developer{sep}bin)")),
            format!("1.6.1 (~{sep}Developer{sep}bin)")
        );
        assert_eq!(tilde_paths("/usr/bin/clang"), "/usr/bin/clang");
    }
}
