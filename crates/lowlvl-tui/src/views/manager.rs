// SPDX-License-Identifier: Apache-2.0
//! Boards Manager and Library Manager windows (backed by arduino-cli).

use crate::editor::view::clip;
use crate::style::Palette;
use crate::widgets::LineInput;
use lowlvl_core::theme::Slot;
use lowlvl_engine::arduino_cli::{BOARD_PRESETS, InstalledPlatform, LibraryInfo};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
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
    Github(String),
    Remove(String),
    /// Reinstall a platform whose chip SDKs were pruned (`vendor:arch@version`).
    Restore(String),
    Index(String, String),
    None,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub label: String,
    pub detail: String,
    pub installed: Option<String>,
    pub action: ItemAction,
    /// Structured Details (libraries, 3rd-party platforms).
    pub meta: Option<Box<crate::catalog::Meta>>,
}

impl Item {
    pub(crate) fn new(
        label: String,
        detail: String,
        installed: Option<String>,
        action: ItemAction,
    ) -> Self {
        Self {
            label,
            detail,
            installed,
            action,
            meta: None,
        }
    }
    /// The library or platform name without the version suffix.
    pub fn name(&self) -> &str {
        self.meta.as_ref().map_or_else(
            || self.label.split("  ").next().unwrap_or(""),
            |m| m.name.as_str(),
        )
    }
    pub fn source(&self) -> crate::catalog::Source {
        use crate::catalog::Source;
        match (&self.action, &self.meta) {
            (ItemAction::Github(_), _) => Source::Github,
            (_, Some(m)) => m.source,
            (ItemAction::Index(..), _) => Source::ThirdParty,
            _ => Source::ArduinoIndex,
        }
    }
}

pub struct ManagerView {
    pub kind: ManagerKind,
    pub catalog: Vec<Platform>,
    pub boards: Vec<lowlvl_engine::arduino_cli::BoardMatch>,
    pub ports: Vec<String>,
    pub port: usize,
    pub all_ports: bool,
    pub source: usize,
    pub details: bool,
    pub offset: usize,
    pub searching: bool,
    pub typing: bool,
    pub form: Option<usize>,
    pub fields: [LineInput; 8],
    pub home: std::path::PathBuf,
    pub query: LineInput,
    pub last_query: String,
    pub items: Vec<Item>,
    pub sel: usize,
    pub busy: bool,
    pub message: String,
    pub installed_platforms: Vec<InstalledPlatform>,
    pub installed_libs: Vec<LibraryInfo>,
    /// Registry metadata for installed and starter libraries (by name).
    pub known: std::collections::HashMap<String, lowlvl_engine::library_index::LibraryMeta>,
    /// When typing stops, the registry search runs (debounced).
    pub search_due: Option<std::time::Instant>,
    /// Clickable areas from the last frame: section switcher and Details actions.
    pub switch_hits: Vec<(Rect, u8)>,
    pub action_hits: Vec<(Rect, char)>,
    /// Boards Manager header and footer buttons (`\n` Enter, `\x1b` Esc).
    pub hits: Vec<(Rect, char)>,
    /// Boards Manager opens on My Boards; `[A]` shows every platform.
    pub mine: bool,
    pub my: lowlvl_core::my_boards::MyBoards,
    /// `(port, fqbn)` of identified boards plugged in now.
    pub connected: Vec<(String, String)>,
    /// Installed size per platform (`vendor:arch`).
    pub footprint: std::collections::HashMap<String, u64>,
}

impl ManagerView {
    pub fn new(kind: ManagerKind) -> Self {
        let mut m = Self {
            kind,
            catalog: vec![],
            boards: vec![],
            ports: vec![],
            port: 0,
            all_ports: false,
            source: 0,
            details: false,
            offset: 0,
            searching: false,
            typing: false,
            form: None,
            fields: Default::default(),
            home: Default::default(),
            query: LineInput::default(),
            last_query: String::new(),
            items: Vec::new(),
            sel: 0,
            busy: true,
            message: "loading…".into(),
            installed_platforms: Vec::new(),
            installed_libs: Vec::new(),
            known: Default::default(),
            search_due: None,
            switch_hits: Vec::new(),
            action_hits: Vec::new(),
            hits: Vec::new(),
            mine: kind == ManagerKind::Boards,
            my: Default::default(),
            connected: Vec::new(),
            footprint: Default::default(),
        };
        m.refresh();
        m
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            ManagerKind::Boards => "Boards Manager",
            ManagerKind::Libraries => "Library & Package Manager",
        }
    }

    /// Default listing: presets + installed platforms, or installed libraries.
    pub fn show_installed(&mut self) {
        use crate::catalog::{STARTER, Source, library_meta};
        self.items.clear();
        if self.my_view() {
            for b in &self.my.boards {
                let platform = lowlvl_core::my_boards::platform_of(&b.fqbn).unwrap_or_default();
                let inst = self
                    .installed_platforms
                    .iter()
                    .find(|x| x.id == platform)
                    .map(|x| x.installed.clone());
                let action = if inst.is_some() {
                    ItemAction::None
                } else {
                    ItemAction::InstallPlatform(platform)
                };
                self.items
                    .push(Item::new(b.name.clone(), b.fqbn.clone(), inst, action));
            }
            self.sel = self.sel.min(self.items.len().saturating_sub(1));
            return;
        }
        match self.kind {
            ManagerKind::Boards => {
                for (i, p) in BOARD_PRESETS.iter().enumerate() {
                    let inst = self
                        .installed_platforms
                        .iter()
                        .find(|x| x.id == p.platform)
                        .map(|x| x.installed.clone());
                    self.items.push(Item::new(
                        format!("★ {}", p.label),
                        p.platform.to_string(),
                        inst,
                        ItemAction::InstallPreset(i),
                    ));
                }
                for p in &self.catalog {
                    if !BOARD_PRESETS.iter().any(|x| x.platform == p.id)
                        && !self.installed_platforms.iter().any(|x| x.id == p.id)
                    {
                        self.items.push(Item::new(
                            format!("{}  {}", p.name, p.version),
                            p.id.clone(),
                            None,
                            ItemAction::InstallPlatform(p.id.clone()),
                        ));
                    }
                }
                for b in &self.boards {
                    let Some((id, _)) = b.fqbn.rsplit_once(':') else {
                        continue;
                    };
                    if !self.items.iter().any(|i| i.detail == id)
                        && !self.installed_platforms.iter().any(|i| i.id == id)
                    {
                        self.items.push(Item::new(
                            id.into(),
                            id.into(),
                            None,
                            ItemAction::InstallPlatform(id.into()),
                        ));
                    }
                }
                for p in &self.installed_platforms {
                    if BOARD_PRESETS.iter().any(|x| x.platform == p.id) {
                        continue;
                    }
                    self.items.push(Item::new(
                        p.name.clone(),
                        p.id.clone(),
                        Some(p.installed.clone()),
                        ItemAction::InstallPlatform(p.id.clone()),
                    ));
                }
                // 3rd-party board support: lookup only, installed after [Y].
                if self.searching {
                    for t in crate::catalog::third_party() {
                        let installed = self
                            .installed_platforms
                            .iter()
                            .find(|x| x.id == t.id)
                            .map(|x| x.installed.clone());
                        if let Some(item) = self.items.iter_mut().find(|i| i.detail == t.id) {
                            item.meta = Some(Box::new(t.meta()));
                            continue;
                        }
                        let mut item = Item::new(
                            t.name.clone(),
                            t.id.clone(),
                            installed,
                            ItemAction::Index(t.url.clone(), t.id.clone()),
                        );
                        item.meta = Some(Box::new(t.meta()));
                        self.items.push(item);
                    }
                }
            }
            ManagerKind::Libraries => {
                for l in &self.installed_libs {
                    let mut item = Item::new(
                        l.name.clone(),
                        l.sentence.clone(),
                        Some(l.version.clone()),
                        ItemAction::InstallLibrary(l.name.clone()),
                    );
                    item.meta = Some(Box::new(match self.known.get(&l.name) {
                        Some(k) => library_meta(k),
                        None => match STARTER.iter().find(|s| s.name == l.name) {
                            Some(s) => s.meta(),
                            None => crate::catalog::Meta {
                                name: l.name.clone(),
                                summary: l.sentence.clone(),
                                version: l.version.clone(),
                                usage_title: "Usage",
                                usage: vec![format!("#include <{}.h>", l.name.replace(' ', "_"))],
                                ..Default::default()
                            },
                        },
                    }));
                    self.items.push(item);
                }
            }
        }
        if self.kind == ManagerKind::Libraries {
            if let Ok(entries) = std::fs::read_dir(self.home.join("libraries")) {
                for entry in entries.flatten().take(128) {
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if path.is_symlink() {
                        continue;
                    }
                    let file = path.join(".git/config");
                    if file.metadata().is_ok_and(|m| m.len() < 65536)
                        && let Ok(config) = std::fs::read_to_string(file)
                        && let Some(url) =
                            config.lines().find_map(|l| l.trim().strip_prefix("url = "))
                        && github(url).ok() == Some(name.as_str())
                    {
                        let url = url.trim_end_matches(".git");
                        let mut item = Item::new(
                            name.clone(),
                            format!("{url}\n#include <{name}.h>"),
                            Some("local".into()),
                            ItemAction::Github(url.into()),
                        );
                        item.meta = Some(Box::new(crate::catalog::Meta {
                            name: name.clone(),
                            source: Source::Github,
                            summary: "Cloned from GitHub into your lowlvl-cli libraries folder."
                                .into(),
                            author: url.split('/').nth(3).unwrap_or("").into(),
                            category: "Local Git clone".into(),
                            version: "default branch".into(),
                            footprint: "On-demand · 0 MB idle RAM".into(),
                            url: url.into(),
                            usage_title: "Usage",
                            usage: vec![format!("#include <{name}.h>")],
                            ..Default::default()
                        }));
                        self.items.push(item);
                    }
                }
            }
            for s in STARTER {
                if self.items.iter().any(|i| i.name() == s.name) {
                    continue;
                }
                let mut item = Item::new(
                    s.name.into(),
                    s.summary.into(),
                    None,
                    ItemAction::InstallLibrary(s.name.into()),
                );
                item.meta = Some(Box::new(match self.known.get(s.name) {
                    Some(k) => library_meta(k),
                    None => s.meta(),
                }));
                self.items.push(item);
            }
        }
        if self.kind == ManagerKind::Boards && !self.searching && self.query.text.is_empty() {
            self.items.retain(|i| i.installed.is_some());
        }
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
    }

    /// Showing My Boards (not searching, not browsing every platform).
    pub fn my_view(&self) -> bool {
        self.kind == ManagerKind::Boards
            && self.mine
            && !self.searching
            && self.query.text.is_empty()
    }

    /// Port and connection text for a saved board.
    pub fn connection(&self, fqbn: &str) -> Option<&str> {
        self.connected
            .iter()
            .find(|(_, f)| f.eq_ignore_ascii_case(fqbn))
            .map(|(p, _)| p.as_str())
    }

    pub fn set_platform_results(&mut self, list: Vec<InstalledPlatform>) {
        if !self.searching {
            return;
        }
        self.items = list
            .into_iter()
            .map(|p| {
                let inst = self
                    .installed_platforms
                    .iter()
                    .find(|x| x.id == p.id)
                    .map(|x| x.installed.clone());
                let mut item = Item::new(
                    format!("{}  {}", p.name, p.latest),
                    p.id.clone(),
                    inst,
                    ItemAction::InstallPlatform(p.id.clone()),
                );
                item.meta = crate::catalog::third_party()
                    .iter()
                    .find(|t| t.id == p.id)
                    .map(|t| Box::new(t.meta()));
                item
            })
            .collect();
        let q = self.query.text.clone();
        for t in crate::catalog::third_party() {
            if t.matches(&q) && !self.items.iter().any(|i| i.detail == t.id) {
                let mut item = Item::new(
                    t.name.clone(),
                    t.id.clone(),
                    None,
                    ItemAction::Index(t.url.clone(), t.id.clone()),
                );
                item.meta = Some(Box::new(t.meta()));
                self.items.push(item);
            }
        }
        self.sel = 0;
    }

    /// Full-registry matches (best first, at most 100) below the local list.
    pub fn set_library_results(&mut self, list: Vec<lowlvl_engine::library_index::LibraryMeta>) {
        let q = self.query.text.clone();
        self.show_installed();
        self.filter();
        for l in list.into_iter().take(100) {
            if let Some(item) = self.items.iter_mut().find(|i| i.name() == l.name) {
                item.meta = Some(Box::new(crate::catalog::library_meta(&l)));
                continue;
            }
            let inst = self
                .installed_libs
                .iter()
                .find(|x| x.name == l.name)
                .map(|x| x.version.clone());
            let mut item = Item::new(
                format!("{}  {}", l.name, l.version),
                l.sentence.clone(),
                inst,
                ItemAction::InstallLibrary(if l.version.is_empty() {
                    l.name.clone()
                } else {
                    format!("{}@{}", l.name, l.version)
                }),
            );
            item.meta = Some(Box::new(crate::catalog::library_meta(&l)));
            self.items.push(item);
        }
        self.query.set(&q);
        self.sel = 0;
        self.offset = 0;
    }

    /// Search the full registry once typing pauses (lookup only).
    pub fn schedule_search(&mut self) {
        self.search_due = (self.query.text.trim().chars().count() >= 2)
            .then(|| std::time::Instant::now() + std::time::Duration::from_millis(350));
        if self.query.text.trim().is_empty() {
            self.last_query.clear();
        }
    }

    pub fn selected(&self) -> Option<&Item> {
        self.items.get(self.sel)
    }

    pub fn archive_clone(&mut self, url: &str) -> Result<(), String> {
        let name = github(url)?;
        let src = self.home.join("libraries").join(name);
        if src.is_symlink() || !src.join(".git").is_dir() {
            return Err("Only local Git clones can be archived".into());
        }
        let dir = self.home.join("removed-libraries");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(format!("{}-{}", name, lowlvl_engine::updater::now_secs()));
        if dest.exists() {
            return Err("Archive already exists".into());
        }
        std::fs::rename(src, &dest).map_err(|e| e.to_string())?;
        self.refresh();
        self.message = format!("Removed. Backup: {}", dest.display());
        Ok(())
    }
    pub fn filter(&mut self) {
        let q = self.query.text.to_lowercase();
        let compact = crate::identity::flat(&q);
        self.items.retain(|i| {
            let github = matches!(i.action, ItemAction::Github(_));
            let source = match self.source {
                1 => i.installed.is_some(),
                2 => !github,
                3 => github,
                _ => true,
            };
            source
                && (q.is_empty()
                    || crate::identity::XIAO.iter().any(|(n, f)| {
                        f.starts_with(&format!("{}:", i.detail))
                            && !compact.is_empty()
                            && crate::identity::flat(n).contains(&compact)
                    })
                    || i.label.to_lowercase().contains(&q)
                    || i.detail.to_lowercase().contains(&q)
                    || i.meta.as_ref().is_some_and(|m| {
                        format!(
                            "{} {} {} {}",
                            m.summary,
                            m.author,
                            m.category,
                            m.usage.join(" ")
                        )
                        .to_lowercase()
                        .contains(&q)
                    })
                    || self.catalog.iter().any(|p| {
                        p.id == i.detail
                            && p.boards.iter().any(|b| b.name.to_lowercase().contains(&q))
                    })
                    || self.boards.iter().any(|b| {
                        b.fqbn.starts_with(&format!("{}:", i.detail))
                            && b.name.to_lowercase().contains(&q)
                    }))
        });
        self.sel = 0;
        self.offset = 0;
    }
    pub fn exit_search(&mut self) {
        self.typing = false;
        self.searching = false;
        self.query = LineInput::default();
        self.last_query.clear();
        self.catalog = Vec::new();
        self.details = false;
        self.items = Vec::new();
        self.refresh();
    }
    pub fn refresh(&mut self) {
        self.show_installed();
        self.filter();
    }
    pub fn included(&self) -> Vec<&lowlvl_engine::arduino_cli::BoardMatch> {
        let Some(i) = self.selected() else {
            return Vec::new();
        };
        let prefix = format!("{}:", i.detail);
        self.boards
            .iter()
            .filter(|b| b.fqbn.starts_with(&prefix))
            .collect()
    }
    pub fn begin_import(&mut self) {
        self.form = Some(0);
        self.typing = false;
        self.fields = Default::default();
        self.fields[1].set(&self.query.text);
        self.fields[7].set("115200");
    }
    pub fn input(&mut self) -> &mut LineInput {
        if let Some(n) = self.form {
            &mut self.fields[n]
        } else {
            &mut self.query
        }
    }
    pub fn render(
        &mut self,
        f: &mut Frame,
        area: Rect,
        pal: &Palette,
        _focused: bool,
        spinner: &str,
    ) {
        use ratatui::{
            layout::{Constraint, Layout},
            widgets::{Block, Wrap},
        };
        let lib = self.kind == ManagerKind::Libraries;
        let [top, body, foot] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Fill(1),
            Constraint::Length(2),
        ])
        .areas(area);
        let [left, right] =
            Layout::horizontal([Constraint::Percentage(43), Constraint::Fill(1)]).areas(body);
        self.switch_hits.clear();
        self.action_hits.clear();
        self.hits.clear();
        let row0 = Rect { height: 1, ..top };
        let row1 = Rect {
            y: top.y + 1,
            height: 1,
            ..top
        };
        let mut cursor_x = None;
        if lib {
            let (hits, x) = crate::catalog::switcher(f, row0, 1, pal);
            self.switch_hits = hits;
            let searching = self.busy && self.search_due.is_none() && !self.last_query.is_empty();
            let search = format!(
                "  [/] Search {}{}",
                self.query.text,
                if searching {
                    "   Searching registry…"
                } else {
                    ""
                }
            );
            cursor_x = Some(x + 13 + self.query.cursor_col() as u16);
            f.render_widget(
                Paragraph::new(search).style(pal.fg(Slot::UiAccent)),
                Rect {
                    x,
                    width: row0.right().saturating_sub(x),
                    ..row0
                },
            );
            f.render_widget(
                Paragraph::new(format!(
                    " [F] Source  {}    [G] Install From GitHub URL    Tab / ←→ / 1 · 2 · 3 switch section",
                    ["All", "Installed", "Arduino Index", "GitHub"][self.source]
                ))
                .style(pal.fg(Slot::UiMuted)),
                row1,
            );
        } else {
            let mine = self.my_view();
            let query = if self.searching || !self.query.text.is_empty() {
                format!("Search: {}", self.query.text)
            } else {
                "Search Any Board".into()
            };
            let port = self
                .ports
                .get(self.port)
                .map_or("auto", String::as_str)
                .to_string();
            let rows: [Vec<(String, char)>; 2] = [
                vec![
                    (
                        format!(
                            " Boards Manager · {}",
                            if mine {
                                "My Boards"
                            } else if self.searching {
                                "Search"
                            } else {
                                "All Platforms"
                            }
                        ),
                        '\0',
                    ),
                    (
                        if mine {
                            "[A] Browse All Platform Boards".into()
                        } else {
                            "[A] My Boards".into()
                        },
                        'a',
                    ),
                    (format!("[/] {query}"), '/'),
                ],
                vec![
                    (" [+ Import Custom Board]".into(), '+'),
                    ("[C] Clean Storage".into(), 'c'),
                    (format!("[P] Port {port}"), 'p'),
                    (
                        format!(
                            "[T] Show all ports [{}]",
                            if self.all_ports { "x" } else { " " }
                        ),
                        't',
                    ),
                ],
            ];
            for (n, row) in rows.iter().enumerate() {
                let line = if n == 0 { row0 } else { row1 };
                let mut x = line.x;
                let mut spans = Vec::new();
                for (label, key) in row {
                    let w = label.chars().count() as u16;
                    if *key != '\0' {
                        crate::hover::button(Rect::new(x, line.y, w, 1));
                        self.hits.push((Rect::new(x, line.y, w, 1), *key));
                    }
                    if *key == '/' {
                        cursor_x = Some(x + 12 + self.query.cursor_col() as u16);
                    }
                    spans.push(ratatui::text::Span::styled(
                        label.clone(),
                        if *key == '\0' {
                            pal.fg(Slot::UiAccent)
                                .add_modifier(ratatui::style::Modifier::BOLD)
                        } else {
                            pal.fg(Slot::UiAccent)
                        },
                    ));
                    spans.push(ratatui::text::Span::raw("    "));
                    x += w + 4;
                }
                f.render_widget(Paragraph::new(Line::from(spans)), line);
            }
        }
        let installed = format!(" Installed Platforms ({}) ", self.installed_platforms.len());
        let block = |title: String, active| {
            Block::bordered()
                .title(title)
                .border_style(pal.border(active))
                .title_style(pal.title(active))
                .style(pal.base())
        };
        let visible = left.height.saturating_sub(2) as usize / 2;
        let first = (self.sel + 1).saturating_sub(visible);
        let mut rows = Vec::new();
        for (n, i) in self.items.iter().enumerate().skip(first).take(visible) {
            crate::hover::item(
                Rect::new(
                    left.x + 1,
                    left.y + 1 + 2 * (n - first) as u16,
                    left.width.saturating_sub(2),
                    2,
                )
                .intersection(left),
            );
            let active = n == self.sel;
            // the fill spans the whole pane, not just the text
            let w = left.width.saturating_sub(2) as usize;
            let full = |s: String| {
                let s = clip(&s, w);
                let pad = w.saturating_sub(crate::editor::view::display_width(&s));
                format!("{s}{}", " ".repeat(pad))
            };
            rows.push(Line::styled(
                full(format!("{}{}", crate::widgets::mark(active), i.label)),
                pal.row(active, pal.base()),
            ));
            let second = if self.my_view() {
                format!(
                    "   {} · {}",
                    self.connection(&i.detail)
                        .map_or("○ Not connected".to_owned(), |p| format!(
                            "● Connected {p}"
                        )),
                    i.installed
                        .as_ref()
                        .map_or("core not installed".to_owned(), |v| format!("core {v}"))
                )
            } else {
                format!(
                    "   {} {}",
                    i.source().badge(),
                    i.installed
                        .as_ref()
                        .map_or("[AVAILABLE]".to_owned(), |v| { format!("[INSTALLED {v}]") })
                )
            };
            rows.push(Line::styled(
                full(second),
                pal.row(active, pal.fg(Slot::UiMuted)),
            ));
        }
        let list_title = if lib {
            format!(" Libraries ({}) ", self.items.len())
        } else if self.my_view() {
            format!(" My Boards ({}) ", self.items.len())
        } else if self.searching {
            " Board Packages & Platforms ".into()
        } else {
            installed
        };
        f.render_widget(
            Paragraph::new(rows).block(block(list_title, !self.details)),
            left,
        );
        let selected = self.selected().cloned();
        if self.form.is_none() && self.my_view() {
            let outer = block(" Board Details ".into(), self.details);
            let inner = outer.inner(right);
            f.render_widget(outer, right);
            let mut lines = Vec::new();
            match &selected {
                Some(i) => {
                    let platform =
                        lowlvl_core::my_boards::platform_of(&i.detail).unwrap_or_default();
                    let size = self
                        .footprint
                        .get(&platform)
                        .map_or("measuring…".to_owned(), |b| {
                            lowlvl_engine::storage::human(*b)
                        });
                    let mut rows = vec![
                        ("Board", i.label.clone()),
                        ("FQBN", i.detail.clone()),
                        (
                            "Connection",
                            self.connection(&i.detail)
                                .map_or("Not connected (plug it in over USB)".to_owned(), |p| {
                                    format!("Connected on {p}")
                                }),
                        ),
                        (
                            "Core",
                            match &i.installed {
                                Some(v) => format!("{platform} {v} installed"),
                                None => format!("{platform} not installed · [Enter] Install"),
                            },
                        ),
                        (
                            "Disk footprint",
                            if i.installed.is_some() {
                                size
                            } else {
                                "0 B".into()
                            },
                        ),
                    ];
                    if let Some(chip) = lowlvl_core::my_boards::esp32_chip(&i.detail) {
                        rows.push((
                            "Chip",
                            format!(
                                "{chip} ({}) · other ESP32 chip SDKs can be pruned",
                                lowlvl_core::my_boards::esp32_arch(chip)
                            ),
                        ));
                    }
                    let source = self
                        .my
                        .boards
                        .iter()
                        .find(|b| b.fqbn == i.detail)
                        .map(|b| b.source.clone())
                        .unwrap_or_default();
                    rows.push((
                        "Added",
                        match source.as_str() {
                            "plugged" => "when it was plugged in".into(),
                            "pinned" => "when you selected it".into(),
                            _ => "by hand".into(),
                        },
                    ));
                    for (k, v) in rows {
                        lines.push(Line::from(vec![
                            ratatui::text::Span::styled(format!(" {k:<15}"), pal.fg(Slot::UiMuted)),
                            ratatui::text::Span::styled(v, pal.fg(Slot::UiFg)),
                        ]));
                    }
                }
                None => {
                    lines.push(Line::styled(
                        " No boards yet. Plug a board in over USB and lowlvl-cli adds it,",
                        pal.fg(Slot::UiFg),
                    ));
                    lines.push(Line::styled(
                        " or press [A] to browse every platform and [M] to add a board.",
                        pal.fg(Slot::UiFg),
                    ));
                }
            }
            f.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                Rect {
                    height: inner.height.saturating_sub(3),
                    ..inner
                },
            );
            let bar = Rect {
                y: inner.bottom().saturating_sub(2),
                height: 2,
                ..inner
            };
            let actions: &[(&str, char)] = &[
                ("[S] Select Board & Port", 's'),
                ("[D] Remove", 'd'),
                ("[C] Clean Storage", 'c'),
                ("[A] Browse All", 'a'),
            ];
            self.action_hits = crate::catalog::action_bar(f, bar, actions, pal);
        } else if let Some(n) = self.form {
            let mut lines = Vec::new();
            for (j, field) in [
                "URL or file",
                "Board Name",
                "Brand",
                "FQBN",
                "Architecture/MCU",
                "USB VID:PID",
                "Upload Protocol",
                "Default Baud",
            ]
            .iter()
            .take(if lib { 1 } else { 8 })
            .enumerate()
            {
                lines.push(Line::styled(
                    format!(
                        " {} {field}  {}",
                        if n == j { "▸" } else { " " },
                        self.fields[j].text
                    ),
                    pal.row(n == j, pal.base()),
                ));
            }
            lines.push(Line::from(if lib {
                " [Enter] Review install   [Esc] Cancel   (https://github.com/owner/repo)"
            } else {
                " [Enter] Import URL / boards.txt / platformio.ini or save metadata   [Esc] Cancel"
            }));
            f.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(block(
                        if lib {
                            " Install From GitHub URL ".into()
                        } else {
                            " Import Custom Board / Package ".into()
                        },
                        true,
                    )),
                right,
            );
        } else if let Some(i) = selected.as_ref().filter(|i| {
            i.meta.is_some() && (lib || i.installed.is_none() || self.included().is_empty())
        }) {
            let meta = i.meta.as_deref().cloned().unwrap_or_default();
            let outer = block(" Details ".into(), self.details);
            let inner = outer.inner(right);
            f.render_widget(outer, right);
            let lines = crate::catalog::details(&meta, i.installed.as_deref(), inner.width, pal);
            let room = inner.height.saturating_sub(3) as usize;
            self.offset = self.offset.min(lines.len().saturating_sub(room));
            f.render_widget(
                Paragraph::new(lines).scroll((self.offset as u16, 0)),
                Rect {
                    height: room as u16,
                    ..inner
                },
            );
            let bar = Rect {
                y: inner.bottom().saturating_sub(2),
                height: 2,
                ..inner
            };
            let actions: &[(&str, char)] = if lib {
                &[
                    ("[Enter] Install / Update", '\n'),
                    ("[D] Uninstall", 'd'),
                    ("[A] Insert #include", 'a'),
                    ("[G] Install From GitHub URL", 'g'),
                ]
            } else {
                &[("[Enter] Install", '\n'), ("[D] Uninstall", 'd')]
            };
            self.action_hits = crate::catalog::action_bar(f, bar, actions, pal);
        } else if let Some(i) = selected {
            let mut lines = vec![
                Line::styled(format!(" {}", i.label), pal.fg(Slot::UiAccent)),
                Line::from(format!(" {}", i.detail)),
            ];
            if !lib && let Some(text) = rtos_support(&i.detail) {
                lines.push(Line::styled(text, pal.fg(Slot::UiAccent2)));
            }
            let names = self.names();
            let version = self
                .catalog
                .iter()
                .find(|p| p.id == i.detail)
                .map_or("", |p| p.version.as_str());
            lines.push(Line::from(format!(
                " {version} · {} boards   [S] Select Board & Port",
                names.len()
            )));
            for (j, b) in names
                .iter()
                .enumerate()
                .skip(self.offset)
                .take(right.height as usize)
            {
                lines.push(Line::styled(
                    format!(" {} {b}", if j == self.offset { "▸" } else { " " }),
                    pal.row(j == self.offset, pal.base()),
                ));
            }
            f.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(block(
                        " Package Details & Included Boards ".into(),
                        self.details,
                    )),
                right,
            );
        } else {
            f.render_widget(
                Paragraph::new(if lib {
                    " No local match. Keep typing to search the Arduino Library Registry,\n or press [G] to install from a GitHub URL."
                } else {
                    " No local match. Enter searches the index.\n [+ Import Custom Board]"
                })
                .wrap(Wrap { trim: false })
                .block(block(" Details ".into(), self.details)),
                right,
            );
        }
        let status = if self.busy { spinner } else { "" };
        if self.typing && self.form.is_none() {
            let x = cursor_x
                .unwrap_or(top.x + self.title().len() as u16 + 17 + self.query.cursor_col() as u16);
            if x < top.right() {
                f.set_cursor_position((x, top.y));
            }
        }
        if lib {
            f.render_widget(
                Paragraph::new(format!(
                    " [Enter] Install / Update   [D] Uninstall   [A] Insert #include   [/] Search    [Esc] Back\n {status} {}",
                    self.message
                ))
                .style(pal.fg(Slot::UiFg)),
                foot,
            );
        } else {
            let buttons: &[(&str, char)] = if self.my_view() {
                &[
                    ("[Enter] Select / Install Core", '\n'),
                    ("[D] Remove Board", 'd'),
                    ("[S] Select Board & Port", 's'),
                    ("[C] Clean Storage", 'c'),
                    ("[Esc] Back", '\x1b'),
                ]
            } else {
                &[
                    ("[I / Enter] Install / Upgrade", 'i'),
                    ("[D] Remove", 'd'),
                    ("[S] Select Board & Port", 's'),
                    ("[M] Add to My Boards", 'm'),
                    ("[Esc] Back", '\x1b'),
                ]
            };
            let mut x = foot.x + 1;
            let mut spans = vec![ratatui::text::Span::raw(" ")];
            for (label, key) in buttons {
                let w = label.chars().count() as u16;
                crate::hover::button(Rect::new(x, foot.y, w, 1));
                self.hits.push((Rect::new(x, foot.y, w, 1), *key));
                spans.push(ratatui::text::Span::styled(*label, pal.fg(Slot::UiFg)));
                spans.push(ratatui::text::Span::raw("   "));
                x += w + 3;
            }
            f.render_widget(
                Paragraph::new(vec![
                    Line::from(spans),
                    Line::styled(format!(" {status} {}", self.message), pal.fg(Slot::UiFg)),
                ]),
                foot,
            );
        }
    }
}
/// One-line RTOS support summary for a board FQBN or platform id, from
/// the bundled RTOS catalog (`Opt/Alt+Shift+R` opens the RTOS Manager).
pub fn rtos_support(id: &str) -> Option<String> {
    use lowlvl_core::project_mode::RtosKind;
    use lowlvl_core::rtos::{Catalog, Eligibility};
    let cat = Catalog::bundled();
    let board = cat.by_fqbn(id).or_else(|| {
        cat.boards.iter().find(|b| {
            b.fqbn
                .as_deref()
                .is_some_and(|f| f.split(':').take(2).collect::<Vec<_>>().join(":") == id)
        })
    })?;
    let parts: Vec<String> = RtosKind::ALL
        .iter()
        .map(|os| match board.eligibility(*os) {
            Eligibility::No(_) => format!("{} ✕ no MMU", os.short()),
            _ if board.support(*os).is_some() => format!("{} ✔", os.short()),
            _ => format!("{} –", os.short()),
        })
        .collect();
    Some(format!(
        " RTOS ({}): {}  · RTOS Manager: {}",
        board.name,
        parts.join(" · "),
        crate::keybindings::labels("Alt+Shift+R".into())
    ))
}

pub fn github(s: &str) -> Result<&str, String> {
    let bad = || "Use https://github.com/owner/repository".to_owned();
    let (owner, name) = s
        .strip_prefix("https://github.com/")
        .and_then(|v| v.split_once('/'))
        .ok_or_else(bad)?;
    for part in [owner, name] {
        if part.len() > 100
            || !part.starts_with(|c: char| c.is_ascii_alphanumeric())
            || part.ends_with('.')
            || part.contains("..")
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return Err(bad());
        }
    }
    Ok(name)
}
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Custom {
    pub name: String,
    pub brand: String,
    pub fqbn: String,
    pub architecture: String,
    pub usb: String,
    pub protocol: String,
    pub baud: u32,
}
impl ManagerView {
    pub fn submit(&mut self) -> Result<Option<ItemAction>, String> {
        let v = self.fields.each_ref().map(|i| i.text.trim().to_owned());
        let [source, name, brand, fqbn, architecture, usb, protocol, baud] = v;
        if self.kind == ManagerKind::Libraries {
            github(&source)?;
            return Ok(Some(ItemAction::Github(source)));
        }
        if source.starts_with("https://") {
            let url = reqwest::Url::parse(&source).map_err(|e| e.to_string())?;
            if !url.path().ends_with(".json")
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err("Expected HTTPS package index JSON URL".into());
            }
            return Ok(Some(ItemAction::Index(
                source,
                fqbn.split(':').take(2).collect::<Vec<_>>().join(":"),
            )));
        }
        if !source.is_empty() {
            let path = std::path::Path::new(&source);
            let ini = path.ends_with("platformio.ini");
            if !(ini || path.ends_with("boards.txt"))
                || !path.is_file()
                || path.metadata().map_err(|e| e.to_string())?.len() > 2_000_000
            {
                return Err("Choose boards.txt or platformio.ini up to 2 MB".into());
            }
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let pairs: Vec<_> = text
                .lines()
                .filter_map(|s| s.split_once('='))
                .map(|(k, v)| (k.trim(), v.trim()))
                .collect();
            let prefix = if ini {
                String::new()
            } else {
                pairs
                    .iter()
                    .find(|(k, _)| k.ends_with(".name"))
                    .map(|(k, _)| k.trim_end_matches("name").to_owned())
                    .ok_or("Missing board name")?
            };
            for (i, key) in [
                (1, "name"),
                (4, "build.mcu"),
                (6, "upload.protocol"),
                (7, "upload.speed"),
                (1, "board"),
                (4, "platform"),
                (6, "upload_protocol"),
                (7, "monitor_speed"),
            ] {
                if let Some((_, value)) = pairs.iter().find(|(k, _)| *k == format!("{prefix}{key}"))
                {
                    self.fields[i].set(*value);
                }
            }
            self.fields[0].set("");
            self.form = Some(3);
            self.message =
                "Review imported metadata and supply the Arduino FQBN before saving".into();
            return Ok(None);
        }
        if name.is_empty() || !lowlvl_core::manifest::is_valid_fqbn(&fqbn) {
            return Err("Provide board name and vendor:architecture:board".into());
        }
        let board = Custom {
            name,
            brand,
            fqbn,
            architecture,
            usb,
            protocol,
            baud: baud
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("Invalid baud rate")?,
        };
        let dir = self.home.join("custom-boards");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}.toml", lowlvl_core::paths::slugify(&board.name)));
        std::fs::write(&path, toml::to_string(&board).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        self.load_custom();
        self.form = None;
        self.query.set("");
        self.refresh();
        self.message = format!("Saved {}", path.display());
        Ok(None)
    }
    pub fn load_custom(&mut self) {
        if let Ok(entries) = std::fs::read_dir(self.home.join("custom-boards")) {
            for e in entries.flatten().take(256) {
                if e.path().extension().is_some_and(|x| x == "toml")
                    && e.metadata().is_ok_and(|m| m.is_file() && m.len() < 65536)
                    && let Ok(text) = std::fs::read_to_string(e.path())
                    && let Ok(b) = toml::from_str::<Custom>(&text)
                {
                    self.boards.retain(|v| v.fqbn != b.fqbn);
                    self.boards.push(lowlvl_engine::arduino_cli::BoardMatch {
                        name: b.name,
                        fqbn: b.fqbn,
                    });
                }
            }
        }
    }
}
#[test]
fn repository_and_metadata() {
    assert!(github("https://github.com/adafruit/Adafruit_NeoPixel").is_ok());
    for bad in [
        "https://github.com/a/../b",
        "https://github.com/a/b;id",
        "http://github.com/a/b",
        "https://github.com/a/-b",
        "https://github.com/a/b?q=3",
    ] {
        assert!(github(bad).is_err());
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("package_test_index.json"),r#"{"packages":[{"name":"foo","platforms":[{"architecture":"arm","name":"Arm","version":"2","boards":[{"name":"lab"}]},{"architecture":"arm","name":"Arm","version":"1"}]}]}"#).unwrap();
    let releases = catalog(d.path());
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].boards[0].name, "lab");
    let mut m = ManagerView::new(ManagerKind::Boards);
    m.home = d.path().to_owned();
    m.begin_import();
    m.fields[1].set("Local");
    m.fields[3].set("test:arm:local");
    m.submit().unwrap();
    m.boards.clear();
    m.load_custom();
    assert_eq!(m.boards[0].fqbn, "test:arm:local");
}

impl ManagerView {
    pub fn names(&self) -> Vec<&str> {
        let installed = self.included();
        if !installed.is_empty() {
            return installed.iter().map(|b| b.name.as_str()).collect();
        }
        self.selected()
            .and_then(|i| self.catalog.iter().find(|p| p.id == i.detail))
            .map_or_else(Vec::new, |p| {
                p.boards.iter().map(|b| b.name.as_str()).collect()
            })
    }
}
#[derive(serde::Deserialize)]
pub struct CatalogBoard {
    pub name: String,
}
#[derive(serde::Deserialize)]
pub struct Platform {
    #[serde(skip)]
    pub id: String,
    name: String,
    architecture: String,
    version: String,
    #[serde(default)]
    boards: Vec<CatalogBoard>,
}
#[derive(serde::Deserialize)]
struct Index {
    packages: Vec<Vendor>,
}
#[derive(serde::Deserialize)]
struct Vendor {
    name: String,
    #[serde(default, deserialize_with = "latest")]
    platforms: Vec<Platform>,
}
// Arduino indexes order releases newest first. Discard older releases before reading the next.
fn latest<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Platform>, D::Error> {
    struct Reader;
    impl<'de> serde::de::Visitor<'de> for Reader {
        type Value = Vec<Platform>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("platform releases")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut out = Vec::<Platform>::new();
            while let Some(p) = seq.next_element::<Platform>()? {
                if out.len() < 256 && !out.iter().any(|v| v.architecture == p.architecture) {
                    out.push(p);
                }
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Reader)
}
pub fn catalog(dir: &std::path::Path) -> Vec<Platform> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if !s.starts_with("package_") || !s.ends_with("index.json") {
            continue;
        }
        if let Ok(f) = std::fs::File::open(entry.path())
            && let Ok(index) = serde_json::from_reader::<_, Index>(std::io::BufReader::new(f))
        {
            for vendor in index.packages {
                for mut p in vendor.platforms {
                    p.id = format!("{}:{}", vendor.name, p.architecture);
                    out.push(p);
                    if out.len() == 512 {
                        return out;
                    }
                }
            }
        }
    }
    out
}
#[test]
fn installed_first() {
    let mut m = ManagerView::new(ManagerKind::Boards);
    m.mine = false;
    m.installed_platforms.push(InstalledPlatform {
        id: "arduino:avr".into(),
        name: "AVR".into(),
        installed: "1".into(),
        latest: "1".into(),
    });
    m.refresh();
    assert_eq!(m.items.len(), 1);
    assert!(m.items[0].installed.is_some());
    m.searching = true;
    m.refresh();
    assert!(!m.items.is_empty());
    m.query.set("XIAO-ESP32-C6");
    m.refresh();
    assert_eq!(m.items[0].detail, "esp32:esp32");
    m.exit_search();
    assert_eq!(m.items.len(), 1);
    assert_eq!(m.catalog.capacity(), 0);
}
