// SPDX-License-Identifier: Apache-2.0
//! The `[Y] Yes, Install | [N] No, Cancel` prompt. Browsing and searching
//! never download anything: every library, board platform and package
//! install goes through this confirmation first.

use crate::app::App;
use crate::overlays::Overlay;
use crate::style::Palette;
use crate::views::manager::{ItemAction, ManagerKind};
use crate::workspace::Content;
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// What happens after `[Y]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallThen {
    Manager(ItemAction),
    /// Built-in lowlvl-cli package ids to download.
    Packages(Vec<String>),
    /// A board was plugged in: save it to My Boards and install (or
    /// restore) only the core it needs.
    MyBoard {
        board: Box<lowlvl_core::my_boards::MyBoard>,
        install: Option<String>,
        restore: Option<String>,
    },
    /// FreeRTOS kernel into `<LOWLVL_HOME>/rtos/freertos`.
    Freertos,
    /// Zephyr workspace for these catalog boards.
    Zephyr(Vec<String>),
    /// Portable C/C++ build tools (ids from `cpp::portable_tools`).
    CppPortable(Vec<String>),
}

/// `[Y] Yes, Add` when nothing downloads.
pub fn yes_label(then: &InstallThen) -> &'static str {
    match then {
        InstallThen::MyBoard {
            install: None,
            restore: None,
            ..
        } => "[Y] Yes, Add",
        _ => YES,
    }
}

pub const YES: &str = "[Y] Yes, Install";
pub const NO: &str = "[N] No, Cancel";
const WIDTH: u16 = 88;

fn area(screen: Rect, body: &[(String, String)]) -> Rect {
    let w = WIDTH.min(screen.width);
    let inner = w.saturating_sub(4) as usize;
    let rows: usize = body
        .iter()
        .map(|(k, v)| crate::catalog::wrap(v, inner.saturating_sub(k.len() + 3).max(10)).len())
        .sum();
    crate::widgets::centered(screen, w, (rows as u16 + 5).min(screen.height))
}

pub fn render(
    f: &mut Frame,
    screen: Rect,
    p: &Palette,
    title: &str,
    body: &[(String, String)],
    then: &InstallThen,
) {
    let yes = yes_label(then);
    let r = area(screen, body);
    crate::hover::modal(f, r);
    let block = crate::widgets::popup_block(title, p);
    let inner = block.inner(r);
    f.render_widget(block, r);
    let key_w = body.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    let value_w = (inner.width as usize).saturating_sub(key_w + 5).max(10);
    let mut lines = Vec::new();
    for (k, v) in body {
        for (i, row) in crate::catalog::wrap(v, value_w).into_iter().enumerate() {
            lines.push(Line::from(vec![
                Span::styled(
                    if i == 0 {
                        format!(" {k:<key_w$} : ")
                    } else {
                        " ".repeat(key_w + 4)
                    },
                    p.fg(Slot::UiMuted),
                ),
                Span::styled(row, p.fg(Slot::UiFg)),
            ]));
        }
    }
    f.render_widget(
        Paragraph::new(lines),
        Rect {
            height: inner.height.saturating_sub(2),
            ..inner
        },
    );
    let row = Rect::new(inner.x, r.bottom().saturating_sub(2), inner.width, 1);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw(" "),
            Span::styled(
                yes,
                p.bg(Slot::UiSelectionBg)
                    .patch(p.fg(Slot::UiOk))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("   "),
            Span::styled(NO, p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent))),
            Span::styled(
                if yes == YES {
                    "   Nothing downloads before Y."
                } else {
                    "   Nothing downloads."
                },
                p.fg(Slot::UiMuted),
            ),
        ])),
        row,
    );
}

/// Which button (if any) is under a click.
pub fn click(
    screen: Rect,
    body: &[(String, String)],
    then: &InstallThen,
    x: u16,
    y: u16,
) -> Option<KeyCode> {
    let yes_text = yes_label(then);
    let r = area(screen, body);
    if !r.contains((x, y).into()) {
        return None;
    }
    if y + 2 != r.bottom() {
        return None;
    }
    let yes = r.x + 2;
    let no = yes + yes_text.len() as u16 + 3;
    if (yes..yes + yes_text.len() as u16).contains(&x) {
        Some(KeyCode::Char('y'))
    } else if (no..no + NO.len() as u16).contains(&x) {
        Some(KeyCode::Char('n'))
    } else {
        None
    }
}

impl App {
    /// Ask before installing what the active manager has selected.
    pub(crate) fn ask_install(&mut self, action: ItemAction) {
        if matches!(action, ItemAction::None) {
            self.set_status("already installed", false);
            return;
        }
        let item = match &self.ws.active().content {
            Content::Manager(m) => m
                .selected()
                .filter(|i| i.action == action || matches!(action, ItemAction::Github(_)))
                .cloned(),
            _ => None,
        };
        let lib = matches!(&self.ws.active().content, Content::Manager(m) if m.kind == ManagerKind::Libraries);
        let meta = item.as_ref().and_then(|i| i.meta.as_deref().cloned());
        let (title, mut body) = match &action {
            ItemAction::InstallLibrary(spec) => {
                let (name, version) = spec.split_once('@').unwrap_or((spec, ""));
                let version = if version.is_empty() {
                    meta.as_ref()
                        .map(|m| m.version.clone())
                        .filter(|v| !v.contains(' '))
                        .unwrap_or_else(|| "latest".into())
                } else {
                    version.into()
                };
                let version = if version.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    format!("v{version}")
                } else {
                    version
                };
                (
                    format!("Install {name} ({version} · Arduino Library Registry)?"),
                    vec![
                        (
                            "Download from".into(),
                            "Arduino Library Registry (downloads.arduino.cc)".into(),
                        ),
                        ("Runs".into(), format!("arduino-cli lib install \"{spec}\"")),
                    ],
                )
            }
            ItemAction::Github(url) => (
                format!(
                    "Install {} (default branch · GitHub)?",
                    crate::views::manager::github(url).unwrap_or(url)
                ),
                vec![
                    ("Download from".into(), url.clone()),
                    (
                        "Runs".into(),
                        format!(
                            "git clone --depth 1 into {}",
                            self.package_root().join("libraries").display()
                        ),
                    ),
                ],
            ),
            ItemAction::Index(url, id) => (
                format!(
                    "Install {} ({} · 3rd-party)?",
                    meta.as_ref().map_or(id.as_str(), |m| m.name.as_str()),
                    meta.as_ref().map_or("latest", |m| m.version.as_str())
                ),
                vec![
                    ("Board index URL".into(), url.clone()),
                    (
                        "Runs".into(),
                        format!("arduino-cli core install {id} --additional-urls <url>"),
                    ),
                ],
            ),
            ItemAction::InstallPreset(i) => {
                let p = &lowlvl_engine::arduino_cli::BOARD_PRESETS[*i];
                (
                    format!("Install {} ({})?", p.label, p.platform),
                    vec![
                        (
                            "Download from".into(),
                            p.index_url
                                .unwrap_or("Arduino package index (downloads.arduino.cc)")
                                .into(),
                        ),
                        (
                            "Runs".into(),
                            format!("arduino-cli core install {}", p.platform),
                        ),
                    ],
                )
            }
            ItemAction::InstallPlatform(id) => (
                format!("Install {id} (latest · Arduino package index)?"),
                vec![
                    (
                        "Download from".into(),
                        "Arduino package index and the vendor's toolchain servers".into(),
                    ),
                    ("Runs".into(), format!("arduino-cli core install {id}")),
                ],
            ),
            ItemAction::Restore(p) => (
                format!("Restore {p}?"),
                vec![(
                    "Runs".into(),
                    format!("arduino-cli core uninstall, core install {p}, cache clean"),
                )],
            ),
            ItemAction::Remove(_) | ItemAction::None => return,
        };
        if let Some(m) = &meta {
            body.push(("Size".into(), m.footprint.clone()));
            body.push(("Dependencies".into(), m.dependencies.clone()));
            let adds = if lib {
                m.usage.first().cloned().unwrap_or_default()
            } else {
                m.usage.get(1).cloned().unwrap_or_default()
            };
            if !adds.is_empty() {
                body.push(("Adds".into(), adds));
            }
        }
        body.retain(|(_, v)| !v.trim().is_empty());
        self.overlays.push(Overlay::Install {
            title,
            body,
            then: InstallThen::Manager(action),
        });
    }

    pub(crate) fn install_key(
        &mut self,
        title: String,
        body: Vec<(String, String)>,
        then: InstallThen,
        k: &KeyEvent,
    ) -> Option<Overlay> {
        match k.code {
            KeyCode::Char('y' | 'Y') => {
                match then {
                    InstallThen::Manager(action) => self.manager_install(action),
                    InstallThen::Packages(ids) => self.install_packages(ids),
                    InstallThen::MyBoard {
                        board,
                        install,
                        restore,
                    } => self.my_board_confirmed(*board, install, restore),
                    t @ (InstallThen::Freertos
                    | InstallThen::Zephyr(_)
                    | InstallThen::CppPortable(_)) => self.rtos_install(t),
                }
                None
            }
            KeyCode::Char('n' | 'N') | KeyCode::Esc => {
                if let InstallThen::MyBoard { board, .. } = &then {
                    self.my_board_declined(&board.fqbn);
                } else {
                    self.set_status("Install cancelled. Nothing was downloaded.", false);
                }
                None
            }
            _ => Some(Overlay::Install { title, body, then }),
        }
    }
}
