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
    pub filter: usize,
    pub prefs: crate::views::preferences::Settings,
    pub packages: crate::packages::Manager,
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
        self.toolbar_end = 0;
        self.home.clear();
        self.tabs.clear();
        self.modules.clear();
        self.filter_hit = Rect::default();
        self.panes.clear();
        self.buttons.clear();
        self.split_button = Rect::default();
        self.optimization = Rect::default();
        self.files.clear();
        self.console = Rect::default();
        self.problem = Rect::default();
    }
}
pub(crate) fn mod_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    }
}
impl App {
    pub(crate) fn tab_number(&self) -> u8 {
        match self.overlays.last() {
            Some(Overlay::Prefs { .. }) => 6,
            Some(Overlay::Packages) => self.desk.packages.module_tab(),
            _ => match self.ws.active().content {
                Content::Home => 1,
                Content::Serial(_) => 3,
                Content::Plot(_) => 4,
                Content::Doctor(_) => 6,
                Content::Manager(_) | Content::Memory(_) => 1,
                _ => 2,
            },
        }
    }
    pub(crate) fn workspace_tab(&mut self, n: u8) {
        if n == self.tab_number() && !(n == 1 && !matches!(self.ws.active().content, Content::Home))
        {
            return;
        }
        match n {
            5 => self.show_packages(),
            6 => self.settings(0),
            7 | 8 if self.unlocked((n - 7) as usize) => self.open_module((n - 7) as usize),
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
            if k.code == K::F(4) {
                self.config.studio.split = !self.config.studio.split;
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
        let m = mod_key();
        for (i, window) in self.ws.windows().iter().enumerate() {
            if let Content::Editor(e) = &window.content {
                let name = format!(" {}{} × ", if e.is_dirty() { "● " } else { "" }, e.title());
                let b = Rect::new(x, r.y, crate::editor::view::display_width(&name) as u16, 1);
                if b.right() + 15 > r.right() {
                    break;
                }
                f.render_widget(
                    Paragraph::new(name).style(if i == self.ws.active_index() {
                        p.bg(Slot::UiSelectionBg).patch(p.fg(Slot::UiAccent))
                    } else {
                        p.base()
                    }),
                    b,
                );
                self.desk.files.push((b, i));
                x = b.right();
            }
        }
        let add = Rect::new(x, r.y, 3, 1);
        self.desk.buttons.push((add, Action::NewSketch));
        f.render_widget(Paragraph::new("[+]").style(p.fg(Slot::UiAccent)), add);
        self.desk.optimization = Rect::new(r.right().saturating_sub(10), r.y, 10, 1);
        f.render_widget(
            Paragraph::new(format!("[ {} ▾ ]", self.config.studio.optimization))
                .style(p.fg(Slot::UiAccent2)),
            self.desk.optimization,
        );
        r.y += 1;
        r.height -= 1;
        x = r.x;
        let compact = r.width < 125;
        let verify = if compact {
            "Verify"
        } else {
            "Verify / Compile"
        };
        let run = if compact { "Run" } else { "Upload / Run" };
        for (label, action) in [
            (format!("[{m}+O] Open"), Some(Action::Open)),
            (format!("[{m}+S] Save"), Some(Action::Save)),
            (format!("[{m}+R] {verify}"), Some(Action::Verify)),
            (format!("[{m}+U] {run}"), Some(Action::Upload)),
            ("[F4] Split".into(), None),
            ("[F8] Problems".into(), Some(Action::NextDiagnostic)),
            (format!("[{m}+W] Close"), Some(Action::CloseWindow)),
            (format!("[{m}+N] New"), Some(Action::NewSketch)),
        ] {
            if x + label.len() as u16 > r.right() && r.height > 5 {
                r.y += 1;
                r.height -= 1;
                x = r.x;
            }
            let b = Rect::new(x, r.y, label.len() as u16, 1);
            if b.right() > r.right() {
                break;
            }
            f.render_widget(
                Paragraph::new(label).style(p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent))),
                b,
            );
            if let Some(a) = action {
                self.desk.buttons.push((b, a))
            } else {
                self.desk.split_button = b
            }
            x = b.right() + 1;
        }
        r.y += 1;
        r.height -= 1;
        self.desk.toolbar_end = r.y;
        if r.height >= 10 {
            f.render_widget(
                Paragraph::new(
                    " #pre    kw    type    fn()    {struct}    CONST    0xFF    \"str\"    //cmt",
                )
                .style(p.fg(Slot::UiMuted)),
                Rect::new(r.x, r.y, r.width, 1),
            );
            r.y += 1;
            r.height -= 1;
        }
        let idx = self.ws.active_index();
        if let Some(id) = self.desk.output
            && r.height >= 11
            && let Some(w) = self.ws.get_mut_by_id(id)
            && let Content::Output(o) = &mut w.content
        {
            let h = (r.height / 3).clamp(5, 12);
            r.height -= h;
            let out = Rect::new(r.x, r.bottom(), r.width, h);
            self.desk.console = out;
            let b = ratatui::widgets::Block::bordered()
                .title(" Integrated Compile & Test Terminal ")
                .border_style(p.border(false));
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
        if self.config.studio.split
            && r.width >= 56
            && let Some(j) = self.ws.windows().iter().enumerate().find_map(|(j, w)| {
                (idx != j && matches!(w.content, Content::Editor(_))).then_some(j)
            })
        {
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
                    },
                );
            }
            self.desk.panes.push((other, j));
            r = active;
        }
        self.desk.panes.push((r, idx));
        r
    }
    pub(crate) fn key_click(&mut self, code: K) {
        self.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }
    pub fn mouse(&mut self, m: MouseEvent) {
        let (x, y) = (m.column, m.row);
        let pt = (x, y).into();
        let click = matches!(m.kind, M::Down(MouseButton::Left));
        let wheel = match m.kind {
            M::ScrollDown => 1,
            M::ScrollUp => -1,
            _ => 0,
        };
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
                None | Some(Overlay::Packages | Overlay::Prefs { .. })
            )
            && let Some((_, n)) = self.desk.tabs.iter().find(|(b, _)| b.contains(pt))
        {
            self.workspace_tab(*n as u8);
            return;
        }
        if let Some(ov) = self.overlays.last() {
            if wheel != 0 {
                if matches!(ov, Overlay::Packages) && x >= (self.screen.width * 2 / 5).min(50) {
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
                    if let Some(yes) = crate::boardglue::board_click(self.screen, x, y) {
                        self.key_click(K::Char(if yes { 'y' } else { 'n' }));
                    }
                }
                Overlay::Prefs { .. } => self.settings_click(x, y),
                Overlay::Packages => self.package_click(x, y),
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
                Overlay::Confirm { .. } => self.key_click(if x < self.screen.width / 2 {
                    K::Esc
                } else {
                    K::Enter
                }),
                Overlay::Info { .. } => self.key_click(K::Esc),
                Overlay::Palette { sel, input } => {
                    self.list_click(y, *sel, self.palette_items(&input.text).len())
                }
                Overlay::Picker {
                    sel, items, input, ..
                } => self.list_click(y, *sel, Self::picker_filter(items, &input.text).len()),
                _ => self.key_click(K::Enter),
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
        if !click {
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
            if let Content::Editor(e) = &mut self.ws.active_mut().content {
                let gutter =
                    e.len_lines().to_string().len().max(3) + 1 + if inline { 2 } else { 0 };
                let line = (e.scroll_top + (y - r.y) as usize).min(e.len_lines() - 1);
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
                e.set_cursor_line_col(line, lo);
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
                if row < 4 {
                    return;
                }
                let i = v.sel.saturating_sub(main.height.saturating_sub(6) as usize) + row - 4;
                if i < v.items.len()
                    && v.kind == crate::views::manager::ManagerKind::Libraries
                    && x >= main.width.saturating_sub(24)
                {
                    v.sel = i;
                    self.manager_key(&KeyEvent::new(K::Char('h'), KeyModifiers::ALT));
                    return;
                }
                if i < v.items.len() {
                    if i == v.sel {
                        self.key_click(K::Enter)
                    } else {
                        v.sel = i
                    }
                }
            }
            Content::Memory(v) => {
                v.sel = row
                    .saturating_sub(7)
                    .min(v.report.symbols.len().saturating_sub(1))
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
