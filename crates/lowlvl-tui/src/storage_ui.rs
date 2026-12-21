// SPDX-License-Identifier: Apache-2.0
//! Preferences > Storage & Cleanup and Boards Manager > [C] Clean Storage:
//! where the Arduino folders' gigabytes went, and a `[Y]/[N]` pruner that
//! keeps everything My Boards need.

use crate::app::App;
use crate::msg::AppEvent;
use crate::overlays::Overlay;
use lowlvl_core::my_boards::MyBoards;
use lowlvl_core::theme::Slot;
use lowlvl_engine::storage::{self, Category, Keep, Report, Root, human};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode as K, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

pub enum StorageMsg {
    Scanned(Box<Report>),
    Deleted {
        freed: u64,
        errors: Vec<String>,
    },
    /// Installed size per platform, for My Boards.
    Footprint(Vec<(String, u64)>),
}

#[derive(Default)]
pub struct StorageState {
    pub report: Option<Report>,
    /// Checked categories, in [`Category::ALL`] order.
    pub picked: [bool; 5],
    /// Also clean the Arduino IDE's shared folder beyond its archives.
    pub shared: bool,
    pub sel: usize,
    pub confirm: bool,
    pub busy: bool,
    pub message: String,
    pub keep: Vec<String>,
    /// Clickable rows and buttons from the last frame.
    pub hits: Vec<(Rect, K)>,
}

impl StorageState {
    pub fn categories(&self) -> Vec<Category> {
        Category::ALL
            .into_iter()
            .zip(self.picked)
            .filter_map(|(c, on)| on.then_some(c))
            .collect()
    }
    pub fn selected_bytes(&self) -> u64 {
        let cats = self.categories();
        self.report
            .as_ref()
            .map_or(0, |r| r.selected(&cats, self.shared).map(|e| e.bytes).sum())
    }
}

/// Rows: five categories, then the shared-folder switch.
const ROWS: usize = 6;

impl App {
    pub fn my_boards_path(&self) -> std::path::PathBuf {
        self.package_root().join("config/my-boards.toml")
    }
    pub fn my_boards(&self) -> MyBoards {
        let root = self.package_root();
        MyBoards::load_or_seed(
            &root.join("config/my-boards.toml"),
            &root.join("config/known-boards.toml"),
        )
    }
    pub fn pruned_path(&self) -> std::path::PathBuf {
        self.package_root().join("config/pruned.toml")
    }

    fn storage_keep(&self) -> Keep {
        let mine = self.my_boards();
        let mut keep = Keep {
            platforms: mine.platforms(),
            chips: mine.chips().into_iter().map(String::from).collect(),
        };
        // A board that is plugged in right now is in use too.
        for (_, fqbn) in self.boards.connected() {
            let fqbn = fqbn.as_str();
            if let Some(p) = lowlvl_core::my_boards::platform_of(fqbn) {
                keep.platforms.insert(p);
            }
            if let Some(c) = lowlvl_core::my_boards::esp32_chip(fqbn) {
                keep.chips.insert(c.into());
            }
        }
        keep
    }

    fn storage_roots(&self) -> (Vec<Root>, Vec<std::path::PathBuf>) {
        let own = self.package_root().join("arduino-data");
        let mut roots = vec![Root {
            path: own.clone(),
            label: "lowlvl-cli data".into(),
            shared: false,
        }];
        let mut caches = vec![self.package_root().join("cache/example-runs")];
        // Tests never measure the real machine.
        if !cfg!(test) {
            if let Some(ide) = storage::arduino15()
                && ide.canonicalize().ok() != own.canonicalize().ok()
            {
                roots.push(Root {
                    path: ide,
                    label: "Arduino IDE data (shared)".into(),
                    shared: true,
                });
            }
            caches.extend(storage::build_caches());
        }
        caches.retain(|c| c.is_dir());
        (roots, caches)
    }

    /// Open Storage & Cleanup with `extra` categories checked as well.
    pub fn open_storage(&mut self, extra: &[Category]) {
        let mut st = StorageState {
            busy: true,
            message: "Measuring Arduino folders…".into(),
            ..Default::default()
        };
        for (i, c) in Category::ALL.into_iter().enumerate() {
            st.picked[i] = c.default_on() || extra.contains(&c);
        }
        let keep = self.storage_keep();
        st.keep = keep.chips.iter().cloned().collect();
        self.desk.storage = st;
        if !matches!(self.overlays.last(), Some(Overlay::Storage)) {
            self.overlays.push(Overlay::Storage);
        }
        let (roots, caches) = self.storage_roots();
        self.storage_job(move || {
            StorageMsg::Scanned(Box::new(storage::scan(&roots, &caches, &keep)))
        });
    }

    fn storage_job(&mut self, job: impl FnOnce() -> StorageMsg + Send + 'static) {
        if tokio::runtime::Handle::try_current().is_ok() {
            let tx = self.tx.clone();
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(AppEvent::Storage(job()));
            });
        } else {
            let msg = job();
            self.storage_msg(msg);
        }
    }

    pub fn storage_msg(&mut self, msg: StorageMsg) {
        if let StorageMsg::Footprint(list) = msg {
            if let Some(m) = self.manager_mut("boards") {
                m.footprint.extend(list);
            }
            self.dirty = true;
            return;
        }
        let st = &mut self.desk.storage;
        st.busy = false;
        match msg {
            StorageMsg::Scanned(r) => {
                st.message = format!(
                    "{} in {} Arduino folder{} · nothing is deleted before [Y]",
                    human(r.total()),
                    r.roots.len(),
                    if r.roots.len() == 1 { "" } else { "s" }
                );
                st.report = Some(*r);
            }
            StorageMsg::Deleted { freed, errors } => {
                st.message = if errors.is_empty() {
                    format!("Freed {}.", human(freed))
                } else {
                    format!(
                        "Freed {}; {} item(s) could not be removed: {}",
                        human(freed),
                        errors.len(),
                        errors.first().cloned().unwrap_or_default()
                    )
                };
                let msg = st.message.clone();
                self.set_status(msg, !errors.is_empty());
                // Measure again so the numbers show what is left.
                let keep = self.storage_keep();
                let (roots, caches) = self.storage_roots();
                let note = self.desk.storage.message.clone();
                self.desk.storage.busy = true;
                self.storage_job(move || {
                    StorageMsg::Scanned(Box::new(storage::scan(&roots, &caches, &keep)))
                });
                if !self.desk.storage.busy {
                    self.desk.storage.message = note;
                }
            }
            StorageMsg::Footprint(_) => {}
        }
        self.dirty = true;
    }

    fn storage_clean(&mut self) {
        if self.job.is_some() {
            self.desk.storage.message =
                "Wait for the running install or build to finish first.".into();
            return;
        }
        let st = &mut self.desk.storage;
        st.confirm = false;
        let Some(report) = st.report.clone() else {
            return;
        };
        let cats = st.categories();
        let shared = st.shared;
        st.busy = true;
        st.message = "Cleaning…".into();
        let restores = report.restores(&cats, shared);
        if !restores.is_empty() {
            let _ = storage::record_pruned(&self.pruned_path(), &restores);
        }
        self.storage_job(move || {
            let mut freed = 0;
            let mut errors = Vec::new();
            for e in report.selected(&cats, shared) {
                match storage::delete(&report, e) {
                    Ok(n) => freed += n,
                    Err(err) => errors.push(format!("{}: {err}", e.path.display())),
                }
            }
            StorageMsg::Deleted { freed, errors }
        });
    }

    pub(crate) fn storage_key(&mut self, k: &KeyEvent) -> Option<Overlay> {
        let st = &mut self.desk.storage;
        if st.confirm {
            match k.code {
                K::Char('y' | 'Y') => self.storage_clean(),
                K::Char('n' | 'N') | K::Esc => st.confirm = false,
                _ => {}
            }
            return Some(Overlay::Storage);
        }
        match k.code {
            K::Esc | K::Char('q') => return None,
            K::Up => st.sel = st.sel.saturating_sub(1),
            K::Down => st.sel = (st.sel + 1).min(ROWS - 1),
            K::Char(' ') | K::Char('x') => {
                if st.sel < 5 {
                    st.picked[st.sel] = !st.picked[st.sel];
                } else {
                    st.shared = !st.shared;
                }
            }
            K::Char(d @ '1'..='6') => {
                let i = d as usize - '1' as usize;
                st.sel = i;
                if i < 5 {
                    st.picked[i] = !st.picked[i];
                } else {
                    st.shared = !st.shared;
                }
            }
            K::Char('r' | 'R') if !st.busy => {
                let extra = st.categories();
                self.open_storage(&extra);
            }
            K::Enter if !st.busy => {
                if st.selected_bytes() == 0 {
                    st.message = "Nothing selected to clean.".into();
                } else {
                    st.confirm = true;
                }
            }
            _ => {}
        }
        Some(Overlay::Storage)
    }

    pub(crate) fn storage_click(&mut self, x: u16, y: u16) {
        let hit = self
            .desk
            .storage
            .hits
            .iter()
            .find(|(r, _)| r.contains((x, y).into()))
            .map(|(_, k)| *k);
        if let Some(code) = hit {
            self.key_click(code);
        }
    }

    pub(crate) fn render_storage(&mut self, f: &mut Frame, screen: Rect) {
        let pal = &self.pal;
        let st = &mut self.desk.storage;
        st.hits.clear();
        let r = crate::widgets::centered(screen, screen.width.saturating_sub(4).min(104), 30);
        crate::hover::modal(f, r);
        let block = crate::widgets::popup_block(" Storage & Cleanup ", pal);
        let inner = block.inner(r);
        f.render_widget(block, r);
        let muted = pal.fg(Slot::UiMuted);
        let fg = pal.fg(Slot::UiFg);
        let accent = pal.fg(Slot::UiAccent);
        let w = inner.width as usize;
        let mut lines: Vec<Line> = Vec::new();
        let right = |left: String, value: String| -> String {
            let pad = w.saturating_sub(left.chars().count() + value.chars().count() + 1);
            format!("{left}{}{value} ", " ".repeat(pad))
        };
        if let Some(rep) = &st.report {
            for (i, root) in rep.roots.iter().enumerate() {
                let (total, parts) = &rep.usage[i];
                lines.push(Line::styled(
                    right(
                        format!(
                            " {}  {}",
                            root.label,
                            crate::editor::view::clip(&root.path.display().to_string(), w / 2)
                        ),
                        human(*total),
                    ),
                    accent,
                ));
                let detail = parts
                    .iter()
                    .map(|u| format!("{} {}", u.label, human(u.bytes)))
                    .collect::<Vec<_>>()
                    .join(" · ");
                lines.push(Line::styled(format!("   {detail}"), muted));
            }
            for u in &rep.report_only {
                lines.push(Line::styled(
                    right(
                        format!(" {}  {}", u.label, u.path.display()),
                        human(u.bytes),
                    ),
                    muted,
                ));
            }
        } else {
            lines.push(Line::styled(" Measuring…", muted));
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            right(" Reclaimable".into(), "lowlvl-cli · Arduino IDE".into()),
            pal.fg(Slot::UiFg).add_modifier(Modifier::BOLD),
        ));
        let top = inner.y + lines.len() as u16;
        let keep = if st.keep.is_empty() {
            "add boards to My Boards first".to_string()
        } else {
            format!("keeps {}", st.keep.join(", "))
        };
        for (i, c) in Category::ALL.into_iter().enumerate() {
            let (own, ide) = st.report.as_ref().map_or((0, 0), |rep| {
                let mut own = 0;
                let mut ide = 0;
                for e in rep.selected(&[c], true) {
                    if e.root.is_some_and(|r| rep.roots[r].shared) {
                        ide += e.bytes;
                    } else {
                        own += e.bytes;
                    }
                }
                (own, ide)
            });
            let mut label = c.label().to_string();
            if c == Category::UnusedChips {
                label = format!("{label} ({keep})");
            }
            let mark = if st.picked[i] { "[x]" } else { "[ ]" };
            let text = right(
                format!(
                    " {} {mark} {}",
                    if st.sel == i { "›" } else { " " },
                    crate::editor::view::clip(&label, w.saturating_sub(30))
                ),
                format!("{:>8} · {:>8}", human(own), human(ide)),
            );
            lines.push(Line::styled(
                text,
                if st.sel == i {
                    pal.bg(Slot::UiSelectionBg).patch(fg)
                } else {
                    fg
                },
            ));
            crate::hover::button(Rect::new(inner.x, top + i as u16, inner.width, 1));
            st.hits.push((
                Rect::new(inner.x, top + i as u16, inner.width, 1),
                K::Char((b'1' + i as u8) as char),
            ));
        }
        let shared_row = format!(
            " {} {} Also clean the Arduino IDE folder (old versions, unused platforms, chips)",
            if st.sel == 5 { "›" } else { " " },
            if st.shared { "[x]" } else { "[ ]" }
        );
        lines.push(Line::styled(
            shared_row,
            if st.sel == 5 {
                pal.bg(Slot::UiSelectionBg).patch(fg)
            } else {
                muted
            },
        ));
        st.hits
            .push((Rect::new(inner.x, top + 5, inner.width, 1), K::Char('6')));
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!(
                " Selected: {}    {}",
                human(st.selected_bytes()),
                st.message
            ),
            if st.busy { muted } else { accent },
        ));
        f.render_widget(Paragraph::new(lines), inner);
        let bar = Rect::new(inner.x, r.bottom().saturating_sub(2), inner.width, 1);
        let buttons: &[(&str, K)] = if st.confirm {
            &[
                ("[Y] Yes, Delete", K::Char('y')),
                ("[N] No, Cancel", K::Char('n')),
            ]
        } else {
            &[
                ("[Enter] Clean Selected", K::Enter),
                ("[Space] Toggle", K::Char(' ')),
                ("[R] Rescan", K::Char('r')),
                ("[Esc] Close", K::Esc),
            ]
        };
        let mut spans = vec![Span::raw(" ")];
        let mut x = bar.x + 1;
        for (i, (label, key)) in buttons.iter().enumerate() {
            let style = if i == 0 {
                pal.bg(Slot::UiSelectionBg)
                    .patch(pal.fg(if st.confirm {
                        Slot::DiagError
                    } else {
                        Slot::UiOk
                    }))
                    .add_modifier(Modifier::BOLD)
            } else {
                pal.bg(Slot::UiBgElev).patch(accent)
            };
            spans.push(Span::styled(*label, style));
            spans.push(Span::raw("   "));
            st.hits
                .push((Rect::new(x, bar.y, label.len() as u16, 1), *key));
            x += label.len() as u16 + 3;
        }
        if st.confirm {
            spans.push(Span::styled(
                format!(
                    "Delete {}? This cannot be undone{}",
                    human(st.selected_bytes()),
                    if st.picked[3] {
                        "; removed chips come back when a new board needs them."
                    } else {
                        "."
                    }
                ),
                pal.fg(Slot::DiagWarning),
            ));
        }
        f.render_widget(Paragraph::new(Line::from(spans)), bar);
    }
}
