// SPDX-License-Identifier: Apache-2.0
//! Mouse and keyboard handling. Coordinates are logical pixels.

use crate::app::{Action, App, Drag, Focus, Sel, Tab, Wiring, inside};
use crate::theme::Performance;
use lowlvl_sim_core::moves;
use lowlvl_sim_core::part::Kind;
use lowlvl_sim_core::project::{body_pos, prop_f32};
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

/// How far the pointer may move during a click, in logical pixels.
const CLICK_SLOP: f32 = 3.0;

impl App {
    pub fn mouse_move(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        let (wx, wy) = self.to_world(x, y);
        // a click that trembles must not snap a part, note or corner elsewhere
        if let Some((px, py)) = self.press {
            if (x - px).hypot(y - py) <= CLICK_SLOP
                && matches!(
                    self.drag,
                    Drag::Move { .. }
                        | Drag::MoveNote { .. }
                        | Drag::Bend { .. }
                        | Drag::Resize { .. }
                        | Drag::Sheet { .. }
                )
            {
                return;
            }
            self.press = None;
        }
        match self.drag.clone() {
            Drag::Pan { from, cam } => {
                self.cam.x = cam.0 - (x - from.0) / self.cam.z;
                self.cam.y = cam.1 - (y - from.1) / self.cam.z;
                return;
            }
            Drag::Move { uid, grab, .. } => {
                let (nx, ny) = (self.snap(wx - grab.0), self.snap(wy - grab.1));
                let Some(at) = self.project.part(uid).map(|p| (p.x, p.y)) else {
                    return;
                };
                if (nx, ny) != at
                    && let Drag::Move {
                        moved, base, set, ..
                    } = &mut self.drag
                    && let Some(p) = base.part(uid)
                {
                    *moved = true;
                    let (dx, dy) = (nx - p.x, ny - p.y);
                    let (base, set) = (base.clone(), set.clone());
                    self.project = moves::shifted(&base, &|id| self.def(id), &set, dx, dy);
                    self.changed();
                }
                return;
            }
            Drag::Resize {
                uid,
                anchor,
                from,
                reach,
                before,
            } => {
                let to = (wx - from.0).hypot(wy - from.1) / reach;
                // 5 % steps; Alt held: free
                let to = if self.alt {
                    (to * 100.0).round() / 100.0
                } else {
                    (to * 20.0).round() / 20.0
                };
                let p = moves::resized(&before, &|id| self.def(id), uid, to, anchor);
                if p != self.project {
                    self.project = p;
                    self.changed();
                }
                return;
            }
            Drag::Sheet { uid, grab, .. } => {
                self.sheet_drag(uid, grab);
                return;
            }
            Drag::SheetPan { from, cam } => {
                if let Some(c) = self.sheet_cam() {
                    c.x = cam.0 - (x - from.0) / c.z;
                    c.y = cam.1 - (y - from.1) / c.z;
                }
                return;
            }
            Drag::MoveNote { uid, grab, .. } => {
                let (nx, ny) = (self.snap(wx - grab.0), self.snap(wy - grab.1));
                if let Some(n) = self.project.notes.iter_mut().find(|n| n.uid == uid) {
                    n.x = nx;
                    n.y = ny;
                    self.generation += 1;
                }
                return;
            }
            Drag::Bend { wire, index, .. } => {
                let (bx, by) = (self.snap(wx), self.snap(wy));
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
                let w = (start.0 + x - from.0).clamp(260.0, (c.2 - 16.0).max(260.0));
                let h = (start.1 + y - from.1).clamp(110.0, (c.3 - 16.0).max(110.0));
                self.scope_size = (w, h);
                // keep the top-left corner where it is
                self.scope_at = (r.0 - (c.0 + c.2), r.1 - (c.1 + c.3));
                return;
            }
            Drag::Palette { .. } | Drag::None => {}
        }
        let over_scope = self.settings.scope_dock && inside(self.scope_rect(), x, y);
        if self.tab == Tab::Breadboard && inside(self.canvas_rect(), x, y) && !over_scope {
            self.hover_pin = self.pin_at(wx, wy);
            self.hover_wire = if self.hover_pin.is_none() {
                self.wire_at(wx, wy)
            } else {
                None
            };
            self.hover_part = self.part_at(wx, wy);
            self.hover_net = None;
        } else {
            self.hover_net = self.sheet_net();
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
                .map(|t| t.4.clone())
                .filter(|n| self.theme_list.contains(n));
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
        match self.button {
            // one gesture at a time
            Some(held) if held != b => return,
            // its release got lost (outside the window, behind a dialog)
            Some(_) => self.mouse_up(b),
            None => {}
        }
        self.button = Some(b);
        self.press = Some((x, y));
        if self.confirm.is_some() {
            let hit = self
                .hits
                .buttons
                .iter()
                .find(|r| inside((r.0, r.1, r.2, r.3), x, y))
                .map(|r| r.4);
            if let (Button::Left, Some(a)) = (b, hit) {
                self.action(a);
            }
            return;
        }
        if b != Button::Left {
            return self.secondary_down(b);
        }
        // a click anywhere else finishes the text being edited
        let same_field =
            self.hits.fields.iter().any(|f| {
                self.focus == Focus::Field(f.4.clone()) && inside((f.0, f.1, f.2, f.3), x, y)
            });
        if same_field {
            return;
        }
        self.commit_focus();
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
        if self.examples {
            if let Some(b) = self
                .hits
                .modal
                .iter()
                .find(|b| inside((b.0, b.1, b.2, b.3), x, y))
            {
                let a = b.4;
                self.action(a);
            } else if !inside(self.hits.modal_area, x, y) {
                self.examples = false;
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
        if inside(self.hits.splitter, x, y) {
            self.drag = Drag::Splitter {
                from: x,
                start: self.dock_w(),
            };
            return;
        }
        if inside(self.hits.dock_split, x, y) {
            self.drag = Drag::DockSplit {
                from: y,
                start: self.settings.palette_frac,
            };
            return;
        }
        if self.tab == Tab::Breadboard && self.settings.scope_dock {
            if inside(self.hits.scope_grip, x, y) {
                self.drag = Drag::ScopeResize {
                    from: (x, y),
                    start: self.scope_size,
                };
                return;
            }
            if inside(self.hits.scope_header, x, y) {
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
            self.drag = Drag::Scroll {
                from: y,
                start: self.palette_scroll,
            };
            return;
        }
        if inside(self.canvas_rect(), x, y) && matches!(self.tab, Tab::Schematic | Tab::Pcb) {
            self.sheet_down();
            return;
        }
        if !inside(self.canvas_rect(), x, y) || self.tab != Tab::Breadboard {
            return;
        }
        if self.space {
            self.drag = Drag::Pan {
                from: (x, y),
                cam: (self.cam.x, self.cam.y),
            };
            return;
        }
        let double = self.last_click.is_some_and(|(t, p)| {
            t.elapsed().as_millis() < 400 && (p.0 - x).abs() + (p.1 - y).abs() < 6.0
        });
        self.last_click = Some((std::time::Instant::now(), (x, y)));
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
            let corner = (self.snap(wx), self.snap(wy));
            if let Some(pin) = self.pin_at(wx, wy) {
                self.finish_wire(pin);
            } else if let Some(w) = &mut self.wiring {
                w.bends.push(corner);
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
        if let Some((uid, corner)) = self.handle_at(wx, wy)
            && let Some((_, corners)) = self.handles()
            && let Some(p) = self.project.part(uid)
            && let Some(d) = self.def(&p.part)
        {
            let defs = |id: &str| self.def(id);
            let mut probe = p.clone();
            probe.grip = moves::grips(&self.project, &defs, uid);
            // plugged in: grow around the pins; free: the far corner stays
            let (anchor, from) = if probe.grip {
                probe.scale = 1.0;
                let n = d.pins.len().max(1) as f32;
                let c = d
                    .pins
                    .iter()
                    .fold((0.0, 0.0), |a, q| (a.0 + q.x / n, a.1 + q.y / n));
                (None, body_pos(&probe, d, c.0, c.1))
            } else {
                let far = corners[(corner + 2) % 4];
                let l = lowlvl_sim_core::project::body_local(p, d, far.0, far.1);
                (Some(l), far)
            };
            let c = corners[corner];
            let reach = ((c.0 - from.0).hypot(c.1 - from.1) / p.scale).max(0.5);
            self.drag = Drag::Resize {
                uid,
                anchor,
                from,
                reach,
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
                // Shift: the part alone, out of what it is plugged into
                let set = if self.shift {
                    [u].into()
                } else {
                    moves::carried(&self.project, &|id| self.def(id), u)
                };
                self.drag = Drag::Move {
                    uid: u,
                    grab,
                    before,
                    base: Box::new(self.project.clone()),
                    set,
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

    /// Middle button: pan. Right button: cancel a wire, or delete the one
    /// under the cursor. Either closes an open popup.
    fn secondary_down(&mut self, b: Button) {
        let (x, y) = self.mouse;
        if self.popup_open() {
            self.close_popups();
            return;
        }
        if matches!(self.tab, Tab::Schematic | Tab::Pcb) && inside(self.canvas_rect(), x, y) {
            if b == Button::Middle {
                self.sheet_pan();
            }
            return;
        }
        let over_scope = self.settings.scope_dock && inside(self.hits.scope_body, x, y);
        if self.tab != Tab::Breadboard || !inside(self.canvas_rect(), x, y) || over_scope {
            return;
        }
        self.commit_focus();
        if b == Button::Middle {
            self.drag = Drag::Pan {
                from: (x, y),
                cam: (self.cam.x, self.cam.y),
            };
            return;
        }
        if self.wiring.take().is_some() {
            return;
        }
        let (wx, wy) = self.to_world(x, y);
        if let Some(w) = self.wire_at(wx, wy) {
            self.edit(|p| p.wires.retain(|x| x.uid != w));
            self.sel = Sel::None;
        }
    }

    fn popup_open(&self) -> bool {
        self.menu.is_some()
            || self.dropdown.is_some()
            || self.theme_picker
            || self.shortcuts
            || self.examples
    }

    fn close_popups(&mut self) {
        self.examples = false;
        self.menu = None;
        self.dropdown = None;
        self.theme_picker = false;
        self.shortcuts = false;
        self.preview_theme(None);
    }

    /// Put back what the drag in progress has changed.
    fn cancel_drag(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Move { before, .. }
            | Drag::MoveNote { before, .. }
            | Drag::Bend { before, .. }
            | Drag::Resize { before, .. }
            | Drag::Sheet { before, .. }
            | Drag::Knob { before, .. } => {
                self.project = *before;
                self.changed();
            }
            _ => {}
        }
    }

    /// The window lost the keyboard and mouse: nothing is held any more.
    pub fn release_all(&mut self) {
        (self.ctrl, self.shift, self.alt, self.space) = (false, false, false, false);
        if let Some(b) = self.button {
            self.mouse_up(b);
        }
    }

    pub fn mouse_up(&mut self, b: Button) {
        if self.button != Some(b) {
            return;
        }
        self.button = None;
        let (x, y) = self.mouse;
        let (wx, wy) = self.to_world(x, y);
        if let Some(u) = self.pressed.take() {
            self.runner.send(Cmd::Press(u, false));
        }
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Move {
                before, moved, uid, ..
            } => {
                if moved {
                    let mut p = self.project.clone();
                    moves::regrip(&mut p, &|id| self.def(id), uid);
                    self.project = p;
                    self.commit(*before);
                } else {
                    // a click: keep the raised order without an undo step
                    self.changed();
                }
            }
            Drag::MoveNote { before, .. }
            | Drag::Bend { before, .. }
            | Drag::Resize { before, .. }
            | Drag::Sheet { before, .. }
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
        if b != Button::Left {
            return;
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
        if self.confirm.is_some() || self.examples {
            return;
        }
        if self.theme_picker {
            self.theme_scroll = (self.theme_scroll - dy * step / 24.0).max(0.0);
            return;
        }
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
            self.scope_wheel(dy * step);
            return;
        }
        if self.tab == Tab::Bridge {
            self.serial_scroll =
                (self.serial_scroll + dy * if pixels { 1.0 } else { 40.0 }).max(0.0);
            return;
        }
        if self.tab == Tab::Scope {
            self.scope_wheel(dy * step);
            return;
        }
        if inside(self.canvas_rect(), x, y) && matches!(self.tab, Tab::Schematic | Tab::Pcb) {
            let zoom = !pixels || self.ctrl;
            let steps = if pixels { dy / 50.0 } else { dy };
            if zoom {
                self.sheet_zoom(1.15f32.powf(steps), x, y);
            } else if let Some(c) = self.sheet_cam() {
                c.x -= dx / c.z;
                c.y -= dy / c.z;
            }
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
        } else if inside(self.canvas_rect(), x, y) {
            self.sheet_zoom(1.0 + delta, x, y);
        }
    }

    /// The wheel over the scope steps through the timebases; a trackpad
    /// sends many small deltas for one step.
    fn scope_wheel(&mut self, dy: f32) {
        self.scope_scroll += dy;
        while self.scope_scroll.abs() >= 40.0 {
            let up = self.scope_scroll > 0.0;
            self.scope_scroll -= if up { 40.0 } else { -40.0 };
            self.step_timebase(if up { -1 } else { 1 });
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
                self.edit(|p| {
                    if let Some(x) = p.part_mut(u) {
                        x.props.insert("color".into(), next);
                        // back to the forward voltage of the new color
                        x.props.remove("vf");
                    }
                });
            }
            "channel" => self.set_prop("channel", cycle(&get("channel"), &["1", "2", "3", "4"])),
            "position" if d.kind == Kind::Switch => {
                self.set_prop("position", cycle(&get("position"), &["1", "2"]))
            }
            "common" => self.set_prop("common", cycle(&get("common"), &["cathode", "anode"])),
            "chip" => self.set_prop("chip", cycle(&get("chip"), &["L298N", "DRV8833"])),
            "active" => {
                self.runner.send(Cmd::Active(u));
                self.toast(
                    format!(
                        "{} is now the simulated board: flash it from lowlvl-cli",
                        d.title
                    ),
                    false,
                );
            }
            _ => {
                self.focus = Focus::Field(key.to_string());
                self.edit = self.field_text(key);
            }
        }
    }

    /// What a field of the selected part contains.
    fn field_text(&self, key: &str) -> String {
        let Sel::Part(u) = self.sel else {
            return String::new();
        };
        let Some(p) = self.project.part(u) else {
            return String::new();
        };
        let Some(d) = self.def(&p.part) else {
            return String::new();
        };
        match key {
            "x" => p.x.to_string(),
            "y" => p.y.to_string(),
            "scale" => format!("{:.0}", p.scale * 100.0),
            "vf" => lowlvl_sim_core::sim::led_vf(p, d).to_string(),
            k => lowlvl_sim_core::project::prop(p, d, k)
                .unwrap_or("")
                .to_string(),
        }
    }

    /// Apply the text being edited.
    pub fn commit_focus(&mut self) {
        match std::mem::replace(&mut self.focus, Focus::None) {
            Focus::Field(k) => {
                let v = std::mem::take(&mut self.edit);
                if v != self.field_text(&k) {
                    self.set_prop(&k, v);
                }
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
        if self.confirm.is_some() {
            match k {
                Key::Enter => self.action(Action::ConfirmSave),
                Key::Escape => self.action(Action::ConfirmCancel),
                _ => {}
            }
            return;
        }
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
        if self.popup_open() {
            if k == Key::Escape || (k == Key::F(1) && self.shortcuts) {
                self.close_popups();
            }
            return;
        }
        // the circuit is changing under the mouse: only Escape, to undo that
        if matches!(
            self.drag,
            Drag::Move { .. }
                | Drag::MoveNote { .. }
                | Drag::Bend { .. }
                | Drag::Resize { .. }
                | Drag::Sheet { .. }
                | Drag::Knob { .. }
        ) {
            if k == Key::Escape {
                self.cancel_drag();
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
                "0" => self.action(Action::ResetZoom),
                "b" if self.shift => self.action(Action::FocusCanvas),
                "b" => self.action(Action::Dock),
                "=" | "+" => {
                    let c = self.canvas_rect();
                    self.zoom_at(1.25, c.0 + c.2 / 2.0, c.1 + c.3 / 2.0);
                }
                "-" => {
                    let c = self.canvas_rect();
                    self.zoom_at(0.8, c.0 + c.2 / 2.0, c.1 + c.3 / 2.0);
                }
                "q" => self.action(Action::Exit),
                _ => {}
            }
            return;
        }
        match k {
            // with nothing else to cancel, Escape brings the panels back
            Key::Escape
                if self.focus_canvas
                    && self.wiring.is_none()
                    && !self.probe_tool
                    && self.sel == Sel::None =>
            {
                self.focus_canvas = false
            }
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
            Key::F(11) => self.action(Action::FocusCanvas),
            Key::F(6) => self.action(Action::Step),
            Key::F(1) => self.shortcuts = !self.shortcuts,
            Key::Tab => {
                let i = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
                self.tab = Tab::ALL[(i + 1) % Tab::ALL.len()];
            }
            Key::Up | Key::Down | Key::Left | Key::Right => self.nudge(&k),
            Key::Char(c) => match c.as_str() {
                "r" | "R" if matches!(self.tab, Tab::Schematic | Tab::Pcb) => self.sheet_rotate(),
                "+" | "=" => self.action(Action::Resize(1)),
                "-" => self.action(Action::Resize(-1)),
                "e" | "E" => self.action(Action::Examples),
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
                "/" => {
                    if !self.dock_shown() {
                        self.action(Action::Dock);
                    }
                    self.focus = Focus::Search;
                }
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
        let step = if self.settings.snap && self.settings.fine {
            0.5
        } else {
            1.0
        };
        let (dx, dy) = match k {
            Key::Up => (0.0, -step),
            Key::Down => (0.0, step),
            Key::Left => (-step, 0.0),
            _ => (step, 0.0),
        };
        if self.project.part(u).is_some_and(|p| !p.locked) {
            self.move_part(u, dx, dy);
        }
    }

    pub fn dropped(&mut self, path: &std::path::Path) {
        let lower = path.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".hex") || lower.ends_with(".elf") || lower.ends_with(".ino") {
            self.flash_file(path);
        } else if lower.ends_with(".lsim") {
            self.open_asking(path);
        } else {
            self.open(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Settings;
    use lowlvl_core::simlink::{CliToSim, FirmwareFormat, PROTOCOL, Role, SimSession};
    use std::io::Write;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn app_in(cache: Option<std::path::PathBuf>, notify: Box<dyn Fn() + Send>) -> App {
        let mut a = App::new(Settings::default(), None, None, cache, None, notify);
        a.size = (1280.0, 720.0);
        a.settings.scope_dock = false;
        a
    }

    fn app() -> App {
        app_in(None, Box::new(|| {}))
    }

    /// Lay out the window, so that buttons and fields can be clicked.
    fn draw(a: &mut App) {
        let mut pix = tiny_skia::Pixmap::new(a.size.0 as u32, a.size.1 as u32).unwrap();
        a.render(pix.as_mut(), 1.0);
    }

    fn screen(a: &App, w: (f32, f32)) -> (f32, f32) {
        let c = a.canvas_rect();
        (
            (w.0 - a.cam.x) * a.cam.z + c.0,
            (w.1 - a.cam.y) * a.cam.z + c.1,
        )
    }

    fn at(a: &mut App, w: (f32, f32)) {
        let (x, y) = screen(a, w);
        a.mouse_move(x, y);
    }

    fn place(a: &mut App, part: &str, x: f32, y: f32) -> u32 {
        a.place(part, Some((x, y)));
        a.project.parts.last().unwrap().uid
    }

    fn pos(a: &App, uid: u32) -> (f32, f32) {
        let p = a.project.part(uid).unwrap();
        (p.x, p.y)
    }

    fn click_field(a: &mut App, key: &str) {
        let f = a.hits.fields.iter().find(|f| f.4 == key).cloned().unwrap();
        a.mouse_move(f.0 + 4.0, f.1 + 4.0);
        a.mouse_down(Button::Left);
        a.mouse_up(Button::Left);
    }

    fn click_button(a: &mut App, action: Action) {
        let b = a.hits.buttons.iter().find(|b| b.4 == action).copied();
        let b = b.unwrap_or_else(|| panic!("no button {action:?}"));
        a.mouse_move(b.0 + 4.0, b.1 + 4.0);
        a.mouse_down(Button::Left);
        a.mouse_up(Button::Left);
    }

    #[test]
    fn dragging_snaps_to_the_grid_setting_and_escape_puts_it_back() {
        let mut a = app();
        let u = place(&mut a, "servo-sg90", 20.0, 10.0);
        let from = pos(&a, u);
        let grab = (from.0 + 4.5, from.1 + 1.0);
        let drag = |a: &mut App, dx: f32| {
            at(a, grab);
            a.mouse_down(Button::Left);
            at(a, (grab.0 + dx, grab.1));
        };
        drag(&mut a, 1.45);
        assert_eq!(pos(&a, u).0, from.0 + 1.0);
        a.key(Key::Escape);
        a.mouse_up(Button::Left);
        assert_eq!(pos(&a, u), from);
        a.settings.fine = true;
        drag(&mut a, 1.45);
        assert_eq!(pos(&a, u).0, from.0 + 1.5);
        a.mouse_up(Button::Left);
        a.undo();
        assert_eq!(pos(&a, u), from);
        // Alt held: free
        a.alt = true;
        drag(&mut a, 1.3);
        assert!((pos(&a, u).0 - from.0 - 1.3).abs() < 0.06);
        // the window loses focus: the drag ends where it is
        a.release_all();
        assert!(matches!(a.drag, Drag::None) && !a.alt);
    }

    #[test]
    fn only_the_left_button_presses_buttons() {
        let mut a = app();
        draw(&mut a);
        let grid = a.settings.grid;
        let b = a.hits.buttons.iter().find(|b| b.4 == Action::Themes);
        let b = b.copied().unwrap();
        a.mouse_move(b.0 + 4.0, b.1 + 4.0);
        for other in [Button::Right, Button::Middle] {
            a.mouse_down(other);
            a.mouse_up(other);
            assert!(!a.theme_picker);
        }
        a.mouse_down(Button::Left);
        // another button in the middle of a click changes nothing
        a.mouse_down(Button::Right);
        a.mouse_up(Button::Right);
        a.mouse_up(Button::Left);
        assert!(a.theme_picker);
        assert_eq!(a.settings.grid, grid);
    }

    #[test]
    fn a_trembling_click_does_not_move_a_note() {
        let mut a = app();
        a.project = crate::templates::build(0);
        a.changed();
        a.fit();
        draw(&mut a);
        let y = a.project.notes[0].y;
        assert_eq!(y, 23.5, "between two grid lines");
        let at = screen(&a, (10.0, 26.0));
        a.mouse_move(at.0, at.1);
        a.mouse_down(Button::Left);
        a.mouse_move(at.0 + 1.0, at.1 + 1.0);
        a.mouse_up(Button::Left);
        assert_eq!(a.project.notes[0].y, y);
        assert!(!a.dirty);
        // not a double-click
        a.last_click = None;
        a.mouse_down(Button::Left);
        a.mouse_move(at.0 + 60.0, at.1 + 60.0);
        a.mouse_up(Button::Left);
        assert!(a.project.notes[0].y > y);
        assert!(a.dirty);
    }

    #[test]
    fn template_wires_of_different_nets_never_overlap() {
        let mut a = app();
        for i in 0..crate::templates::EXAMPLES.len() {
            a.project = crate::templates::build(i);
            let defs = lowlvl_sim_core::part::catalog();
            let nets = lowlvl_sim_core::project::Netlist::build(&a.project, &|id: &str| {
                defs.iter().find(|d| d.id == id).cloned()
            });
            a.fit();
            let c = a.canvas_rect();
            for bend in a.project.wires.iter().flat_map(|w| &w.bends) {
                let (x, y) = screen(&a, *bend);
                let shown = x > c.0 && x < c.0 + c.2 && y > c.1 && y < c.1 + c.3;
                assert!(shown, "template {i}: {bend:?} is out of view");
            }
            // (net, start, end) of every straight piece
            let mut segs = Vec::new();
            for w in &a.project.wires {
                let pts = a.wire_points(w).unwrap();
                for s in pts.windows(2) {
                    let square = (s[0].0 - s[1].0).abs() < 0.05 || (s[0].1 - s[1].1).abs() < 0.05;
                    assert!(square, "template {i}: slanted wire {s:?}");
                    segs.push((nets.net(w.a.uid, &w.a.pin), s[0], s[1]));
                }
            }
            let shared = |a0: f32, a1: f32, b0: f32, b1: f32| {
                a0.max(a1).min(b0.max(b1)) - a0.min(a1).max(b0.min(b1))
            };
            for (k, a) in segs.iter().enumerate() {
                for b in &segs[k + 1..] {
                    let (x, y) = (
                        shared(a.1.0, a.2.0, b.1.0, b.2.0),
                        shared(a.1.1, a.2.1, b.1.1, b.2.1),
                    );
                    // closer than 0.6 (a wire's width) along more than 0.6
                    let on_top = x.min(y) > -0.6 && x.max(y) > 0.6;
                    assert!(a.0 == b.0 || !on_top, "template {i}: {a:?} on {b:?}");
                }
            }
        }
    }

    #[test]
    fn every_tab_draws_below_the_minimum_window_size() {
        let mut a = app();
        let r = place(&mut a, "resistor", 10.0, 10.0);
        a.sel = Sel::Part(r);
        for tab in Tab::ALL {
            a.tab = tab;
            for (w, h) in [(60, 40), (200, 200), (500, 400), (800, 440), (800, 480)] {
                a.size = (w as f32, h as f32);
                draw(&mut a);
            }
        }
    }

    #[test]
    fn a_field_is_saved_when_the_next_thing_is_clicked() {
        let mut a = app();
        // room for every field of the inspector
        a.size.1 = 1080.0;
        a.settings.palette_frac = 0.3;
        let r = place(&mut a, "resistor", 10.0, 10.0);
        let led = place(&mut a, "led", 30.0, 10.0);
        a.sel = Sel::Part(r);
        draw(&mut a);
        // looking at a value is not an edit
        a.dirty = false;
        click_field(&mut a, "watts");
        click_field(&mut a, "ohms");
        assert!(!a.dirty);
        a.edit = "4.7k".into();
        // a second click into the field keeps the text
        click_field(&mut a, "ohms");
        assert_eq!(a.edit, "4.7k");
        click_field(&mut a, "watts");
        assert_eq!(a.project.part(r).unwrap().props["ohms"], "4.7k");
        // the color brings its own forward voltage
        a.focus = Focus::None;
        a.sel = Sel::Part(led);
        draw(&mut a);
        click_field(&mut a, "color");
        click_field(&mut a, "color");
        let p = a.project.part(led).unwrap().clone();
        assert_eq!(p.props["color"], "blue");
        let vf = lowlvl_sim_core::sim::led_vf(&p, a.def("led").unwrap());
        assert_eq!(vf, 3.0);
        a.undo();
        assert_eq!(a.project.part(led).unwrap().props["color"], "green");
    }

    #[test]
    fn unsaved_changes_are_asked_about() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        place(&mut a, "led", 10.0, 10.0);
        a.action(Action::New);
        draw(&mut a);
        assert_eq!(a.project.parts.len(), 1, "nothing is lost yet");
        click_button(&mut a, Action::ConfirmCancel);
        assert!(a.confirm.is_none() && a.project.parts.len() == 1);
        // Save, then go on
        let file = dir.path().join("mine.lsim");
        a.path = Some(file.clone());
        a.action(Action::Exit);
        assert!(!a.quit);
        draw(&mut a);
        click_button(&mut a, Action::ConfirmSave);
        assert!(a.quit && file.is_file());
        a.quit = false;
        // a file that cannot be written keeps the circuit open
        place(&mut a, "led", 20.0, 10.0);
        a.path = Some(dir.path().join("missing/mine.lsim"));
        a.action(Action::New);
        a.key(Key::Enter);
        assert_eq!(a.project.parts.len(), 2);
        a.action(Action::New);
        draw(&mut a);
        click_button(&mut a, Action::ConfirmDiscard);
        assert!(a.project.parts.is_empty() && !a.dirty);
        // nothing to lose: no question
        a.dropped(&file);
        assert_eq!(a.project.parts.len(), 1);
        assert!(a.confirm.is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn saving_keeps_part_definitions_that_only_the_file_has() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        let mut d = a.def("led").unwrap().clone();
        d.id = "from-a-friend".into();
        let mut p = lowlvl_sim_core::project::Project::default();
        p.embedded.push(d);
        a.load_project(p, None);
        place(&mut a, "from-a-friend", 5.0, 5.0);
        place(&mut a, "resistor", 9.0, 5.0);
        let file = dir.path().join("c.lsim");
        a.save(Some(file.clone()));
        let saved = std::fs::read_to_string(&file).unwrap();
        let p = lowlvl_sim_core::project::Project::parse(&saved).unwrap();
        let ids: Vec<&str> = p.embedded.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["from-a-friend"]);
    }

    /// lowlvl-cli's Ctrl+U reaches a paused simulator whose window sleeps.
    #[test]
    fn a_frame_from_the_link_wakes_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let woken = Arc::new(AtomicUsize::new(0));
        let w = woken.clone();
        let mut a = app_in(
            Some(dir.path().into()),
            Box::new(move || {
                w.fetch_add(1, Ordering::SeqCst);
            }),
        );
        place(&mut a, "arduino-uno-r3", 0.0, 0.0);
        let wait = |what: &str, f: &mut dyn FnMut() -> bool| {
            let t = std::time::Instant::now();
            while !f() {
                assert!(t.elapsed().as_secs() < 10, "timed out: {what}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        let file = SimSession::path(dir.path());
        let s = SimSession::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
        let mut c = std::net::TcpStream::connect(("127.0.0.1", s.port)).unwrap();
        let hello = CliToSim::Hello {
            token: s.session_token,
            client: "test".into(),
            role: Role::Control,
            protocol: PROTOCOL,
        };
        c.write_all(hello.to_line().as_bytes()).unwrap();
        wait("the client", &mut || {
            a.tick();
            a.link.as_ref().unwrap().clients() == 1
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        a.tick();
        let before = woken.load(Ordering::SeqCst);
        let hex = dir.path().join("blink.hex");
        std::fs::write(&hex, crate::templates::BLINK_HEX).unwrap();
        let flash = CliToSim::FlashFirmware {
            format: FirmwareFormat::Hex,
            path: hex,
            board_fqbn: "arduino:avr:uno".into(),
            reset: true,
        };
        c.write_all(flash.to_line().as_bytes()).unwrap();
        wait("the wake-up", &mut || woken.load(Ordering::SeqCst) > before);
        wait("the firmware", &mut || {
            a.tick();
            a.view.running && a.view.serial.contains("ready")
        });
        a.disconnect();
    }

    /// Where every pin that sits in a breadboard hole or carries a wire is
    /// connected, as sets of pins.
    fn nets(a: &App) -> std::collections::BTreeSet<Vec<String>> {
        a.netlist
            .nets
            .iter()
            .map(|n| {
                let mut v: Vec<String> = n.iter().map(|r| format!("{}.{}", r.uid, r.pin)).collect();
                v.sort();
                v
            })
            .collect()
    }

    #[test]
    fn dragging_the_breadboard_takes_its_parts_along() {
        for example in [0, 2, 4] {
            let mut a = app();
            a.load_template(example);
            a.toast = None;
            draw(&mut a);
            let before = a.project.clone();
            let connected = nets(&a);
            let bb = a
                .project
                .parts
                .iter()
                .find(|p| p.part.starts_with("breadboard"));
            let bb = bb.unwrap().uid;
            // the empty middle channel
            let p = a.project.part(bb).unwrap();
            let grab = (p.x + 58.5, p.y + 9.5);
            let at = screen(&a, grab);
            a.mouse_move(at.0, at.1);
            a.mouse_down(Button::Left);
            for k in 1..=8 {
                a.mouse_move(at.0 - k as f32 * 9.0, at.1 + k as f32 * 6.0);
            }
            a.mouse_up(Button::Left);
            let d = |uid: u32| {
                let (p, q) = (before.part(uid).unwrap(), a.project.part(uid).unwrap());
                (q.x - p.x, q.y - p.y)
            };
            let moved = d(bb);
            assert!(moved.0 < -2.0 && moved.1 > 2.0, "{moved:?}");
            for p in &before.parts {
                let probe_on_board = p.part == "scope-probe" && p.x < 30.0;
                let stays = p.part.starts_with("arduino") || probe_on_board;
                let want = if stays { (0.0, 0.0) } else { moved };
                let got = d(p.uid);
                let near = (got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-3;
                assert!(near, "example {example}: {} {got:?} {want:?}", p.part);
            }
            assert_eq!(nets(&a), connected, "example {example}");
            // the arrow keys, turning and the X field do the same
            a.sel = Sel::Part(bb);
            a.key(Key::Right);
            assert_eq!(nets(&a), connected);
            a.action(Action::Rotate);
            assert_eq!(nets(&a), connected, "example {example} turned");
            a.undo();
            a.undo();
            a.undo();
            assert_eq!(a.project.parts, before.parts);
        }
    }

    #[test]
    fn a_click_on_a_part_over_the_holes_selects_the_part() {
        for (example, id) in [(0, "resistor"), (0, "led"), (2, "pushbutton")] {
            let mut a = app();
            a.load_template(example);
            a.toast = None;
            draw(&mut a);
            let p = a.project.parts.iter().find(|p| p.part.contains(id));
            let p = p.unwrap_or_else(|| panic!("no {id}")).clone();
            let d = a.def(&p.part).unwrap().clone();
            let mid = lowlvl_sim_core::project::body_pos(&p, &d, d.size.0 / 2.0, d.size.1 / 2.0);
            at(&mut a, mid);
            a.mouse_down(Button::Left);
            a.mouse_up(Button::Left);
            assert_eq!(a.sel, Sel::Part(p.uid), "{id}");
            assert!(a.wiring.is_none(), "{id}");
            // its own pins and free holes still start a wire
            let pin = lowlvl_sim_core::project::pin_pos(&p, &d, &d.pins[0].id).unwrap();
            assert_eq!(a.pin_at(pin.0, pin.1).map(|r| r.uid), Some(p.uid), "{id}");
        }
    }

    #[test]
    fn a_corner_handle_resizes_a_part_and_keeps_it_plugged_in() {
        let mut a = app();
        a.load_template(0);
        a.toast = None;
        a.settings.scope_dock = false;
        let connected = nets(&a);
        for id in ["led", "resistor", "arduino-uno-r3"] {
            let uid = a.project.parts.iter().find(|p| p.part == id).unwrap().uid;
            a.sel = Sel::Part(uid);
            a.fit();
            draw(&mut a);
            let (u, corners) = a.handles().unwrap();
            assert_eq!(u, uid);
            let c = screen(&a, corners[2]);
            let far = screen(&a, corners[0]);
            a.mouse_move(c.0, c.1);
            a.mouse_down(Button::Left);
            assert!(matches!(a.drag, Drag::Resize { .. }), "{id}");
            let to = (c.0 + (c.0 - far.0) * 0.25, c.1 + (c.1 - far.1) * 0.25);
            a.mouse_move(to.0, to.1);
            draw(&mut a);
            a.mouse_up(Button::Left);
            let s = a.project.part(uid).unwrap().scale;
            assert!(s > 1.1 && s < 2.0, "{id}: {s}");
            if id != "arduino-uno-r3" {
                assert_eq!(nets(&a), connected, "{id}");
            }
            // a second drag starts where the first ended
            draw(&mut a);
            let c = screen(&a, a.handles().unwrap().1[2]);
            a.mouse_move(c.0, c.1);
            a.mouse_down(Button::Left);
            a.mouse_move(c.0 + 0.2, c.1);
            a.mouse_up(Button::Left);
            assert_eq!(a.project.part(uid).unwrap().scale, s, "{id} jumps");
            a.undo();
            assert_eq!(a.project.part(uid).unwrap().scale, 1.0);
        }
    }

    #[test]
    fn size_by_key_and_field_and_never_for_a_breadboard() {
        let mut a = app();
        let r = place(&mut a, "resistor", 10.0, 10.0);
        a.sel = Sel::Part(r);
        a.key(Key::Char("+".into()));
        assert!((a.project.part(r).unwrap().scale - 1.1).abs() < 1e-4);
        a.key(Key::Char("-".into()));
        a.key(Key::Char("-".into()));
        assert!((a.project.part(r).unwrap().scale - 0.9).abs() < 1e-4);
        a.set_prop("scale", "250 %".into());
        assert_eq!(a.project.part(r).unwrap().scale, 2.5);
        a.set_prop("scale", "900".into());
        assert_eq!(a.project.part(r).unwrap().scale, 2.5);
        a.action(Action::Resize(0));
        assert_eq!(a.project.part(r).unwrap().scale, 1.0);
        let b = place(&mut a, "breadboard-400", 30.0, 10.0);
        a.sel = Sel::Part(b);
        a.key(Key::Char("+".into()));
        assert_eq!(a.project.part(b).unwrap().scale, 1.0);
        assert!(a.handles().is_none());
    }

    #[test]
    fn it_starts_empty_paused_and_with_the_quick_start() {
        let mut a = app();
        a.tick();
        assert!(a.project.parts.is_empty() && a.project.wires.is_empty());
        assert_eq!(a.project.name, "Untitled");
        assert!(!a.view.running && a.quick_start());
        draw(&mut a);
        for x in [Action::Blank, Action::Examples, Action::Open] {
            assert!(a.hits.buttons.iter().any(|b| b.4 == x), "{x:?}");
        }
        // a click beside the card reaches the canvas; a part closes it
        let mut b = app();
        place(&mut b, "led", 10.0, 10.0);
        assert!(!b.quick_start());
        click_button(&mut a, Action::Blank);
        assert!(!a.quick_start() && a.project.parts.is_empty());
    }

    #[test]
    fn every_example_opens_from_the_browser_paused_and_runs() {
        for i in 0..crate::templates::EXAMPLES.len() {
            let mut a = app();
            draw(&mut a);
            click_button(&mut a, Action::Examples);
            assert!(a.examples);
            draw(&mut a);
            let r = a.hits.modal.iter().find(|b| b.4 == Action::Template(i));
            let r = *r.unwrap();
            a.mouse_move(r.0 + 60.0, r.1 + 8.0);
            a.mouse_down(Button::Left);
            a.mouse_up(Button::Left);
            assert!(!a.examples && !a.project.parts.is_empty());
            let wait = |a: &mut App, what: &str, f: &dyn Fn(&App) -> bool| {
                let t = std::time::Instant::now();
                while !f(a) {
                    assert!(t.elapsed().as_secs() < 20, "example {i}: {what}");
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    a.tick();
                }
            };
            let board = a
                .project
                .parts
                .iter()
                .any(|p| a.def(&p.part).is_some_and(|d| d.mcu.is_some()));
            wait(&mut a, "the board", &|a| a.view.board.is_some() == board);
            assert!(!a.view.running, "example {i} runs by itself");
            a.action(Action::Run);
            wait(&mut a, "running", &|a| a.view.running);
            if i < 6 {
                wait(&mut a, "sign of life", &|a| {
                    !a.view.serial.is_empty() || a.view.states.values().any(|s| s.oled.is_some())
                });
            }
            assert!(
                !a.view.faults.iter().any(|f| f.severe),
                "{:?}",
                a.view.faults
            );
        }
    }

    #[test]
    fn a_paused_window_asks_for_no_frames() {
        let mut a = app();
        a.load_template(0);
        a.toast = None;
        let settle = |a: &mut App| {
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                a.tick();
            }
        };
        let until_running = |a: &mut App, on: bool| {
            let start = std::time::Instant::now();
            while a.view.running != on {
                assert!(start.elapsed().as_secs() < 10, "running is not {on}");
                std::thread::sleep(std::time::Duration::from_millis(5));
                a.tick();
            }
        };
        settle(&mut a);
        for _ in 0..200 {
            assert!(!a.tick(), "nothing changed");
        }
        assert_eq!(a.next_deadline(), None);
        // running, then paused again
        a.action(Action::Run);
        until_running(&mut a, true);
        settle(&mut a);
        a.action(Action::Pause);
        // the last frame may come late on a busy computer, and light the TX LED
        until_running(&mut a, false);
        std::thread::sleep(crate::app::FLASH);
        a.tick();
        for _ in 0..200 {
            assert!(!a.tick());
        }
        assert_eq!(a.next_deadline(), None);
        // moving over bare canvas changes nothing either
        draw(&mut a);
        let c = a.canvas_rect();
        a.mouse_move(c.0 + 4.0, c.1 + 4.0);
        let key = a.hover_key();
        a.mouse_move(c.0 + 7.0, c.1 + 6.0);
        assert!(key.is_some() && a.hover_key() == key);
    }

    #[test]
    fn schematic_symbols_and_footprints_can_be_dragged_and_turned() {
        for tab in [Tab::Schematic, Tab::Pcb] {
            let mut a = app();
            a.load_template(0);
            a.toast = None;
            a.tab = tab;
            draw(&mut a);
            let led = a
                .project
                .parts
                .iter()
                .find(|p| p.part == "led")
                .unwrap()
                .uid;
            let (cam, at) = if tab == Tab::Pcb {
                let f = a.board.layout.parts.iter().find(|p| p.uid == led).unwrap();
                let c = f.court;
                (a.board.view.cam, ((c.0 + c.2) / 2.0, (c.1 + c.3) / 2.0))
            } else {
                let s = a.schematic.spot(led).unwrap();
                (a.schematic.view.cam, (s.x, s.y))
            };
            let c = a.canvas_rect();
            let p = ((at.0 - cam.x) * cam.z + c.0, (at.1 - cam.y) * cam.z + c.1);
            a.mouse_move(p.0, p.1);
            a.mouse_down(Button::Left);
            a.mouse_move(p.0 + 40.0, p.1 + 30.0);
            draw(&mut a);
            a.mouse_up(Button::Left);
            assert!(a.dirty && a.sel == Sel::Part(led));
            let spots = |a: &App| {
                if tab == Tab::Pcb {
                    a.project.pcb.clone()
                } else {
                    a.project.schematic.clone()
                }
            };
            let s = spots(&a)[&led];
            a.key(Key::Char("r".into()));
            assert_eq!(spots(&a)[&led].rot, (s.rot + 1) % 4);
            // saved with the circuit
            let p = lowlvl_sim_core::project::Project::parse(&a.project.to_json()).unwrap();
            assert_eq!(
                (p.pcb, p.schematic),
                (a.project.pcb.clone(), a.project.schematic.clone())
            );
            a.action(if tab == Tab::Pcb {
                Action::PcbLayout
            } else {
                Action::SchematicLayout
            });
            assert!(spots(&a).is_empty());
        }
    }
}
