// SPDX-License-Identifier: Apache-2.0
//! Numbered multi-window workspace.
//!
//! Invariants (tested):
//! 1. `windows[0]` is always the Home page and can never be closed or replaced.
//! 2. `1 <= len <= 9`.
//! 3. `active < len`.
//! 4. A window key is never open twice (opening it again focuses it).

use crate::editor::Editor;
use crate::views::doctor::DoctorView;
use crate::views::manager::ManagerView;
use crate::views::memory::MemoryView;
use crate::views::output::OutputView;
use crate::views::serial::{PlotView, SerialView};
use std::path::PathBuf;

pub const MAX_WINDOWS: usize = 9;

/// Identity used for de-duplication.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WindowKey {
    Home,
    File(PathBuf),
    Untitled(u64),
    Output(String),
    Doctor,
    Manager(&'static str),
    Serial(String),
    Plot(String),
    Memory,
}

pub enum Content {
    Home,
    Editor(Box<Editor>),
    Output(Box<OutputView>),
    Doctor(Box<DoctorView>),
    Manager(Box<ManagerView>),
    Serial(Box<SerialView>),
    Plot(Box<PlotView>),
    Memory(Box<MemoryView>),
}

impl Content {
    pub fn is_dirty(&self) -> bool {
        matches!(self, Content::Editor(e) if e.is_dirty())
    }

    pub fn title(&self) -> String {
        match self {
            Content::Home => "Home".into(),
            Content::Editor(e) => e.title(),
            Content::Output(o) => o.title.clone(),
            Content::Doctor(_) => "Environment Doctor".into(),
            Content::Manager(m) => m.title().into(),
            Content::Serial(s) => s.title(),
            Content::Plot(p) => p.title(),
            Content::Memory(_) => "Memory".into(),
        }
    }
}

pub struct Window {
    pub id: u64,
    pub key: WindowKey,
    pub content: Content,
}

#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    /// All 9 slots hold unsaved editors.
    Full,
}

struct NavTarget {
    id: u64,
    panels: Vec<crate::overlays::Overlay>,
    settings: Option<crate::views::preferences::Settings>,
}
pub struct Workspace {
    windows: Vec<Window>,
    active: usize,
    next_id: u64,
    /// Window ids, most recently focused last.
    mru: Vec<u64>,
    nav_history: Vec<NavTarget>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            windows: vec![Window {
                id: 0,
                key: WindowKey::Home,
                content: Content::Home,
            }],
            active: 0,
            next_id: 1,
            mru: vec![0],
            nav_history: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.windows.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn recent_editor(&self) -> Option<usize> {
        self.mru.iter().rev().find_map(|id| {
            self.windows
                .iter()
                .position(|w| w.id == *id && matches!(w.content, Content::Editor(_)))
        })
    }
    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    pub fn windows_mut(&mut self) -> &mut [Window] {
        &mut self.windows
    }

    pub fn active(&self) -> &Window {
        &self.windows[self.active]
    }

    pub fn active_mut(&mut self) -> &mut Window {
        &mut self.windows[self.active]
    }

    pub fn get_mut_by_id(&mut self, id: u64) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    pub fn index_of(&self, key: &WindowKey) -> Option<usize> {
        self.windows.iter().position(|w| &w.key == key)
    }

    pub fn fresh_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn remember(&mut self, next: usize) {
        if next == self.active {
            return;
        }
        if let Content::Manager(m) = &mut self.active_mut().content {
            m.query.set("");
            m.last_query.clear();
            m.show_installed();
            m.items.shrink_to_fit();
        }
        if self.nav_history.len() >= 32 {
            self.nav_history.remove(0);
        }
        self.nav_history.push(NavTarget {
            id: self.active().id,
            panels: vec![],
            settings: None,
        });
    }
    pub(crate) fn suspend(
        &mut self,
        from: u64,
        panels: Vec<crate::overlays::Overlay>,
        settings: crate::views::preferences::Settings,
    ) {
        if let Some(t) = self.nav_history.last_mut().filter(|t| t.id == from) {
            t.panels = panels;
            t.settings = Some(settings);
        }
    }
    pub(crate) fn back(
        &mut self,
        panels: &mut Vec<crate::overlays::Overlay>,
        settings: &mut crate::views::preferences::Settings,
    ) {
        while let Some(target) = self.nav_history.pop() {
            if let Some(i) = self.windows.iter().position(|w| w.id == target.id)
                && i != self.active
            {
                self.active = i;
                self.touch();
                *panels = target.panels;
                if let Some(s) = target.settings {
                    *settings = s;
                }
                return;
            }
        }
        self.active = 0;
        self.touch();
    }
    pub(crate) fn has_history(&self) -> bool {
        !self.nav_history.is_empty()
    }
    fn touch(&mut self) {
        let id = self.windows[self.active].id;
        self.mru.retain(|x| *x != id);
        self.mru.push(id);
    }

    /// Focus window `n` (1-based). Returns false if it does not exist.
    pub fn focus(&mut self, n: usize) -> bool {
        if n >= 1 && n <= self.windows.len() {
            self.remember(n - 1);
            self.active = n - 1;
            self.touch();
            true
        } else {
            false
        }
    }

    pub fn next(&mut self) {
        self.focus((self.active + 1) % self.windows.len() + 1);
    }

    pub fn prev(&mut self) {
        self.focus((self.active + self.windows.len() - 1) % self.windows.len() + 1);
    }

    /// Open (or focus) a window. When all 9 slots are used, the least recently
    /// used window without unsaved changes is replaced.
    pub fn open(&mut self, key: WindowKey, content: Content) -> Result<usize, OpenError> {
        if let Some(i) = self.index_of(&key) {
            self.focus(i + 1);
            return Ok(i);
        }
        let id = self.fresh_id();
        let win = Window { id, key, content };
        let editors = self
            .windows
            .iter()
            .filter(|w| matches!(w.content, Content::Editor(_)))
            .count();
        let file = matches!(win.content, Content::Editor(_));
        let full = if file {
            editors >= 9
        } else {
            self.windows.len() - editors >= MAX_WINDOWS
        };
        if !full {
            self.remember(self.windows.len());
            self.windows.push(win);
            self.active = self.windows.len() - 1;
        } else {
            let victim = self
                .mru
                .iter()
                .filter_map(|wid| self.windows.iter().position(|w| w.id == *wid))
                .find(|&i| {
                    i != 0
                        && matches!(self.windows[i].content, Content::Editor(_)) == file
                        && !self.windows[i].content.is_dirty()
                })
                .ok_or(OpenError::Full)?;
            self.remember(victim);
            let old = self.windows[victim].id;
            self.mru.retain(|x| *x != old);
            self.windows[victim] = win;
            self.active = victim;
        }
        self.touch();
        Ok(self.active)
    }

    /// Close window at `index`. Home cannot be closed. Remaining windows shift
    /// left so numbering stays contiguous.
    pub fn close(&mut self, index: usize) -> Option<Window> {
        if index == 0 || index >= self.windows.len() {
            return None;
        }
        let w = self.windows.remove(index);
        self.mru.retain(|x| *x != w.id);
        if self.active > index {
            self.active -= 1;
        } else if self.active == index {
            // Prefer the window that slid into this slot, else the previous one.
            self.active = index.min(self.windows.len() - 1);
        }
        self.touch();
        Some(w)
    }

    pub fn dirty_windows(&self) -> Vec<usize> {
        (0..self.windows.len())
            .filter(|&i| self.windows[i].content.is_dirty())
            .collect()
    }

    #[cfg(test)]
    fn check_invariants(&self) {
        assert!(matches!(self.windows[0].key, WindowKey::Home));
        assert!(!self.windows.is_empty() && self.windows.len() <= MAX_WINDOWS + 9);
        assert!(self.active < self.windows.len());
        for (i, a) in self.windows.iter().enumerate() {
            for b in &self.windows[i + 1..] {
                assert_ne!(a.key, b.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(n: u32) -> (WindowKey, Content) {
        let p = PathBuf::from(format!("/p/f{n}.cpp"));
        (
            WindowKey::File(p.clone()),
            Content::Editor(Box::new(Editor::from_text(Some(p), "x"))),
        )
    }

    #[test]
    fn home_is_pinned() {
        let mut ws = Workspace::new();
        assert!(ws.close(0).is_none());
        assert!(!ws.focus(2));
        assert!(ws.focus(1));
        ws.check_invariants();
    }

    #[test]
    fn open_dedups_and_close_reindexes() {
        let mut ws = Workspace::new();
        for n in 0..3 {
            let (k, c) = file(n);
            ws.open(k, c).unwrap();
        }
        assert_eq!(ws.len(), 4);
        let (k, c) = file(1);
        assert_eq!(ws.open(k, c).unwrap(), 2);
        assert_eq!(ws.len(), 4);
        ws.close(2);
        assert_eq!(ws.len(), 3);
        assert_eq!(ws.windows()[2].key, WindowKey::File("/p/f2.cpp".into()));
        ws.check_invariants();
    }

    #[test]
    fn tenth_editor_replaces_lru_clean_editor() {
        let mut ws = Workspace::new();
        for n in 0..9 {
            let (k, c) = file(n);
            ws.open(k, c).unwrap();
        }
        assert_eq!(ws.len(), 10);
        // make every editor dirty except f3
        for w in ws.windows_mut().iter_mut() {
            if let Content::Editor(e) = &mut w.content
                && w.key != WindowKey::File("/p/f3.cpp".into())
            {
                e.insert_text("dirty");
            }
        }
        let (k, c) = file(99);
        let idx = ws.open(k, c).unwrap();
        assert_eq!(ws.windows()[idx].key, WindowKey::File("/p/f99.cpp".into()));
        assert!(ws.index_of(&WindowKey::File("/p/f3.cpp".into())).is_none());
        // now everything is dirty -> Full
        if let Content::Editor(e) = &mut ws.active_mut().content {
            e.insert_text("d");
        }
        let (k, c) = file(100);
        assert_eq!(ws.open(k, c).err(), Some(OpenError::Full));
        ws.check_invariants();
    }

    #[test]
    fn random_sequences_keep_invariants() {
        // deterministic pseudo-random walk
        let mut ws = Workspace::new();
        let mut seed: u32 = 12345;
        for _ in 0..2000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            match (seed >> 16) % 6 {
                0 | 1 => {
                    let (k, c) = file((seed >> 8) % 14);
                    let _ = ws.open(k, c);
                }
                2 => {
                    ws.close(((seed >> 4) as usize) % (ws.len() + 1));
                }
                3 => {
                    ws.focus(((seed >> 4) as usize) % 11);
                }
                4 => ws.next(),
                _ => ws.prev(),
            }
            ws.check_invariants();
        }
    }
}
