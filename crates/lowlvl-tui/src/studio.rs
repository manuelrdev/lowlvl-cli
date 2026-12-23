// SPDX-License-Identifier: Apache-2.0
//! Layout and input share the same hit rectangles, including after resize.
use crate::{
    app::App,
    editor::view::{self, ViewOpts},
    input::has_control,
    overlays::Overlay,
    workspace::Content,
};
use lowlvl_core::{
    config::{DiagnosticStyle, PlotMode},
    keymap::Action,
    theme::Slot,
};
use ratatui::{
    Frame,
    crossterm::event::{
        KeyCode as K, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind as M,
    },
    layout::Rect,
    widgets::Paragraph,
};
#[derive(Default)]
pub struct Desk {
    /// Clickable areas of the last frame (see [`crate::hover`]).
    pub(crate) hover: crate::hover::HitMap,
    /// Last pointer position reported by a bare mouse move.
    pub(crate) hover_pos: Option<(u16, u16)>,
    /// What that position lands on; a redraw happens only when this changes.
    pub(crate) hovered: Option<crate::hover::Hit>,
    /// Boards whose plug-in prompt was declined this session.
    pub declined: std::collections::BTreeSet<String>,
    /// Latest identified board `(name, fqbn, port)` waiting for its prompt.
    pub plugged: Option<(Option<String>, String, String)>,
    /// Open the chip pruner after the next successful core install.
    pub prune_offer: bool,
    pub storage: crate::storage_ui::StorageState,
    pub(crate) hub: Option<crate::companion::Hub>,
    pub(crate) peer: Option<crate::companion::Peer>,
    pub(crate) choice: Option<crate::sections::Choice>,
    pub choice_area: Rect,
    pub plot_button: Rect,
    pub inline: Option<String>,
    pub plot_area: Rect,
    pub(crate) standalone: Option<crate::detach::Watcher>,
    pub example: Option<std::sync::Arc<tempfile::TempDir>>,
    pub staged: Option<tempfile::TempDir>,
    pub source: Option<std::path::PathBuf>,
    pub(crate) built: Option<crate::jobs::UploadTarget>,
    pub dialog: Option<Box<crate::dialog::Dialog>>,
    pub bridge: crate::bridge::Bridge,
    pub sim: crate::simglue::SimState,
    pub home: Vec<(Rect, usize)>,
    pub modules: Vec<(Rect, usize)>,
    pub filter_hit: Rect,
    pub tabs: Vec<(Rect, usize)>,
    pub main: Rect,
    panes: Vec<(Rect, usize)>,
    buttons: Vec<(Rect, Action)>,
    split_button: Rect,
    toolbar_end: u16,
    optimization: Rect,
    files: Vec<(Rect, usize)>,
    pub output: Option<u64>,
    console: Rect,
    problem: Rect,
    pub escape_from: Option<u64>,
    pub last_escape: Option<std::time::Instant>,
    /// A plain Esc that may prefix a digit (Esc, 3 = Alt+3).
    pub esc_prefix: Option<std::time::Instant>,
    pub filter: usize,
    pub prefs: crate::views::preferences::Settings,
    pub packages: crate::packages::Manager,
    /// Integrated debugger drawer (replaces the output drawer while open).
    pub debug: Option<Box<crate::debugger::DebugUi>>,
    /// Gutter breakpoints: file → 1-based lines.
    pub breakpoints:
        std::collections::BTreeMap<std::path::PathBuf, std::collections::BTreeSet<u32>>,
    pub watches: Vec<String>,
    pub rtos: crate::rtos_ui::RtosState,
    pub mode_cache: crate::modes::ModeCache,
    debug_area: Rect,
}
impl Desk {
    pub(crate) fn picker_screen(&self, screen: Rect) -> Rect {
        // The centered popup already has two rows of top margin.
        let skip = self.toolbar_end.saturating_sub(2);
        if screen.height < skip + 10 {
            return screen;
        }
        Rect::new(
            screen.x,
            screen.y + skip,
            screen.width,
            screen.height - skip,
        )
    }
    pub fn begin(&mut self, r: Rect) {
        self.main = r;
        self.bridge.button = Rect::default();
        self.bridge.panel = Rect::default();
        self.toolbar_end = 0;
        self.home.clear();
        self.tabs.clear();
        self.modules.clear();
        self.filter_hit = Rect::default();
        self.panes.clear();
        self.buttons.clear();
        self.split_button = Rect::default();
        self.plot_button = Rect::default();
        self.plot_area = Rect::default();
        self.optimization = Rect::default();
        self.files.clear();
        self.console = Rect::default();
        self.problem = Rect::default();
    }
}
pub(crate) use crate::keybindings::mod_key;
impl App {
    pub(crate) fn tab_number(&self) -> u8 {
        match self.overlays.last() {
            Some(Overlay::Prefs { .. }) => 6,
            Some(Overlay::Packages) => self.desk.packages.module_tab(),
            Some(Overlay::Rtos) => 5,
            _ => match self.ws.active().content {
                Content::Home => 1,
                Content::Serial(_) => 3,
                Content::Plot(_) => 4,
                Content::Doctor(_) => 6,
                Content::Manager(ref m)
                    if m.kind == crate::views::manager::ManagerKind::Libraries =>
                {
                    5
                }
                Content::Manager(_) | Content::Memory(_) => 1,
                _ => 2,
            },
        }
    }
    pub(crate) fn workspace_tab(&mut self, n: u8) {
        if n == 5
            && self.tab_number() == 5
            && !matches!(self.overlays.last(), Some(Overlay::Packages) if self.desk.packages.module_tab() != 5)
        {
            return;
        }
        if matches!(self.ws.active().content, Content::Manager(_))
            && ((1..=6).contains(&n) || ((7..=8).contains(&n) && self.unlocked((n - 7) as usize)))
        {
            self.ws.close(self.ws.active_index());
        }

        if n == 9 && self.ws.len() >= 9 {
            self.overlays.clear();
            self.ws.focus(9);
            return;
        }
        if n == 6 && matches!(self.overlays.last(), Some(Overlay::Prefs { .. })) {
            self.desk.prefs.tree = true;
            return;
        }
        if n == self.tab_number() && !(n == 1 && !matches!(self.ws.active().content, Content::Home))
        {
            return;
        }
        match n {
            5 if self.desk.packages.packages_last => self.show_packages(),
            5 => {
                self.overlays.clear();
                self.dispatch(Action::LibraryManager);
            }
            6 => self.settings(0),
            7 | 8 if self.unlocked((n - 7) as usize) => self.open_module((n - 7) as usize),
            7 | 8 => self.set_status(
                format!(
                    "{} is optional. Open window 5, press 2 for Packages and install it.",
                    crate::app::TABS[usize::from(n) - 1].0
                ),
                false,
            ),
            1..=4 => {
                let id = self.ws.active().id;
                let mut previous = std::mem::take(&mut self.overlays);
                let dest = self.ws.windows().iter().rposition(|w| {
                    matches!(
                        (n, &w.content),
                        (1, Content::Home)
                            | (2, Content::Editor(_))
                            | (3, Content::Serial(_))
                            | (4, Content::Plot(_))
                    )
                });
                if let Some(i) = dest {
                    self.ws.focus(i + 1);
                } else if n == 2 {
                    self.dispatch(Action::Open);
                } else {
                    self.open_serial(n == 4);
                }
                if self.ws.active().id != id && !previous.is_empty() {
                    self.ws
                        .suspend(id, previous, std::mem::take(&mut self.desk.prefs));
                } else if !self.overlays.is_empty() {
                    previous.append(&mut self.overlays);
                    self.overlays = previous;
                }
            }
            _ => {}
        }
    }

    pub fn studio_key(&mut self, k: &KeyEvent) -> bool {
        if k.modifiers == KeyModifiers::ALT && matches!(k.code, K::Char('r' | 'h')) {
            let i = usize::from(k.code == K::Char('h'));
            if self.unlocked(i) {
                self.open_module(i);
                return true;
            }
        }
        if matches!(self.ws.active().content, Content::Home)
            && k.code == K::Char('f')
            && !has_control(k)
        {
            self.desk.filter = (self.desk.filter + 1) % 3;
            self.home_sel = 0;
            return true;
        }
        if matches!(self.ws.active().content, Content::Plot(_))
            && k.code == K::Char('p')
            && !has_control(k)
        {
            self.settings(2);
            return true;
        }
        if let Content::Editor(e) = &self.ws.active().content
            && e.find.is_none()
        {
            if self.code_split()
                && k.modifiers == KeyModifiers::ALT
                && let K::Char(c) = k.code
                && (c == 'l' || self.desk.bridge.open && "cxabh".contains(c))
            {
                self.link_action(c);
                return true;
            }
            if self.config.studio.split
                && k.modifiers == KeyModifiers::NONE
                && let Some((r, _)) = self
                    .desk
                    .panes
                    .iter()
                    .find(|(_, i)| *i == self.ws.active_index())
            {
                let (_, col) = e.cursor_line_col();
                let edge = match k.code {
                    K::Left => col == 0,
                    K::Right => col == e.line(e.cursor_line_col().0).chars().count(),
                    _ => false,
                };
                if edge
                    && let Some((_, to)) = self.desk.panes.iter().find(|(other, _)| {
                        if k.code == K::Left {
                            other.right() <= r.x
                        } else {
                            other.x >= r.right()
                        }
                    })
                {
                    self.ws.focus(*to + 1);
                    return true;
                }
            }
            if k.code == K::F(4) {
                if self.desk.inline.take().is_some() {
                    return true;
                }
                self.config.studio.split = !self.config.studio.split;
                if !self.config.studio.split && self.desk.bridge.open {
                    self.link_action('l');
                }
                return true;
            }
            if matches!(k.code, K::Tab | K::BackTab) && !has_control(k) {
                let n = self.ws.len();
                let i = self.ws.active_index();
                let step = if k.code == K::BackTab { n - 1 } else { 1 };
                if let Some(to) = (1..n)
                    .map(|d| (i + d * step) % n)
                    .find(|&j| matches!(self.ws.windows()[j].content, Content::Editor(_)))
                {
                    self.ws.focus(to + 1);
                    return true;
                }
            }
        }
        false
    }
    pub fn render_studio(&mut self, f: &mut Frame, mut r: Rect) -> Rect {
        if r.height < 6 {
            return r;
        }
        let p = &self.pal;
        let mut x = r.x;
        for (i, window) in self.ws.windows().iter().enumerate() {
            if let Content::Editor(e) = &window.content {
                let name = format!(" {} × ", e.title());
                let b = Rect::new(x, r.y, crate::editor::view::display_width(&name) as u16, 1);
                if b.right() + 15 > r.right() {
                    break;
                }
                f.render_widget(
                    Paragraph::new(name).style(if i == self.ws.active_index() {
                        p.selected(p.fg(Slot::UiAccent))
                    } else {
                        p.base()
                    }),
                    b,
                );
                crate::hover::button(b);
                self.desk.files.push((b, i));
                x = b.right();
            }
        }
        let add = Rect::new(x, r.y, 3, 1);
        crate::hover::button(add);
        self.desk.buttons.push((add, Action::NewSketch));
        f.render_widget(Paragraph::new("[+]").style(p.fg(Slot::UiAccent)), add);
        r.y += 1;
        r.height -= 1;
        let wide = r.width >= 105;
        let compact = r.width < 52;
        let mut x = r.x;
        let (mut left_end, mut right_start) = (r.x, r.right());
        for (i, (title, key, action)) in [
            ("▶ Run", "Ctrl+U", Some(Action::Upload)),
            ("✓ Verify", "Ctrl+R", Some(Action::Verify)),
            ("Save", "Ctrl+S", Some(Action::Save)),
            ("Examples", "Alt+E", Some(Action::OpenExample)),
            ("Split", "Alt+S", None),
            ("Plotter", "Alt+P", None),
            ("", "", None),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 4 {
                left_end = x;
                x = x.max(r.right().saturating_sub(if wide {
                    39
                } else if compact {
                    16
                } else {
                    23
                }));
            }
            let label = if i == 6 {
                format!("[{} ▾]", self.config.studio.optimization)
            } else if wide {
                crate::keybindings::labels(format!("{title} ({key})"))
            } else if compact {
                ["Run", "Test", "Save", "Ex", "S", "Plot"][i].into()
            } else {
                title.into()
            };
            let b = Rect::new(x, r.y, crate::editor::view::display_width(&label) as u16, 1);
            if b.right() > r.right() {
                break;
            }
            if i == 4 {
                right_start = b.x;
            }
            let dim = match i {
                0 => !self.run_available(),
                5 => !self.plot_available(),
                _ => false,
            };
            let style = if dim {
                p.bg(Slot::UiBgElev).patch(crate::noboard::unavailable(p))
            } else {
                p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent))
            };
            f.render_widget(Paragraph::new(label).style(style), b);
            crate::hover::button(b);
            match action {
                Some(a) => self.desk.buttons.push((b, a)),
                None if i == 4 => self.desk.split_button = b,
                None if i == 5 => self.desk.plot_button = b,
                _ => self.desk.optimization = b,
            }
            x = b.right() + 1;
        }
        // [Sim] opens lowlvl-sim; it sits just left of Split/Plotter.
        if right_start.saturating_sub(left_end + 1) >= 16 {
            let sim = if self.desk.sim.live.is_some() {
                "[● Sim]"
            } else {
                "[Sim]"
            };
            let w = crate::editor::view::display_width(sim) as u16;
            let b = Rect::new(right_start - w - 1, r.y, w, 1);
            f.render_widget(
                Paragraph::new(sim).style(p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent2))),
                b,
            );
            crate::hover::button(b);
            self.desk.buttons.push((b, Action::CircuitSimulator));
            right_start = b.x;
        }
        // [Mode: …] badge between the left buttons and Split/Plotter.
        let gap = right_start.saturating_sub(left_end + 1);
        if gap >= 8 {
            let badge = self.mode_info().badge();
            let label = crate::editor::view::clip(&format!("[{badge}]"), gap as usize);
            let b = Rect::new(
                left_end,
                r.y,
                crate::editor::view::display_width(&label) as u16,
                1,
            );
            f.render_widget(
                Paragraph::new(label).style(p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent2))),
                b,
            );
            crate::hover::button(b);
            self.desk.buttons.push((b, Action::ProjectMode));
        }
        r.y += 1;
        r.height -= 1;
        self.desk.toolbar_end = r.y;
        if self.code_split() && r.height >= 8 && r.width >= 56 {
            self.desk.bridge.button = Rect::new(r.x, r.y, r.width.min(22), 1);
            crate::hover::button(self.desk.bridge.button);
            let label = crate::platform_hint("[Alt+L] Link A ↔ B");
            let title = self
                .project
                .as_ref()
                .map(|p| p.name.as_str())
                .unwrap_or("untitled");
            f.render_widget(
                Paragraph::new(format!(
                    " {label}    {title}   {}",
                    self.selected_port.as_deref().unwrap_or("auto")
                ))
                .style(p.fg(Slot::UiAccent)),
                Rect::new(r.x, r.y, r.width, 1),
            );
            r.y += 1;
            r.height -= 1;
            self.desk.toolbar_end = r.y;
        }
        let idx = self.ws.active_index();
        self.desk.debug_area = Rect::default();
        if self.desk.debug.is_some() && r.height >= 11 {
            let h = (r.height * 2 / 5).clamp(6, 16);
            r.height -= h;
            let area = Rect::new(r.x, r.bottom(), r.width, h);
            self.desk.debug_area = area;
            if let Some(d) = &mut self.desk.debug {
                crate::debugger::render(d, f, area, p);
            }
        } else if let Some(id) = self.desk.output
            && r.height >= 11
            && let Some(w) = self.ws.get_mut_by_id(id)
            && let Content::Output(o) = &mut w.content
        {
            let h = (r.height / 3).clamp(5, 12);
            r.height -= h;
            let out = Rect::new(r.x, r.bottom(), r.width, h);
            self.desk.console = out;
            let b = ratatui::widgets::Block::bordered()
                .title(format!(
                    " {} · Integrated Compile & Test Terminal ",
                    o.title
                ))
                .border_style(p.border(false))
                .title_style(p.title(false));
            o.render(f, b.inner(out), p, false, "·");
            f.render_widget(b, out);
            if let Some(d) = self.diags.current() {
                r.height -= 1;
                self.desk.problem = Rect::new(r.x, r.bottom(), r.width, 1);
                f.render_widget(
                    Paragraph::new(format!(" F8 › {}", d.message)).style(p.fg(Slot::DiagError)),
                    self.desk.problem,
                );
            }
        }
        if let Some(port) = &self.desk.inline
            && let Some(i) = self
                .ws
                .index_of(&crate::workspace::WindowKey::Plot(port.clone()))
            && let Content::Plot(v) = &mut self.ws.windows_mut()[i].content
        {
            let right = Rect::new(r.x + r.width / 2, r.y, r.width - r.width / 2, r.height);
            r.width /= 2;
            self.desk.plot_area = right;
            let connected = self.serial.contains_key(port);
            let advanced = self.config.plotter_mode == PlotMode::Advanced;
            let area = v.link_header(f, right, p, connected, advanced);
            if advanced {
                v.advanced(f, area, p, &self.config.studio);
            } else {
                v.render(f, area, p, connected);
            }
        }
        if self.code_split()
            && r.width >= 56
            && let Some(j) = self
                .ws
                .windows()
                .iter()
                .enumerate()
                .filter(|(j, w)| *j != idx && matches!(w.content, Content::Editor(_)))
                .max_by_key(|(_, w)| {
                    self.project.as_ref().is_some_and(|project| {
                        w.content_path()
                            .is_some_and(|path| !path.starts_with(&project.root))
                    })
                })
                .map(|(j, _)| j)
        {
            if self.desk.bridge.open && r.height > 12 {
                let paths = [idx.min(j), idx.max(j)]
                    .map(|i| self.ws.windows()[i].content_path().unwrap_or_default());
                let roots = paths.each_ref().map(|path| self.desk.bridge.root_for(path));
                let active = roots[usize::from(idx > j)].clone();
                self.desk
                    .bridge
                    .pair(roots, &active, self.selected_port.clone());
                r.height -= 7;
                self.desk
                    .bridge
                    .draw(f, p, Rect::new(r.x, r.bottom(), r.width, 7));
            }
            let mut left = r;
            left.width = (r.width - 1) / 2;
            let right = Rect::new(left.right() + 1, r.y, r.width - left.width - 1, r.height);
            let (active, other) = if idx < j {
                (left, right)
            } else {
                (right, left)
            };
            f.render_widget(
                Paragraph::new("│\n".repeat(r.height.into())).style(p.border(false)),
                Rect::new(left.right(), r.y, 1, r.height),
            );
            if let Content::Editor(e) = &mut self.ws.windows_mut()[j].content {
                view::render(
                    e,
                    f,
                    other,
                    p,
                    &ViewOpts {
                        syntax: self.config.studio.syntax,
                        diags: &[],
                        gutter_icons: false,
                        inline_text: false,
                        focused: false,
                        breakpoints: None,
                        exec_line: None,
                    },
                );
            }
            self.desk.panes.push((other, j));
            r = active;
        }
        self.desk.panes.push((r, idx));
        r
    }
    /// Which OS pointer suits a cell: a text caret over the editor, a
    /// left-right resize arrow on Plotter cursors A/B (lowlvl-desktop).
    pub fn pointer_shape(&self, x: u16, y: u16) -> crate::Pointer {
        use crate::Pointer;
        let pt = (x, y).into();
        if !self.overlays.is_empty() || self.desk.dialog.is_some() {
            return if self.desk.hover.at(x, y).is_some() {
                Pointer::Hand
            } else {
                Pointer::Default
            };
        }
        let hand = if self.desk.hover.at(x, y).is_some() {
            Pointer::Hand
        } else {
            Pointer::Default
        };
        let plot = |v: &crate::views::serial::PlotView, area: Rect| {
            let area = if v.body.height > 0 { v.body } else { area };
            if self.config.plotter_mode == PlotMode::Advanced
                && v.near_cursor(area, &self.config.studio, x, y)
            {
                Pointer::ResizeHorizontal
            } else {
                hand
            }
        };
        if self.desk.plot_area.contains(pt)
            && let Some(port) = &self.desk.inline
            && let Some(i) = self
                .ws
                .index_of(&crate::workspace::WindowKey::Plot(port.clone()))
            && let Content::Plot(v) = &self.ws.windows()[i].content
        {
            return plot(v, self.desk.plot_area);
        }
        match &self.ws.active().content {
            Content::Plot(v) => plot(v, self.desk.main),
            Content::Editor(_) if self.desk.panes.iter().any(|(r, _)| r.contains(pt)) => {
                Pointer::Text
            }
            Content::Manager(m) if m.typing && y == self.desk.main.y => Pointer::Text,
            _ => hand,
        }
    }
    pub(crate) fn key_click(&mut self, code: K) {
        self.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }
    pub fn mouse(&mut self, mut m: MouseEvent) {
        // Many macOS terminals send Shift + wheel as horizontal scrolling;
        // Shift + wheel means vertical zoom in the plotter, so map it back.
        if m.modifiers.contains(KeyModifiers::SHIFT) {
            m.kind = match m.kind {
                M::ScrollLeft => M::ScrollUp,
                M::ScrollRight => M::ScrollDown,
                k => k,
            };
        }
        let (x, y) = (m.column, m.row);
        let pt = (x, y).into();
        let click = matches!(m.kind, M::Down(MouseButton::Left));
        let drag = matches!(m.kind, M::Drag(MouseButton::Left));
        let wheel = match m.kind {
            M::ScrollDown => 1,
            M::ScrollUp => -1,
            _ => 0,
        };
        if self.desk.choice.is_some() {
            let r = self.desk.choice_area;
            if click && r.contains(pt) && y - r.y < 9 {
                self.key_click(K::Char((b'1' + (y - r.y) as u8) as char));
            }
            return;
        }
        if self.desk.standalone.is_some() {
            if let Content::Plot(v) = &mut self.ws.active_mut().content {
                if click && let Some(&(_, key)) = v.header_hits.iter().find(|(r, _)| r.contains(pt))
                {
                    let (port, garbled, suggest) = (v.port.clone(), v.garbled(), v.suggest);
                    self.plot_header_click(key, &port, garbled, suggest);
                    return;
                }
                let area = if v.body.height > 0 {
                    v.body
                } else {
                    self.screen
                };
                v.pointer(area, m, &self.config.studio);
            }
            return;
        }
        if self.overlays.is_empty()
            && self.desk.plot_area.contains(pt)
            && let Some(port) = &self.desk.inline
            && let Some(i) = self
                .ws
                .index_of(&crate::workspace::WindowKey::Plot(port.clone()))
            && let Content::Plot(v) = &mut self.ws.windows_mut()[i].content
        {
            if click && let Some(&(_, key)) = v.header_hits.iter().find(|(r, _)| r.contains(pt)) {
                let (port, garbled, suggest) = (v.port.clone(), v.garbled(), v.suggest);
                self.plot_header_click(key, &port, garbled, suggest);
                return;
            }
            let area = if v.body.height > 0 {
                v.body
            } else {
                self.desk.plot_area
            };
            v.pointer(area, m, &self.config.studio);
            return;
        }
        if self.desk.dialog.is_some() {
            if click {
                self.dialog_click(x, y)
            } else if wheel != 0 {
                self.key_click(if wheel > 0 { K::Down } else { K::Up })
            }
            return;
        }
        if !click
            && wheel == 0
            && !matches!(
                m.kind,
                M::Drag(MouseButton::Left) | M::Up(MouseButton::Left)
            )
        {
            return;
        }
        if click
            && y == 0
            && matches!(
                self.overlays.last(),
                None | Some(Overlay::Packages | Overlay::Rtos | Overlay::Prefs { .. })
            )
            && let Some((_, n)) = self.desk.tabs.iter().find(|(b, _)| b.contains(pt))
        {
            self.workspace_tab(*n as u8);
            return;
        }
        if self.overlays.is_empty()
            && wheel != 0
            && let Content::Manager(m) = &mut self.ws.active_mut().content
        {
            m.details = x >= self.screen.width * 43 / 100;
            self.key_click(if wheel > 0 { K::Down } else { K::Up });
            return;
        }
        if let Some(ov) = self.overlays.last() {
            if wheel != 0 {
                if matches!(ov, Overlay::Prefs { .. }) {
                    self.settings_wheel(x, wheel > 0);
                    return;
                }
                if matches!(ov, Overlay::Rtos) {
                    self.rtos_wheel(x, y, wheel > 0);
                    return;
                }
                if matches!(ov, Overlay::Packages) && x >= self.screen.width * 5 / 12 {
                    self.key_click(if wheel > 0 { K::PageDown } else { K::PageUp });
                } else {
                    self.key_click(if wheel > 0 { K::Down } else { K::Up });
                }
                return;
            }
            if !click {
                return;
            }
            match ov {
                Overlay::BoardUpdate { .. } => {
                    use crate::boardglue::Phase;
                    let r = crate::boardglue::board_area(self.screen);
                    if matches!(self.boards.phase, Phase::Rosetta | Phase::Failed) {
                        let logged = self
                            .boards
                            .failure
                            .as_ref()
                            .is_some_and(|f| f.path.is_some());
                        if let Some(key) = recovery_hit(r, self.boards.phase, logged, x, y) {
                            self.key_click(key);
                        }
                    } else if let Some(yes) = crate::boardglue::board_click(self.screen, x, y) {
                        self.key_click(K::Char(if yes { 'y' } else { 'n' }));
                    }
                }
                Overlay::Prefs { .. } => self.settings_click(x, y),
                Overlay::Storage => self.storage_click(x, y),
                Overlay::Packages => self.package_click(x, y),
                Overlay::Rtos => self.rtos_click(x, y),
                Overlay::ThemePicker { sel, .. } => {
                    let r = crate::widgets::centered(
                        self.screen,
                        self.screen.width.saturating_sub(6).min(136),
                        self.screen.height.saturating_sub(4).min(44),
                    );
                    let top = r.y + 3 + u16::from(r.width < 109);
                    let footer = r.bottom().saturating_sub(2);
                    let h = footer.saturating_sub(top);
                    let step = if h >= 26 {
                        3
                    } else if h >= 18 {
                        2
                    } else {
                        1
                    };
                    if y >= footer {
                        self.key_click(if x < r.x + r.width / 2 {
                            K::Esc
                        } else {
                            K::Enter
                        });
                    } else if y < top {
                        self.key_click(K::Tab)
                    } else {
                        let count = ((h - u16::from(step == 3)) / step).max(1) as usize;
                        let i = (*sel + 1).saturating_sub(count) + ((y - top) / step) as usize;
                        let old = *sel;
                        for _ in 0..old.abs_diff(i) {
                            self.key_click(if old < i { K::Down } else { K::Up });
                        }
                        if old == i {
                            self.key_click(K::Enter);
                        }
                    }
                }
                Overlay::Confirm { body, .. } => {
                    let r =
                        crate::widgets::centered(self.screen, 64, body.lines().count() as u16 + 4);
                    if r.contains(pt) && y + 1 == r.bottom() {
                        match x - r.x {
                            1..=7 => self.key_click(K::Char('y')),
                            9..=15 => self.key_click(K::Char('n')),
                            17..=27 => self.key_click(K::Esc),
                            _ => {}
                        }
                    }
                }
                Overlay::Info { .. } => self.key_click(K::Esc),
                Overlay::Changelog { .. } => {
                    if let Some(key) = crate::changelog::click(self.screen, x, y) {
                        self.key_click(key);
                    }
                }
                Overlay::Install { body, then, .. } => {
                    if let Some(key) = crate::install::click(self.screen, body, then, x, y) {
                        self.key_click(key);
                    }
                }
                Overlay::NoBoard { .. } => {
                    if let Some(key) = self.no_board_click(x, y) {
                        self.key_click(key);
                    }
                }
                Overlay::Palette { sel, input } => {
                    self.list_click(y, *sel, self.palette_items(&input.text).len())
                }
                Overlay::Picker {
                    sel, items, input, ..
                } => self.list_click(y, *sel, Self::picker_filter(items, &input.text).len()),
                Overlay::Prompt { .. } => {
                    let r = crate::widgets::centered(
                        self.screen,
                        self.screen.width.saturating_sub(4).clamp(30, 70),
                        5,
                    );
                    if r.contains(pt) && y + 1 == r.bottom() {
                        match x - r.x {
                            1..=10 => self.key_click(K::Enter),
                            12..=23 => self.key_click(K::Esc),
                            _ => {}
                        }
                    } else if y == r.y + 1
                        && let Some(Overlay::Prompt { input, .. }) = self.overlays.last_mut()
                    {
                        input.click_col(x.saturating_sub(r.x + 3) as usize);
                    }
                }
                _ => {}
            }
            return;
        }
        if y == 0 && click {
            if self.desk.filter_hit.contains(pt) {
                self.key_click(K::Char('f'));
            } else if let Some((_, i)) = self.desk.modules.iter().find(|(r, _)| r.contains(pt)) {
                self.open_module(*i);
            } else if x >= self.meter_start {
                self.dispatch(Action::CycleTelemetry);
            } else if let Some((_, i)) = self.desk.tabs.iter().find(|(b, _)| b.contains(pt)) {
                self.workspace_tab(*i as u8);
            }
            return;
        }
        let main = self.desk.main;
        if click && y + 2 == self.screen.bottom() && self.diags.banner_visible(self.styles()) {
            if x + 14 >= self.screen.right() {
                self.diags.banner_dismissed = true;
                self.banner_armed = false;
            } else {
                self.jump_to_current_diag();
            }
            return;
        }
        if y >= main.bottom() && click && self.diags.drawer_open {
            let items = self.diags.drawer_items();
            if let Some(i) = items.get(y.saturating_sub(main.bottom() + 1) as usize) {
                self.diags.cursor = *i;
                self.jump_to_current_diag();
            }
            return;
        }
        if self.desk.problem.contains(pt) && click {
            self.jump_to_current_diag();
            return;
        }
        if self.desk.console.contains(pt) {
            if let Some(id) = self.desk.output
                && let Some(w) = self.ws.get_mut_by_id(id)
                && let Content::Output(o) = &mut w.content
            {
                o.scroll(-wheel * 3);
            }
            if click
                && let Some(i) = self
                    .ws
                    .windows()
                    .iter()
                    .position(|w| Some(w.id) == self.desk.output)
            {
                self.ws.focus(i + 1);
            }
            return;
        }
        if let Content::Plot(v) = &mut self.ws.active_mut().content {
            if click && let Some(&(_, key)) = v.header_hits.iter().find(|(r, _)| r.contains(pt)) {
                let (port, garbled, suggest) = (v.port.clone(), v.garbled(), v.suggest);
                if key == 'm' {
                    self.toggle_plot_mode();
                } else {
                    self.baud_action(&port, garbled, suggest);
                }
                return;
            }
            // the link header sits above the plot; plot clicks are relative to it
            let main = if v.body.height > 0 { v.body } else { main };
            if self.config.plotter_mode == PlotMode::Advanced {
                if click && y == main.y && x >= main.x {
                    let mut col = main.x;
                    for &(key, label) in crate::views::scope::KEYS {
                        col += label.len() as u16 + 3;
                        if x < col {
                            if key == 'p' {
                                self.settings(2);
                                return;
                            }
                            break;
                        }
                    }
                }
                v.pointer(main, m, &self.config.studio);
                return;
            }
            if wheel != 0 {
                self.key_click(K::Char(if wheel > 0 { '-' } else { '+' }));
            } else if click && y == main.y && x < main.x + 10 {
                self.settings(2);
            } else if click && let Some(i) = v.channel_hits.iter().position(|r| r.contains(pt)) {
                v.hidden ^= 1 << i;
            } else if click {
                self.key_click(K::Char(' '));
            }
            return;
        }
        if wheel != 0 {
            let key = if matches!(
                self.ws.active().content,
                Content::Output(_) | Content::Serial(_)
            ) {
                if wheel > 0 { K::PageDown } else { K::PageUp }
            } else if wheel > 0 {
                K::Down
            } else {
                K::Up
            };
            self.key_click(key);
            return;
        }
        if let Content::Serial(v) = &mut self.ws.active_mut().content {
            if click || drag {
                if y + 2 == main.bottom() {
                    v.input.click_col(x.saturating_sub(main.x + 2) as usize);
                } else if click
                    && let Some(&(_, key)) = v.controls.iter().find(|(rect, _)| rect.contains(pt))
                {
                    match key {
                        'b' => self.key_click(K::F(3)),
                        'n' => self.key_click(K::F(4)),
                        's' => self.key_click(K::Enter),
                        'p' => {
                            v.paused = !v.paused;
                            if !v.paused {
                                v.scroll_back = 0;
                            }
                        }
                        key => self.serial_key(&KeyEvent::new(K::Char(key), KeyModifiers::CONTROL)),
                    }
                }
            }
            return;
        }
        if !click && !(drag && self.desk.panes.iter().any(|(b, _)| b.contains(pt))) {
            return;
        }
        if self.desk.optimization.contains(pt) {
            self.config.studio.optimization = match self.config.studio.optimization.as_str() {
                "-O0" => "-O2",
                "-O2" => "-Os",
                "-Os" => "-Oz",
                _ => "-O0",
            }
            .into();
            self.save_config();
            return;
        }
        if let Some(&(b, i)) = self.desk.files.iter().find(|(b, _)| b.contains(pt)) {
            self.ws.focus(i + 1);
            if x + 2 >= b.right() {
                self.dispatch(Action::CloseWindow);
            }
            return;
        }
        if self.desk.bridge.button.contains(pt) {
            self.link_action('l');
            return;
        }
        if self.desk.bridge.panel.contains(pt) {
            if y == self.desk.bridge.panel.y + 1 {
                self.link_action(match x - self.desk.bridge.panel.x {
                    0..=11 => 'c',
                    12..=25 => 'x',
                    26..=37 => 'a',
                    38..=49 => 'b',
                    50..=72 => 'h',
                    _ => 'l',
                });
            }
            return;
        }
        if self.desk.debug_area.contains(pt) {
            if !drag {
                self.debug_click(x, y);
            }
            return;
        }
        if self.desk.plot_button.contains(pt) {
            self.plot_prompt();
            return;
        }
        if self.desk.split_button.contains(pt) {
            self.key_click(K::F(4));
            return;
        }
        if let Some((_, a)) = self.desk.buttons.iter().find(|(b, _)| b.contains(pt)) {
            self.dispatch(*a);
            return;
        }
        if let Some(&(r, i)) = self.desk.panes.iter().find(|(b, _)| b.contains(pt)) {
            let inline =
                self.ws.active_index() == i && self.styles().contains(&DiagnosticStyle::Inline);
            self.ws.focus(i + 1);
            let path = self.ws.active().content_path();
            let bp = self.bp_lines(path.as_deref()).is_some();
            if let Content::Editor(e) = &mut self.ws.active_mut().content {
                let gutter =
                    e.len_lines().to_string().len().max(3) + 1 + if inline || bp { 2 } else { 0 };
                let line = (e.scroll_top + (y - r.y) as usize).min(e.len_lines().saturating_sub(1));
                // A click in the gutter toggles a breakpoint.
                if bp
                    && !drag
                    && ((x - r.x) as usize) < gutter
                    && let Some(path) = path
                {
                    self.toggle_breakpoint(path, line as u32 + 1);
                    return;
                }
                let desired = ((x - r.x) as usize).saturating_sub(gutter) + e.scroll_left;
                let text = e.line(line);
                let (mut lo, mut hi) = (0, text.chars().count());
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if view::display_col(&text, mid, e.tab_width.max(1)) < desired {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if drag {
                    e.drag_to(line, lo);
                } else {
                    e.set_cursor_line_col(line, lo);
                }
            }
            return;
        }
        let row = y.saturating_sub(main.y) as usize;
        match &mut self.ws.active_mut().content {
            Content::Home => {
                if let Some((_, i)) = self.desk.home.iter().find(|(b, _)| b.contains(pt)) {
                    self.home_sel = *i;
                    self.key_click(K::Enter);
                } else if x > main.width / 3 && x < main.width * 2 / 3 {
                    self.key_click(K::Char('f'));
                }
            }
            Content::Doctor(d) => {
                let n = d.report.as_ref().map_or(0, |r| r.checks.len());
                let i = d
                    .selected
                    .saturating_sub(main.height.saturating_sub(7) as usize)
                    + row.saturating_sub(3);
                if i < n {
                    if i == d.selected {
                        self.key_click(K::Enter)
                    } else {
                        d.selected = i
                    }
                }
            }
            Content::Manager(v) => {
                let lib = v.kind == crate::views::manager::ManagerKind::Libraries;
                if let Some(&(_, n)) = v.switch_hits.iter().find(|(r, _)| r.contains(pt)) {
                    if n == 2 {
                        self.show_packages();
                    } else if n == 3 {
                        self.open_rtos_manager(crate::rtos_ui::Panel::Catalog);
                    }
                    return;
                }
                if let Some(&(_, key)) = v
                    .action_hits
                    .iter()
                    .chain(&v.hits)
                    .find(|(r, _)| r.contains(pt))
                {
                    v.typing = false;
                    self.key_click(match key {
                        '\n' => K::Enter,
                        '\x1b' => K::Esc,
                        c => K::Char(c),
                    });
                    return;
                }
                if row != 0 {
                    v.typing = false;
                }
                let right = x >= main.width * 43 / 100;
                let h = main.height as usize;
                if row == 0 {
                    if !lib && !v.searching {
                        self.key_click(K::Char('/'));
                        return;
                    }
                    v.typing = true;
                    v.query.click_col(x.saturating_sub(30) as usize);
                    return;
                }
                let code = if row == 1 && lib {
                    if x < 30 {
                        K::Char('f')
                    } else if x < 64 {
                        K::Char('g')
                    } else {
                        return;
                    }
                } else if row == h.saturating_sub(2) && lib {
                    if x < 26 {
                        K::Enter
                    } else if x < 42 {
                        K::Char('d')
                    } else if x < 64 {
                        K::Char('a')
                    } else if x < 78 {
                        K::Char('/')
                    } else {
                        K::Esc
                    }
                } else if row == 1 {
                    if x < 26 {
                        K::Char('+')
                    } else if lib {
                        K::Char('f')
                    } else if x < 48 {
                        K::Char('p')
                    } else {
                        K::Char('t')
                    }
                } else if row == h.saturating_sub(2) {
                    if x < 31 {
                        K::Char('i')
                    } else if x < 44 {
                        K::Char('d')
                    } else if x < 70 {
                        K::Char(if lib { 'a' } else { 's' })
                    } else {
                        K::Esc
                    }
                } else if right {
                    v.details = true;
                    if v.form.is_some() {
                        let i = row.saturating_sub(3);
                        if i < if lib { 1 } else { 8 } {
                            v.form = Some(i);
                            return;
                        }
                        if i != if lib { 1 } else { 8 } {
                            return;
                        }
                        if x >= main.right().saturating_sub(15) {
                            K::Esc
                        } else {
                            K::Enter
                        }
                    } else if v.my_view() {
                        return;
                    } else if v.items.is_empty() {
                        K::Char('+')
                    } else if lib {
                        return;
                    } else if row == 5 {
                        K::Char('s')
                    } else {
                        v.offset = (v.offset + row.saturating_sub(6))
                            .min(v.names().len().saturating_sub(1));
                        if row >= 6 && click && v.included().get(v.offset).is_some() {
                            self.key_click(K::Char('s'))
                        }
                        return;
                    }
                } else {
                    v.details = false;
                    v.typing = false;
                    v.form = None;
                    let first = (v.sel + 1).saturating_sub(h.saturating_sub(6) / 2);
                    v.sel =
                        (first + row.saturating_sub(3) / 2).min(v.items.len().saturating_sub(1));
                    v.offset = 0;
                    return;
                };
                self.key_click(code);
            }
            Content::Memory(v) if row >= 7 => {
                if v.show_sections {
                    v.sel = v.sel.saturating_add(row - 7).min(
                        v.report
                            .sections
                            .iter()
                            .filter(|s| s.size > 0)
                            .count()
                            .saturating_sub(1),
                    );
                } else {
                    let h = main.height.saturating_sub(9) as usize;
                    let start = v.sel.saturating_sub(h.saturating_sub(1));
                    v.sel = (start + row - 7).min(v.filtered().len().saturating_sub(1));
                }
            }
            _ => {}
        }
    }
    fn list_click(&mut self, y: u16, sel: usize, count: usize) {
        let screen = if matches!(self.overlays.last(), Some(Overlay::Picker { .. })) {
            self.desk.picker_screen(self.screen)
        } else {
            self.screen
        };
        let area = crate::overlays::list_rect(screen, count);
        let top = area.y + 2;
        if y < top || y >= area.bottom().saturating_sub(1) {
            return;
        }
        let i =
            (sel + 1).saturating_sub(area.height.saturating_sub(3) as usize) + (y - top) as usize;
        if i >= count {
            return;
        }
        for _ in 0..sel.abs_diff(i) {
            self.key_click(if sel < i { K::Down } else { K::Up });
        }
        if i == sel {
            self.key_click(K::Enter);
        }
    }
}

fn recovery_hit(
    r: Rect,
    phase: crate::boardglue::Phase,
    logged: bool,
    x: u16,
    y: u16,
) -> Option<K> {
    use crate::boardglue::Phase;
    if y != r.bottom().saturating_sub(2)
        || !r
            .inner(ratatui::layout::Margin::new(1, 1))
            .contains((x, y).into())
    {
        return None;
    }
    match (phase, logged, x - r.x) {
        (Phase::Rosetta, _, 2..=29) => Some(K::Char('r')),
        (Phase::Rosetta, _, 32..=43)
        | (Phase::Failed, true, 19..=29)
        | (Phase::Failed, false, 2..=12) => Some(K::Esc),
        (Phase::Failed, true, 2..=17) => Some(K::Enter),
        (Phase::Failed, true, 33..=41) | (Phase::Failed, false, 15..=23) => Some(K::Char('r')),
        _ => None,
    }
}

#[test]
fn recovery_buttons_match_visible_actions() {
    use crate::boardglue::Phase::{Failed, Rosetta};
    for width in [80, 152] {
        let r = crate::boardglue::board_area(Rect::new(0, 0, width, 42));
        let hit = |phase, log, dx: u16| recovery_hit(r, phase, log, r.x + dx, r.bottom() - 2);
        assert_eq!(hit(Rosetta, true, 3), Some(K::Char('r')));
        assert_eq!(hit(Rosetta, true, 34), Some(K::Esc));
        assert_eq!(hit(Rosetta, true, 30), None);
        assert_eq!(hit(Failed, true, 3), Some(K::Enter));
        assert_eq!(hit(Failed, true, 21), Some(K::Esc));
        assert_eq!(hit(Failed, false, 3), Some(K::Esc));
        assert_eq!(hit(Failed, true, 35), Some(K::Char('r')));
        assert_eq!(hit(Failed, false, 16), Some(K::Char('r')));
    }
}

impl App {
    /// A click on the Plotter header's `[Baud]` (`b`) or `[Mode]` (`m`) chip.
    pub(crate) fn plot_header_click(&mut self, key: char, port: &str, garbled: bool, suggest: u32) {
        if key == 'm' {
            self.toggle_plot_mode();
        } else if port != crate::views::serial::HOST {
            self.baud_action(port, garbled, suggest);
        }
    }
}
