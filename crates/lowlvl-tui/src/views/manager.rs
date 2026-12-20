// SPDX-License-Identifier: Apache-2.0
//! Boards Manager and Library Manager windows (backed by arduino-cli).

use crate::editor::view::{clip, display_width};
use crate::style::Palette;
use crate::widgets::LineInput;
use lowlvl_core::keymap::OPTION_MODIFIER;
use lowlvl_core::theme::Slot;
use lowlvl_engine::arduino_cli::{BOARD_PRESETS, InstalledPlatform, LibraryInfo};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerKind {
    Boards,
    Libraries,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemAction {
    InstallPreset(usize),
    InstallPlatform(String),
    InstallLibrary(String),
    None,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub label: String,
    pub detail: String,
    pub installed: Option<String>,
    pub action: ItemAction,
}

pub struct ManagerView {
    pub kind: ManagerKind,
    pub query: LineInput,
    pub last_query: String,
    pub items: Vec<Item>,
    pub sel: usize,
    pub busy: bool,
    pub message: String,
    pub installed_platforms: Vec<InstalledPlatform>,
    pub installed_libs: Vec<LibraryInfo>,
}

impl ManagerView {
    pub fn new(kind: ManagerKind) -> Self {
        let mut m = Self {
            kind,
            query: LineInput::default(),
            last_query: String::new(),
            items: Vec::new(),
            sel: 0,
            busy: true,
            message: "loading…".into(),
            installed_platforms: Vec::new(),
            installed_libs: Vec::new(),
        };
        m.show_installed();
        m
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            ManagerKind::Boards => "Boards Manager",
            ManagerKind::Libraries => "Library Manager",
        }
    }

    /// Default listing: installed platforms only (search reaches the full
    /// index and the ★ presets), or installed libraries.
    pub fn show_installed(&mut self) {
        self.items.clear();
        match self.kind {
            ManagerKind::Boards => {
                for p in &self.installed_platforms {
                    let preset = BOARD_PRESETS.iter().position(|x| x.platform == p.id);
                    self.items.push(Item {
                        label: match preset {
                            Some(i) => format!("★ {}", BOARD_PRESETS[i].label),
                            None => p.name.clone(),
                        },
                        detail: p.id.clone(),
                        installed: Some(p.installed.clone()),
                        action: match preset {
                            Some(i) => ItemAction::InstallPreset(i),
                            None => ItemAction::InstallPlatform(p.id.clone()),
                        },
                    });
                }
            }
            ManagerKind::Libraries => {
                for l in &self.installed_libs {
                    self.items.push(Item {
                        label: l.name.clone(),
                        detail: l.sentence.clone(),
                        installed: Some(l.version.clone()),
                        action: ItemAction::None,
                    });
                }
            }
        }
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
    }

    /// Leave search: clear the query and give the result list's memory back.
    pub fn clear_search(&mut self) {
        self.query.set("");
        self.last_query.clear();
        self.items = Vec::new();
        self.show_installed();
        self.items.shrink_to_fit();
        self.message.clear();
    }

    pub fn set_platform_results(&mut self, list: Vec<InstalledPlatform>) {
        let q = self.last_query.to_lowercase();
        // one-click presets matching the search come first
        let presets: Vec<Item> = BOARD_PRESETS
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                !q.is_empty() && (p.label.to_lowercase().contains(&q) || p.platform.contains(&q))
            })
            .map(|(i, p)| Item {
                label: format!("★ {}", p.label),
                detail: p.platform.to_string(),
                installed: self
                    .installed_platforms
                    .iter()
                    .find(|x| x.id == p.platform)
                    .map(|x| x.installed.clone()),
                action: ItemAction::InstallPreset(i),
            })
            .collect();
        let rest = list
            .into_iter()
            .filter(|p| !presets.iter().any(|x| x.detail == p.id))
            .map(|p| {
                let inst = self
                    .installed_platforms
                    .iter()
                    .find(|x| x.id == p.id)
                    .map(|x| x.installed.clone());
                Item {
                    label: format!("{}  {}", p.name, p.latest),
                    detail: p.id.clone(),
                    installed: inst,
                    action: ItemAction::InstallPlatform(p.id),
                }
            });
        let rest: Vec<Item> = rest.collect();
        self.items = presets.into_iter().chain(rest).collect();
        self.sel = 0;
    }

    pub fn set_library_results(&mut self, list: Vec<LibraryInfo>) {
        self.items = list
            .into_iter()
            .take(100)
            .map(|l| {
                let inst = self
                    .installed_libs
                    .iter()
                    .find(|x| x.name == l.name)
                    .map(|x| x.version.clone());
                Item {
                    label: format!("{}  {}", l.name, l.version),
                    detail: l.sentence,
                    installed: inst,
                    action: ItemAction::InstallLibrary(if l.version.is_empty() {
                        l.name
                    } else {
                        format!("{}@{}", l.name, l.version)
                    }),
                }
            })
            .collect();
        self.sel = 0;
    }

    pub fn selected(&self) -> Option<&Item> {
        self.items.get(self.sel)
    }

    pub fn render(
        &mut self,
        f: &mut Frame,
        area: Rect,
        pal: &Palette,
        focused: bool,
        spinner: &str,
    ) {
        let border = ratatui::widgets::Block::bordered()
            .border_style(pal.border(focused))
            .title(" Manager ");
        let inside = border.inner(area);
        f.render_widget(border, area);
        let area = inside;
        let base = pal.base();
        let w = area.width as usize;
        let help = match self.kind {
            ManagerKind::Boards => {
                "type to search platforms · Enter search / install · ★ one-click presets"
            }
            ManagerKind::Libraries => &format!(
                "type to search libraries · Enter search / install · {OPTION_MODIFIER}+H insert #include"
            ),
        };
        let mut lines = vec![
            Line::from(vec![
                Span::styled(format!(" {} ", self.title()), pal.fg(Slot::UiAccent)),
                Span::styled(
                    format!(" {} {}", if self.busy { spinner } else { "" }, self.message),
                    pal.fg(Slot::UiMuted),
                ),
            ]),
            Line::from(vec![
                Span::styled(" search › ", pal.fg(Slot::UiAccent)),
                Span::styled(self.query.text.clone(), pal.fg(Slot::UiFg)),
            ]),
            Line::from(Span::styled(
                clip(&format!(" {help}"), w),
                pal.fg(Slot::UiMuted),
            )),
        ];
        let list_h = area.height.saturating_sub(3) as usize;
        let start = self.sel.saturating_sub(list_h.saturating_sub(1));
        for (i, it) in self.items.iter().enumerate().skip(start).take(list_h) {
            let badge = match &it.installed {
                Some(v) if !v.is_empty() => format!("[installed {v}]"),
                Some(_) => "[installed]".to_string(),
                None => {
                    if self.kind == ManagerKind::Boards {
                        "[Install Core]".into()
                    } else {
                        "[Install]".into()
                    }
                }
            };
            let badge = if self.kind == ManagerKind::Libraries && w > 64 {
                format!("{badge}  [Include in Sketch]")
            } else {
                badge
            };
            let left = format!(" {}  — {}", it.label, it.detail);
            let room = w.saturating_sub(display_width(&badge) + 2);
            let left = clip(&left, room);
            let pad = w.saturating_sub(display_width(&left) + display_width(&badge) + 1);
            let st = if i == self.sel {
                pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiFg))
            } else {
                pal.fg(Slot::UiFg)
            };
            lines.push(Line::from(vec![
                Span::styled(format!("{left}{}", " ".repeat(pad)), st),
                Span::styled(format!("{badge} "), st.patch(pal.fg(Slot::UiAccent))),
            ]));
        }
        if self.items.is_empty() && !self.busy {
            lines.push(Line::from(Span::styled(
                match self.kind {
                    ManagerKind::Boards => "  no platforms installed — press / or type a name, then Enter, to search the full index",
                    ManagerKind::Libraries => "  nothing to show — type a search and press Enter",
                },
                pal.fg(Slot::UiMuted),
            )));
        }
        f.render_widget(Paragraph::new(lines).style(base), area);
        if focused {
            let x = area.x + 10 + self.query.cursor_col() as u16;
            if x < area.x + area.width && area.height > 1 {
                f.set_cursor_position((x, area.y + 1));
            }
        }
    }
}
