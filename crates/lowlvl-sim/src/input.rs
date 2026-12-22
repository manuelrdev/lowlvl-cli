// SPDX-License-Identifier: Apache-2.0
//! Mouse and keyboard handling. Coordinates are logical pixels.

use crate::app::{Action, App, Drag, Focus, Sel, Tab, Wiring, inside};
use crate::theme::Performance;
use lowlvl_sim_core::part::Kind;
use lowlvl_sim_core::project::prop_f32;
use lowlvl_sim_core::runner::Cmd;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// Keys the app understands (from winit or from tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Char(String),
    Enter,
    Escape,
    Backspace,
    Delete,
    Tab,
    Up,
    Down,
    Left,
    Right,
    Space,
    F(u8),
}

impl App {
    pub fn mouse_move(&mut self, x: f32, y: f32) {
        let (dx, dy) = (x - self.mouse.0, y - self.mouse.1);
        self.mouse = (x, y);
        let (wx, wy) = self.to_world(x, y);
        match self.drag.clone() {
            Drag::Pan { from, cam } => {
                self.cam.x = cam.0 - (x - from.0) / self.cam.z;
                self.cam.y = cam.1 - (y - from.1) / self.cam.z;
                return;
            }
            Drag::Move { uid, grab, .. } => {
                let snap = self.settings.snap && !self.alt;
                if let Some(p) = self.project.part_mut(uid) {
                    let (nx, ny) = (wx - grab.0, wy - grab.1);
                    let (nx, ny) = if snap {
                        (nx.round(), ny.round())
                    } else {
                        (nx, ny)
                    };
                    if (nx, ny) != (p.x, p.y) {
                        p.x = nx;
                        p.y = ny;
                        if let Drag::Move { moved, .. } = &mut self.drag {
                            *moved = true;
                        }
                        self.changed();
                    }
                }
                return;
            }
            Drag::MoveNote { uid, grab, .. } => {
                if let Some(n) = self.project.notes.iter_mut().find(|n| n.uid == uid) {
                    n.x = (wx - grab.0).round();
                    n.y = (wy - grab.1).round();
                    self.generation += 1;
                }
                return;
            }
            Drag::Bend { wire, index, .. } => {
                let (bx, by) = if self.settings.snap {
                    (wx.round(), wy.round())
                } else {
                    (wx, wy)
                };
                if let Some(w) = self.project.wires.iter_mut().find(|w| w.uid == wire)
                    && let Some(b) = w.bends.get_mut(index)
                {
                    *b = (bx, by);
                    self.generation += 1;
                }
                return;
            }
            Drag::Knob {
                uid,
                start_x,
                start,
                ..
            } => {
                let pos = (start + (x - start_x) / 150.0).clamp(0.0, 1.0);
                if let Some(p) = self.project.part_mut(uid) {
                    p.props.insert("position".into(), format!("{pos:.3}"));
                    self.changed();
                }
                return;
            }
            Drag::Scroll { from, start } => {
                self.palette_scroll = (start - (y - from)).max(0.0);
                return;
            }
            Drag::Splitter { from, start } => {
                let w = (start - (x - from)).clamp(crate::app::DOCK_MIN, crate::app::DOCK_MAX);
                self.settings.dock_w = Some(w);
                return;
            }
            Drag::DockSplit { from, start } => {
                let c = self.canvas_rect();
                self.settings.palette_frac = (start + (y - from) / c.3.max(1.0)).clamp(0.3, 0.85);
                return;
            }
            Drag::ScopeMove { grab } => {
                let c = self.canvas_rect();
                self.scope_at = (x - grab.0 - (c.0 + c.2), y - grab.1 - (c.1 + c.3));
                return;
            }
            Drag::ScopeResize { from, start } => {
                let r = self.scope_rect();
                let c = self.canvas_rect();
                let w = (start.0 + x - from.0).clamp(260.0, c.2 - 16.0);
                let h = (start.1 + y - from.1).clamp(110.0, c.3 - 16.0);
                self.scope_size = (w, h);
                // keep the top-left corner where it is
                self.scope_at = (r.0 - (c.0 + c.2), r.1 - (c.1 + c.3));
                return;
            }
            Drag::Palette { .. } | Drag::None => {}
        }
        let _ = (dx, dy);
        let over_scope = self.settings.scope_dock && inside(self.scope_rect(), x, y);
        if self.tab == Tab::Breadboard && inside(self.canvas_rect(), x, y) && !over_scope {
            self.hover_pin = self.pin_at(wx, wy);
            self.hover_wire = if self.hover_pin.is_none() {
                self.wire_at(wx, wy)
            } else {
                None
            };
            self.hover_part = self.part_at(wx, wy);
        } else {
            self.hover_pin = None;
            self.hover_wire = None;
            self.hover_part = None;
        }
        if self.theme_picker {
            let hit = self
                .hits
                .themes
                .iter()
                .find(|t| inside((t.0, t.1, t.2, t.3), x, y))
                .map(|t| t.4.clone());
            self.preview_theme(hit);
        }
        if self.menu.is_some()
            && let Some(m) = self
                .hits
                .menus
                .iter()
                .find(|m| inside((m.0, m.1, m.2, m.3), x, y))
        {
            self.menu = Some(m.4);
        }
    }

    pub fn mouse_down(&mut self, b: Button) {
        let (x, y) = self.mouse;
        let (wx, wy) = self.to_world(x, y);
        // open menus and popups take the click first
        if let Some(item) = self
            .hits
            .menu_items
            .iter()
            .find(|m| inside((m.0, m.1, m.2, m.3), x, y))
        {
            let a = item.4;
            self.action(a);
            return;
        }
        if let Some(m) = self
            .hits
            .menus
            .iter()
            .find(|m| inside((m.0, m.1, m.2, m.3), x, y))
        {
            self.menu = if self.menu == Some(m.4) {
                None
            } else {
                Some(m.4)
            };
            return;
        }
        if self.menu.is_some() {
            self.menu = None;
            return;
        }
        if self.dropdown.is_some() {
            // its own button toggles it; anything else just closes it
            if let Some(btn) = self.hits.buttons.iter().find(|r| {
                inside((r.0, r.1, r.2, r.3), x, y) && matches!(r.4, Action::OpenDropdown(_))
            }) {
                let a = btn.4;
                self.action(a);
            } else {
                self.dropdown = None;
            }
            return;
        }
        if self.theme_picker {
            if let Some(t) = self
                .hits
                .themes
                .iter()
                .find(|t| inside((t.0, t.1, t.2, t.3), x, y))
            {
                let name = t.4.clone();
                self.apply_theme(&name, false);
            } else {
                self.preview_theme(None);
            }
            self.theme_picker = false;
            return;
        }
        if self.shortcuts {
            self.shortcuts = false;
            return;
        }
        if let Some(btn) = self
            .hits
            .buttons
            .iter()
            .find(|r| inside((r.0, r.1, r.2, r.3), x, y))
        {
            let a = btn.4;
            self.action(a);
            return;
        }
        if let Some(t) = self
            .hits
            .tabs
            .iter()
            .find(|t| inside((t.0, t.1, t.2, t.3), x, y))
        {
            self.tab = t.4;
            self.wiring = None;
            return;
        }
        if b == Button::Left && inside(self.hits.splitter, x, y) {
            self.drag = Drag::Splitter {
                from: x,
                start: self.dock_w(),
            };
            return;
        }
        if b == Button::Left && inside(self.hits.dock_split, x, y) {
            self.drag = Drag::DockSplit {
                from: y,
                start: self.settings.palette_frac,
            };
            return;
        }
        if self.tab == Tab::Breadboard && self.settings.scope_dock {
            if b == Button::Left && inside(self.hits.scope_grip, x, y) {
                self.drag = Drag::ScopeResize {
                    from: (x, y),
                    start: self.scope_size,
                };
                return;
            }
            if b == Button::Left && inside(self.hits.scope_header, x, y) {
                let r = self.scope_rect();
                self.drag = Drag::ScopeMove {
                    grab: (x - r.0, y - r.1),
                };
                return;
            }
            if inside(self.hits.scope_body, x, y) {
                return;
            }
        }
        // right dock: palette and inspector
        if inside(self.hits.search, x, y) {
            self.focus = Focus::Search;
            return;
        }
        if inside(self.hits.serial_input, x, y) {
            self.focus = Focus::Serial;
            return;
        }
        if let Some(p) = self
            .hits
            .pills
            .iter()
            .find(|p| inside((p.0, p.1, p.2, p.3), x, y))
        {
            self.brand = p.4;
            self.palette_scroll = 0.0;
            return;
        }
        if let Some(h) = self
            .hits
            .brand_headers
            .iter()
            .find(|h| inside((h.0, h.1, h.2, h.3), x, y))
        {
            let brand = h.4;
            if !self.collapsed.remove(&brand) {
                self.collapsed.insert(brand);
            }
            return;
        }
        if let Some(item) = self
            .hits
            .palette_items
            .iter()
            .find(|i| inside((i.0, i.1, i.2, i.3), x, y))
        {
            self.drag = Drag::Palette {
                part: item.4.clone(),
            };
            return;
        }
        if let Some(f) = self
            .hits
            .fields
            .iter()
            .find(|f| inside((f.0, f.1, f.2, f.3), x, y))
        {
            let key = f.4.clone();
            self.field_click(&key);
            return;
        }
        if let Some(s) = self
            .hits
            .swatches
            .iter()
            .find(|s| inside((s.0, s.1, s.2, s.3), x, y))
        {
            let color = s.4;
            if let Sel::Wire(u) = self.sel {
                self.edit(|p| {
                    if let Some(w) = p.wires.iter_mut().find(|w| w.uid == u) {
                        w.color = color;
                    }
                });
            }
            return;
        }
        if inside(self.hits.palette_area, x, y) {
            if b == Button::Left {
                self.drag = Drag::Scroll {
                    from: y,
                    start: self.palette_scroll,
                };
            }
            return;
        }
        self.commit_focus();
        if !inside(self.canvas_rect(), x, y) || self.tab != Tab::Breadboard {
            return;
        }
        if b == Button::Middle || (b == Button::Left && self.space) {
            self.drag = Drag::Pan {
                from: (x, y),
                cam: (self.cam.x, self.cam.y),
            };
            return;
        }
        if b == Button::Right {
            // right-click cancels a wire, or deletes what is under the cursor
            if self.wiring.take().is_some() {
                return;
            }
            if let Some(w) = self.wire_at(wx, wy) {
                self.edit(|p| p.wires.retain(|x| x.uid != w));
                self.sel = Sel::None;
            }
            return;
        }
        let double = b == Button::Left
            && self.last_click.is_some_and(|(t, p)| {
                t.elapsed().as_millis() < 400 && (p.0 - x).abs() + (p.1 - y).abs() < 6.0
            });
        self.last_click = (b == Button::Left).then(|| (std::time::Instant::now(), (x, y)));
        // probe tool: a pin or wire gets the next free scope channel
        if self.probe_tool {
            let target = self.pin_at(wx, wy).or_else(|| {
                let w = self.wire_at(wx, wy)?;
                self.project
                    .wires
                    .iter()
                    .find(|x| x.uid == w)
                    .map(|w| w.a.clone())
            });
            if let Some(pin) = target {
                self.attach_probe(pin);
            }
            return;
        }
        // wiring in progress: a pin ends it, empty space adds a bend
        if self.wiring.is_some() {
            if let Some(pin) = self.pin_at(wx, wy) {
                self.finish_wire(pin);
            } else if let Some(w) = &mut self.wiring {
                let p = if self.settings.snap {
                    (wx.round(), wy.round())
                } else {
                    (wx, wy)
                };
                w.bends.push(p);
            }
            return;
        }
        if let Some((wire, index)) = self.bend_at(wx, wy) {
            self.drag = Drag::Bend {
                wire,
                index,
                before: Box::new(self.project.clone()),
            };
            return;
        }
        let part = self.part_at(wx, wy);
        let kind = part
            .and_then(|u| self.project.part(u))
            .and_then(|p| self.def(&p.part))
            .map(|d| d.kind);
        // live controls while simulating
        if self.view.running
            && let (Some(u), Some(k)) = (part, kind)
        {
            match k {
                Kind::Button => {
                    self.pressed = Some(u);
                    self.runner.send(Cmd::Press(u, true));
                    return;
                }
                Kind::Switch => {
                    let to = if self
                        .project
                        .part(u)
                        .and_then(|p| p.props.get("position"))
                        .map(String::as_str)
                        == Some("2")
                    {
                        "1"
                    } else {
                        "2"
                    };
                    self.edit(|p| {
                        if let Some(x) = p.part_mut(u) {
                            x.props.insert("position".into(), to.into());
                        }
                    });
                    return;
                }
                Kind::Pot => {
                    let start = self
                        .project
                        .part(u)
                        .and_then(|p| Some(prop_f32(p, self.def(&p.part)?, "position", 0.5)))
                        .unwrap_or(0.5);
                    self.drag = Drag::Knob {
                        uid: u,
                        start_x: x,
                        start,
                        before: Box::new(self.project.clone()),
                    };
                    return;
                }
                _ => {}
            }
        }
        if let Some(pin) = self.pin_at(wx, wy) {
            self.wiring = Some(Wiring {
                from: pin,
                bends: Vec::new(),
                pressed_at: (x, y),
            });
            return;
        }
        if let Some(n) = self.note_at(wx, wy) {
            let note = self.project.notes.iter().find(|x| x.uid == n).cloned();
            if let Some(note) = note {
                if double {
                    self.sel = Sel::Note(n);
                    self.focus = Focus::Note(n);
                    self.edit = note.text.clone();
                    return;
                }
                self.sel = Sel::Note(n);
                self.drag = Drag::MoveNote {
                    uid: n,
                    grab: (wx - note.x, wy - note.y),
                    before: Box::new(self.project.clone()),
                };
            }
            return;
        }
        if let Some(w) = self.wire_at(wx, wy) {
            // a click on the selected wire adds a corner there and drags it
            if self.sel == Sel::Wire(w) {
                let before = Box::new(self.project.clone());
                if let Some(index) = self.insert_bend(w, (wx, wy)) {
                    self.drag = Drag::Bend {
                        wire: w,
                        index,
                        before,
                    };
                }
                return;
            }
            self.sel = Sel::Wire(w);
            return;
        }
        if let Some(u) = part {
            self.sel = Sel::Part(u);
            let Some(p) = self.project.part(u) else {
                return;
            };
            if self.def(&p.part).is_some_and(|d| d.mcu.is_some()) {
                self.runner.send(Cmd::Active(Some(u)));
            }
            if !p.locked {
                // raise to the top so it draws over the breadboard
                let grab = (wx - p.x, wy - p.y);
                let before = Box::new(self.project.clone());
                if let Some(i) = self.project.parts.iter().position(|x| x.uid == u)
                    && kind != Some(Kind::Breadboard)
                {
                    let item = self.project.parts.remove(i);
                    self.project.parts.push(item);
                }
                self.drag = Drag::Move {
                    uid: u,
                    grab,
                    before,
                    moved: false,
                };
            }
            return;
        }
        self.sel = Sel::None;
        self.drag = Drag::Pan {
            from: (x, y),
            cam: (self.cam.x, self.cam.y),
        };
    }

    pub fn mouse_up(&mut self, _b: Button) {
        let (x, y) = self.mouse;
        let (wx, wy) = self.to_world(x, y);
        if let Some(u) = self.pressed.take() {
            self.runner.send(Cmd::Press(u, false));
        }
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Move { before, moved, .. } => {
                if moved {
                    self.commit(*before);
                } else {
                    // a click: keep the raised order without an undo step
                    self.changed();
                }
            }
            Drag::MoveNote { before, .. }
            | Drag::Bend { before, .. }
            | Drag::Knob { before, .. } => self.commit(*before),
            Drag::Splitter { .. } | Drag::DockSplit { .. } => self.save_settings(),
            Drag::Palette { part } => {
                if inside(self.canvas_rect(), x, y) && self.tab == Tab::Breadboard {
                    self.place(&part, Some((wx, wy)));
                } else if self
                    .hits
                    .palette_items
                    .iter()
                    .any(|i| inside((i.0, i.1, i.2, i.3), x, y) && i.4 == part)
                {
                    // a click on a card places it in the middle of the view
                    self.tab = Tab::Breadboard;
                    self.place(&part, None);
                }
            }
            _ => {}
        }
        // press-drag-release onto a pin finishes the wire in one gesture
        if let Some(w) = &self.wiring {
            let moved = (x - w.pressed_at.0).abs() + (y - w.pressed_at.1).abs() > 6.0;
            if moved
                && w.bends.is_empty()
                && let Some(pin) = self.pin_at(wx, wy)
                && pin != w.from
            {
                self.finish_wire(pin);
            }
        }
    }

    pub fn wheel(&mut self, dx: f32, dy: f32, pixels: bool) {
        let (x, y) = self.mouse;
        let step = if pixels { 1.0 } else { 40.0 };
        if inside(self.hits.palette_area, x, y) {
            self.palette_scroll = (self.palette_scroll - dy * step).max(0.0);
            return;
        }
        if inside(self.hits.inspector_area, x, y) {
            self.inspector_scroll = (self.inspector_scroll - dy * step).max(0.0);
            return;
        }
        if self.tab == Tab::Breadboard
            && self.settings.scope_dock
            && inside(self.hits.scope_body, x, y)
        {
            let f = if dy > 0.0 { 0.8 } else { 1.25 };
            self.scope_ms = (self.scope_ms * f).clamp(0.05, 500.0);
            return;
        }
        if self.tab == Tab::Bridge {
            self.serial_scroll =
                (self.serial_scroll + dy * if pixels { 1.0 } else { 40.0 }).max(0.0);
            return;
        }
        if self.tab == Tab::Scope {
            let f = if dy > 0.0 { 0.8 } else { 1.25 };
            self.scope_ms = (self.scope_ms * f).clamp(0.05, 500.0);
            return;
        }
        if !inside(self.canvas_rect(), x, y) || self.tab != Tab::Breadboard {
            return;
        }
        if pixels && !self.ctrl {
            // trackpads: two-finger scroll pans, pinch (or Ctrl+scroll) zooms
            self.cam.x -= dx / self.cam.z;
            self.cam.y -= dy / self.cam.z;
        } else {
            let steps = if pixels { dy / 50.0 } else { dy };
            self.zoom_at(1.15f32.powf(steps), x, y);
        }
    }

    pub fn pinch(&mut self, delta: f32) {
        let (x, y) = self.mouse;
        if self.tab == Tab::Breadboard && inside(self.canvas_rect(), x, y) {
            self.zoom_at(1.0 + delta, x, y);
        }
    }

    fn field_click(&mut self, key: &str) {
        let Sel::Part(u) = self.sel else {
            return;
        };
        let Some(p) = self.project.part(u).cloned() else {
            return;
        };
        let Some(d) = self.def(&p.part).cloned() else {
            return;
        };
        let cycle = |cur: &str, opts: &[&str]| {
            let i = opts
                .iter()
                .position(|o| *o == cur)
                .map(|i| (i + 1) % opts.len())
                .unwrap_or(0);
            opts[i].to_string()
        };
        let get = |k: &str| {
            lowlvl_sim_core::project::prop(&p, &d, k)
                .unwrap_or("")
                .to_string()
        };
        match key {
            "rot" => self.rotate_selection(false),
            "flip" => self.rotate_selection(true),
            "locked" => self.action(Action::Lock),
            "bands" => self.set_prop("bands", cycle(&get("bands"), &["4", "5"])),
            "color" => {
                let next = cycle(&get("color"), &["red", "green", "blue", "yellow", "white"]);
                let vf = match next.as_str() {
                    "green" => "2.1",
                    "yellow" => "2.0",
                    "blue" | "white" => "3.0",
                    _ => "1.8",
                };
                self.set_prop("color", next);
                self.set_prop("vf", vf.into());
            }
            "channel" => self.set_prop("channel", cycle(&get("channel"), &["1", "2", "3", "4"])),
            "position" if d.kind == Kind::Switch => {
                self.set_prop("position", cycle(&get("position"), &["1", "2"]))
            }
            "common" => self.set_prop("common", cycle(&get("common"), &["cathode", "anode"])),
            "chip" => self.set_prop("chip", cycle(&get("chip"), &["L298N", "DRV8833"])),
            "active" => {
                self.runner.send(Cmd::Active(Some(u)));
                self.toast(
                    format!(
                        "{} is now the simulated board (sent to lowlvl-cli)",
                        d.title
                    ),
                    false,
                );
            }
            _ => {
                let current = match key {
                    "x" => format!("{}", p.x),
                    "y" => format!("{}", p.y),
                    k => get(k),
                };
                self.focus = Focus::Field(key.to_string());
                self.edit = current;
            }
        }
    }

    /// Apply the text being edited.
    pub fn commit_focus(&mut self) {
        match std::mem::replace(&mut self.focus, Focus::None) {
            Focus::Field(k) => {
                let v = std::mem::take(&mut self.edit);
                self.set_prop(&k, v);
            }
            Focus::Note(u) => {
                let text = std::mem::take(&mut self.edit);
                if !text.trim().is_empty() {
                    self.edit(|p| {
                        if let Some(n) = p.notes.iter_mut().find(|n| n.uid == u) {
                            n.text = text.chars().take(2000).collect();
                        }
                    });
                }
            }
            Focus::Search | Focus::Serial | Focus::None => {}
        }
    }

    /// A key press. `text` is the typed character(s), if any.
    pub fn key(&mut self, k: Key) {
        let cmd = self.ctrl;
        // text fields first
        if self.focus != Focus::None {
            match (&self.focus, &k) {
                (_, Key::Escape) => {
                    self.focus = Focus::None;
                    self.edit.clear();
                }
                (Focus::Search, Key::Backspace) => {
                    self.search.pop();
                }
                (Focus::Search, Key::Enter) => self.focus = Focus::None,
                (Focus::Search, Key::Space) => {
                    if self.search.len() < 64 {
                        self.search.push(' ');
                    }
                }
                (Focus::Search, Key::Char(c)) if !cmd => {
                    if self.search.len() < 64 {
                        self.search.push_str(c);
                    }
                    self.palette_scroll = 0.0;
                }
                (Focus::Serial, Key::Enter) => {
                    let mut line = std::mem::take(&mut self.edit).into_bytes();
                    line.push(b'\n');
                    self.rx_flash = Some(std::time::Instant::now());
                    self.runner.send(Cmd::SerialIn(line));
                }
                (Focus::Note(_), Key::Enter) if !self.shift => self.commit_focus(),
                (Focus::Note(_), Key::Enter) => self.edit.push('\n'),
                (Focus::Field(_), Key::Enter) => self.commit_focus(),
                (_, Key::Backspace) => {
                    self.edit.pop();
                }
                (_, Key::Char(c)) if !cmd => {
                    if self.edit.len() < 2000 {
                        self.edit.push_str(c);
                    }
                }
                (_, Key::Space) => self.edit.push(' '),
                _ => {}
            }
            return;
        }
        if self.menu.is_some() || self.dropdown.is_some() || self.theme_picker || self.shortcuts {
            if k == Key::Escape {
                self.menu = None;
                self.dropdown = None;
                self.theme_picker = false;
                self.shortcuts = false;
                self.preview_theme(None);
            }
            return;
        }
        if cmd {
            let Key::Char(c) = &k else { return };
            match c.to_ascii_lowercase().as_str() {
                "z" if self.shift => self.redo(),
                "z" => self.undo(),
                "y" => self.redo(),
                "d" => self.duplicate(),
                "s" if self.shift => self.action(Action::SaveAs),
                "s" => self.action(Action::Save),
                "o" => self.action(Action::Open),
                "n" => self.action(Action::New),
                "i" => self.action(Action::ImportPart),
                "r" => self.action(if self.view.running {
                    Action::Pause
                } else {
                    Action::Run
                }),
                "0" => self.fit(),
                "=" | "+" => {
                    let c = self.canvas_rect();
                    self.zoom_at(1.25, c.0 + c.2 / 2.0, c.1 + c.3 / 2.0);
                }
                "-" => {
                    let c = self.canvas_rect();
                    self.zoom_at(0.8, c.0 + c.2 / 2.0, c.1 + c.3 / 2.0);
                }
                "q" => self.quit = true,
                _ => {}
            }
            return;
        }
        match k {
            Key::Escape => {
                self.wiring = None;
                self.probe_tool = false;
                self.sel = Sel::None;
            }
            Key::Delete | Key::Backspace => self.delete_selection(),
            Key::Space => self.space = true,
            Key::F(5) => self.action(if self.view.running {
                Action::Pause
            } else {
                Action::Run
            }),
            Key::F(6) => self.action(Action::Step),
            Key::F(1) => self.shortcuts = !self.shortcuts,
            Key::Tab => {
                let i = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
                self.tab = Tab::ALL[(i + 1) % Tab::ALL.len()];
            }
            Key::Up | Key::Down | Key::Left | Key::Right => self.nudge(&k),
            Key::Char(c) => match c.as_str() {
                "r" | "R" => self.rotate_selection(false),
                "f" | "F" => self.rotate_selection(true),
                "n" | "N" => self.add_note(),
                "p" | "P" => self.action(Action::ProbeTool),
                "g" | "G" => self.action(Action::Grid),
                "l" | "L" => self.action(Action::Perf(match self.settings.performance {
                    Performance::High => Performance::Legacy,
                    Performance::Legacy => Performance::High,
                })),
                "t" | "T" => self.action(Action::Themes),
                "/" => self.focus = Focus::Search,
                "1" | "2" | "3" | "4" | "5" => {
                    let i: usize = c.parse().unwrap_or(1);
                    self.tab = Tab::ALL[i - 1];
                }
                _ => {}
            },
            _ => {}
        }
    }

    pub fn key_up_space(&mut self) {
        self.space = false;
    }

    fn nudge(&mut self, k: &Key) {
        let Sel::Part(u) = self.sel else { return };
        let (dx, dy) = match k {
            Key::Up => (0.0, -1.0),
            Key::Down => (0.0, 1.0),
            Key::Left => (-1.0, 0.0),
            _ => (1.0, 0.0),
        };
        self.edit(|p| {
            if let Some(x) = p.part_mut(u)
                && !x.locked
            {
                x.x += dx;
                x.y += dy;
            }
        });
    }

    pub fn dropped(&mut self, path: &std::path::Path) {
        let lower = path.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".hex") || lower.ends_with(".elf") || lower.ends_with(".ino") {
            self.flash_file(path);
        } else {
            self.open(path);
        }
    }
}
