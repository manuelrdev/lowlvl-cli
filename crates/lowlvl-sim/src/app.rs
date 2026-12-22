// SPDX-License-Identifier: Apache-2.0
//! Application state and input handling for the simulator window.

use crate::draw_parts::ArtCache;
use crate::gfx::Fonts;
use crate::library::Library;
use crate::templates;
use crate::theme::{Palette, Performance, Settings, theme_names};
use lowlvl_core::simlink::{CliToSim, FirmwareFormat, SimAction, SimToCli};
use lowlvl_core::theme::ThemeRegistry;
use lowlvl_sim_core::part::{Brand, Kind, PartDef, safe_id};
use lowlvl_sim_core::project::{
    Netlist, Note, PinRef, Placed, Project, Wire, WireColor, pin_pos, untransform,
};
use lowlvl_sim_core::runner::{Cmd, Event, Runner, View};
use lowlvl_sim_core::server::{Inbound, LinkServer, LinkSlot};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const MENU_H: f32 = 26.0;
pub const TAB_H: f32 = 32.0;
pub const CTRL_H: f32 = 36.0;
pub const STATUS_H: f32 = 26.0;
/// The dock takes about a quarter of the window, within these bounds.
pub const DOCK_MIN: f32 = 320.0;
pub const DOCK_MAX: f32 = 400.0;
/// Camera zoom shown as 100 % (logical pixels per 0.1").
pub const ZOOM_100: f32 = 12.0;
pub const ZOOM_STEPS: [u16; 6] = [50, 75, 100, 125, 150, 200];
const UNDO_LIMIT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Breadboard,
    Schematic,
    Pcb,
    Bridge,
    Scope,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Breadboard,
        Tab::Schematic,
        Tab::Pcb,
        Tab::Bridge,
        Tab::Scope,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Breadboard => "Breadboard",
            Tab::Schematic => "Schematic",
            Tab::Pcb => "PCB Layout",
            Tab::Bridge => "Code / lowlvl-cli Bridge",
            Tab::Scope => "Logic Analyzer",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Sel {
    None,
    Part(u32),
    Wire(u32),
    Note(u32),
}

/// What a mouse drag is doing.
#[derive(Debug, Clone)]
pub enum Drag {
    None,
    Pan {
        from: (f32, f32),
        cam: (f32, f32),
    },
    Move {
        uid: u32,
        grab: (f32, f32),
        before: Box<Project>,
        moved: bool,
    },
    MoveNote {
        uid: u32,
        grab: (f32, f32),
        before: Box<Project>,
    },
    Bend {
        wire: u32,
        index: usize,
        before: Box<Project>,
    },
    Knob {
        uid: u32,
        start_x: f32,
        start: f32,
        before: Box<Project>,
    },
    Palette {
        part: String,
    },
    Scroll {
        from: f32,
        start: f32,
    },
    /// The dock's left edge.
    Splitter {
        from: f32,
        start: f32,
    },
    /// The line between the palette and the inspector.
    DockSplit {
        from: f32,
        start: f32,
    },
    /// The scope overlay's title bar.
    ScopeMove {
        grab: (f32, f32),
    },
    /// The scope overlay's corner grip.
    ScopeResize {
        from: (f32, f32),
        start: (f32, f32),
    },
}

/// A control-bar dropdown that is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dropdown {
    Zoom,
    Grid,
}

/// What waits for an answer to "Save your changes?".
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Action(Action),
    Open(PathBuf),
}

/// A wire being drawn: click a pin, click to add bends, click a pin to end.
#[derive(Debug, Clone)]
pub struct Wiring {
    pub from: PinRef,
    pub bends: Vec<(f32, f32)>,
    pub pressed_at: (f32, f32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Focus {
    None,
    Search,
    /// An inspector property being edited.
    Field(String),
    Note(u32),
    Serial,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cam {
    /// World point at the canvas' top-left corner.
    pub x: f32,
    pub y: f32,
    /// Logical pixels per 0.1" unit.
    pub z: f32,
}

impl Default for Cam {
    fn default() -> Self {
        Self {
            x: -4.0,
            y: -4.0,
            z: 11.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    New,
    Open,
    Save,
    SaveAs,
    ImportPart,
    ExportPart,
    Template(usize),
    Exit,
    Undo,
    Redo,
    Duplicate,
    Rotate,
    Flip,
    Delete,
    Lock,
    AddNote,
    Themes,
    Perf(Performance),
    Grid,
    Flow,
    ScopeDock,
    ResetZoom,
    /// Zoom to a percentage of [`ZOOM_100`].
    Zoom(u16),
    /// Grid snapping: 0 = 0.1", 1 = 0.05", 2 = free.
    GridMode(u8),
    OpenDropdown(Dropdown),
    /// Switch to the n-th tab.
    Tab(u8),
    ProbeTool,
    ScopeCollapse,
    /// The link pill: connect, or launch lowlvl-cli when nothing is linked.
    LinkPill,
    Run,
    Pause,
    Step,
    Reset,
    Speed(u8),
    LoadFirmware,
    /// The answers to "Save your changes?".
    ConfirmSave,
    ConfirmDiscard,
    ConfirmCancel,
    LinkToggle,
    LaunchCli,
    LaunchDesktop,
    SyncTheme,
    Shortcuts,
    About,
}

pub struct MenuItem {
    pub label: String,
    pub keys: &'static str,
    pub action: Action,
    pub checked: Option<bool>,
}

/// Hit-test rectangles from the last frame.
#[derive(Default, Clone)]
pub struct Hits {
    pub menus: Vec<(f32, f32, f32, f32, usize)>,
    pub menu_items: Vec<(f32, f32, f32, f32, Action)>,
    pub tabs: Vec<(f32, f32, f32, f32, Tab)>,
    pub buttons: Vec<(f32, f32, f32, f32, Action)>,
    pub pills: Vec<(f32, f32, f32, f32, Option<Brand>)>,
    pub brand_headers: Vec<(f32, f32, f32, f32, Brand)>,
    pub palette_items: Vec<(f32, f32, f32, f32, String)>,
    pub fields: Vec<(f32, f32, f32, f32, String)>,
    pub swatches: Vec<(f32, f32, f32, f32, WireColor)>,
    pub themes: Vec<(f32, f32, f32, f32, String)>,
    pub search: (f32, f32, f32, f32),
    pub splitter: (f32, f32, f32, f32),
    pub dock_split: (f32, f32, f32, f32),
    pub scope_header: (f32, f32, f32, f32),
    pub scope_grip: (f32, f32, f32, f32),
    pub scope_body: (f32, f32, f32, f32),
    pub inspector_area: (f32, f32, f32, f32),
    /// Where the open control-bar dropdown hangs from.
    pub dropdown_at: (f32, f32),
    pub serial_input: (f32, f32, f32, f32),
    pub palette_area: (f32, f32, f32, f32),
}

pub fn inside(r: (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

pub struct App {
    pub settings: Settings,
    pub settings_path: Option<PathBuf>,
    pub themes: ThemeRegistry,
    /// lowlvl-cli's themes folder: downloaded themes are shared
    themes_dir: Option<PathBuf>,
    pub theme_list: Vec<String>,
    pub pal: Palette,
    pub preview: Option<String>,
    pub lib: Library,
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    undo: Vec<Project>,
    redo: Vec<Project>,
    pub netlist: Netlist,
    pub generation: u64,
    pub sel: Sel,
    pub tab: Tab,
    pub cam: Cam,
    pub drag: Drag,
    /// The mouse button that is held down.
    pub button: Option<crate::input::Button>,
    /// Where the button went down, until the pointer has clearly moved.
    pub press: Option<(f32, f32)>,
    /// The question about unsaved changes, while it is open.
    pub confirm: Option<Pending>,
    pub wiring: Option<Wiring>,
    pub hover_pin: Option<PinRef>,
    pub hover_wire: Option<u32>,
    pub hover_part: Option<u32>,
    pub mouse: (f32, f32),
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub space: bool,
    pub menu: Option<usize>,
    pub theme_picker: bool,
    /// First theme shown in the picker, when they do not all fit.
    pub theme_scroll: f32,
    pub shortcuts: bool,
    pub dropdown: Option<Dropdown>,
    /// Clicking a pin or wire attaches the next free scope channel.
    pub probe_tool: bool,
    /// Scope overlay: top-left offset from the canvas' bottom-right corner,
    /// size, and whether only its title bar shows.
    pub scope_at: (f32, f32),
    pub scope_size: (f32, f32),
    pub scope_collapsed: bool,
    /// Last left click (time, position), for double-clicks.
    pub last_click: Option<(Instant, (f32, f32))>,
    /// Smoothed window frame rate, 0 when idle.
    pub fps: f32,
    pub telemetry: crate::telemetry::Telemetry,
    pub focus: Focus,
    pub edit: String,
    pub search: String,
    pub brand: Option<Brand>,
    pub collapsed: HashSet<Brand>,
    pub palette_scroll: f32,
    pub inspector_scroll: f32,
    /// When set, chrome text outside its region is collected (tests).
    pub audit: Option<Vec<crate::gfx::Overflow>>,
    pub serial_scroll: f32,
    pub toast: Option<(String, Instant, bool)>,
    pub runner: Runner,
    pub view: View,
    pub link: Option<Arc<LinkServer>>,
    link_slot: LinkSlot,
    inbound_tx: Sender<Inbound>,
    link_rx: Receiver<Inbound>,
    pub cache_dir: Option<PathBuf>,
    pub hits: Hits,
    pub size: (f32, f32),
    pub fonts: Fonts,
    pub art: ArtCache,
    pub static_layer: Option<(StaticKey, tiny_skia::Pixmap)>,
    pub scope_ms: f32,
    pub pressed: Option<u32>,
    pub quit: bool,
    pub started: Instant,
    /// Last serial output / input, for the board's TX and RX LEDs.
    pub tx_flash: Option<Instant>,
    pub rx_flash: Option<Instant>,
    pub last_view_gen: u64,
    pub qemu: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StaticKey {
    pub generation: u64,
    pub cam: (i64, i64, i64),
    pub size: (u32, u32),
    pub theme: String,
    pub perf: Performance,
    pub grid: bool,
    pub canvas: (i32, i32, i32, i32),
}

impl App {
    pub fn new(
        settings: Settings,
        settings_path: Option<PathBuf>,
        parts_dir: Option<PathBuf>,
        cache_dir: Option<PathBuf>,
        themes_dir: Option<PathBuf>,
        notify: Box<dyn Fn() + Send>,
    ) -> Self {
        let themes = ThemeRegistry::load(themes_dir.as_deref());
        let theme_list = theme_names(&themes);
        let pal = Palette::named(&settings.theme, &themes);
        let lib = Library::load(parts_dir);
        let (events_tx, events_rx) = std::sync::mpsc::channel::<Event>();
        // link frames wake the window too: it sleeps while nothing moves
        let (inbound_tx, from_link) = std::sync::mpsc::channel::<Inbound>();
        let (to_app, link_rx) = std::sync::mpsc::channel();
        let notify = Arc::new(Mutex::new(notify));
        let wake = notify.clone();
        let _ = std::thread::Builder::new()
            .name("link wake".into())
            .spawn(move || {
                for m in from_link {
                    if to_app.send(m).is_err() {
                        return;
                    }
                    if let Ok(f) = wake.lock() {
                        f();
                    }
                }
            });
        let notify = Box::new(move || {
            if let Ok(f) = notify.lock() {
                f();
            }
        });
        let link_slot: LinkSlot = Default::default();
        lowlvl_sim_core::server::pump(events_rx, link_slot.clone());
        let build_dir = cache_dir
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .join("sim-hal");
        let runner = Runner::spawn(lib.parts.clone(), build_dir, events_tx, notify);
        runner.send(Cmd::MaxFps(settings.performance.fps()));
        let mut app = Self {
            settings,
            settings_path,
            themes,
            theme_list,
            pal,
            preview: None,
            lib,
            project: Project::default(),
            path: None,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            netlist: Netlist::default(),
            generation: 0,
            sel: Sel::None,
            tab: Tab::Breadboard,
            cam: Cam::default(),
            drag: Drag::None,
            button: None,
            press: None,
            confirm: None,
            wiring: None,
            hover_pin: None,
            hover_wire: None,
            hover_part: None,
            mouse: (0.0, 0.0),
            ctrl: false,
            shift: false,
            alt: false,
            space: false,
            menu: None,
            theme_picker: false,
            theme_scroll: 0.0,
            shortcuts: false,
            dropdown: None,
            probe_tool: false,
            scope_at: (-392.0, -162.0),
            scope_size: (380.0, 150.0),
            scope_collapsed: false,
            last_click: None,
            fps: 0.0,
            telemetry: crate::telemetry::Telemetry::default(),
            focus: Focus::None,
            edit: String::new(),
            search: String::new(),
            brand: None,
            collapsed: HashSet::new(),
            palette_scroll: 0.0,
            inspector_scroll: 0.0,
            audit: None,
            serial_scroll: 0.0,
            toast: None,
            runner,
            view: View::default(),
            link: None,
            link_slot,
            inbound_tx,
            link_rx,
            cache_dir,
            themes_dir,
            hits: Hits::default(),
            size: (1280.0, 800.0),
            fonts: Fonts::new(),
            art: ArtCache::default(),
            static_layer: None,
            scope_ms: 2.0,
            pressed: None,
            quit: false,
            started: Instant::now(),
            tx_flash: None,
            rx_flash: None,
            last_view_gen: 0,
            qemu: lowlvl_sim_core::hal::find_qemu(),
        };
        for w in app.lib.warnings.clone() {
            app.toast(w, true);
        }
        app.connect(false);
        app
    }

    /// Start the loopback server and write the session file.
    pub fn connect(&mut self, announce: bool) {
        let Some(cache) = self.cache_dir.clone() else {
            return;
        };
        match LinkServer::start(cache, &self.project.name, self.inbound_tx.clone()) {
            Ok(server) => {
                server.set_board(self.view.board.clone());
                if let Ok(mut s) = self.link_slot.lock() {
                    *s = Some(server.clone());
                }
                self.link = Some(server);
                if announce {
                    self.toast("waiting for lowlvl-cli on the loopback link", false);
                }
            }
            Err(e) => self.toast(format!("lowlvl-cli link unavailable: {e}"), true),
        }
    }

    pub fn disconnect(&mut self) {
        if let Ok(mut s) = self.link_slot.lock() {
            *s = None;
        }
        if let Some(l) = self.link.take() {
            l.shutdown();
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some((text.into(), Instant::now(), error));
    }

    pub fn def(&self, id: &str) -> Option<&PartDef> {
        self.lib
            .get(id)
            .or_else(|| self.project.embedded.iter().find(|d| d.id == id))
    }

    pub fn theme_name(&self) -> &str {
        self.preview.as_deref().unwrap_or(&self.settings.theme)
    }

    pub fn apply_theme(&mut self, name: &str, from_cli: bool) {
        if !self.theme_list.iter().any(|t| t == name) {
            return;
        }
        self.settings.theme = name.to_string();
        self.preview = None;
        self.pal = Palette::named(name, &self.themes);
        self.save_settings();
        if !from_cli
            && self.settings.sync_theme
            && let Some(l) = &self.link
        {
            l.broadcast(&SimToCli::ThemeSync { theme: name.into() });
        }
    }

    pub fn preview_theme(&mut self, name: Option<String>) {
        if self.preview == name {
            return;
        }
        self.preview = name;
        let n = self.theme_name().to_string();
        self.pal = Palette::named(&n, &self.themes);
    }

    pub fn save_settings(&self) {
        if let Some(p) = &self.settings_path {
            let _ = self.settings.save(p);
        }
    }

    // ------------------------------------------------------------ project

    /// After any change to `self.project`.
    pub fn changed(&mut self) {
        self.rebuild();
        self.runner.send(Cmd::SetProject(self.project.clone()));
    }

    fn rebuild(&mut self) {
        self.generation += 1;
        // a wire being drawn from a part that is gone
        if let Some(w) = &self.wiring
            && self.project.part(w.from.uid).is_none()
        {
            self.wiring = None;
        }
        let lib = &self.lib;
        let embedded = &self.project.embedded;
        self.netlist = Netlist::build(&self.project, &|id| {
            lib.get(id)
                .or_else(|| embedded.iter().find(|d| d.id == id))
                .cloned()
        });
        if let Some(l) = &self.link {
            l.set_project_name(&self.project.name);
        }
    }

    /// Record an undo step (the state before an edit) and apply.
    pub fn commit(&mut self, before: Project) {
        if before != self.project {
            self.undo.push(before);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.dirty = true;
        }
        self.changed();
    }

    pub fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        let before = self.project.clone();
        f(&mut self.project);
        self.commit(before);
    }

    pub fn undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.project, p));
            self.sel = Sel::None;
            self.dirty = true;
            self.changed();
        }
    }

    pub fn redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.project, p));
            self.sel = Sel::None;
            self.dirty = true;
            self.changed();
        }
    }

    pub fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        for d in &p.embedded {
            if self.lib.get(&d.id).is_none() {
                self.runner.send(Cmd::AddDef(d.clone()));
            }
        }
        self.project = p;
        self.path = path;
        self.undo.clear();
        self.redo.clear();
        self.sel = Sel::None;
        self.dirty = false;
        self.wiring = None;
        self.drag = Drag::None;
        self.pressed = None;
        self.focus = Focus::None;
        self.serial_scroll = 0.0;
        self.rebuild();
        self.runner.send(Cmd::Open(self.project.clone()));
        self.fit();
    }

    pub fn open(&mut self, path: &Path) {
        let lower = path.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".fzpz") || lower.ends_with(".json") {
            self.import_part(path);
            return;
        }
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|s| Project::parse(&s))
        {
            Ok(p) => {
                self.load_project(p, Some(path.to_path_buf()));
                self.settings.last_project = Some(path.to_path_buf());
                self.save_settings();
                self.toast(format!("opened {}", path.display()), false);
            }
            Err(e) => self.toast(format!("{}: {e}", path.display()), true),
        }
    }

    pub fn save(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| self.path.clone()) else {
            self.save_as();
            return;
        };
        let mut p = self.project.clone();
        // embed imported definitions so the file opens anywhere
        let used: std::collections::BTreeSet<&str> =
            p.parts.iter().map(|x| x.part.as_str()).collect();
        let builtin = lowlvl_sim_core::part::catalog();
        p.embedded = used
            .into_iter()
            .filter(|id| !builtin.iter().any(|b| b.id == *id))
            .filter_map(|id| self.def(id).cloned())
            .collect();
        if p.name.is_empty() || p.name == "untitled" {
            p.name = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            self.project.name = p.name.clone();
        }
        match write_file(&path, &p.to_json()) {
            Ok(()) => {
                self.dirty = false;
                self.path = Some(path.clone());
                self.settings.last_project = Some(path.clone());
                self.save_settings();
                self.toast(format!("saved {}", path.display()), false);
            }
            Err(e) => self.toast(format!("{}: {e}", path.display()), true),
        }
    }

    fn save_as(&mut self) {
        let name = format!("{}.lsim", self.project.name.replace(' ', "-"));
        if let Some(mut p) = rfd::FileDialog::new()
            .add_filter("lowlvl-sim circuit", &["lsim"])
            .set_file_name(name)
            .save_file()
        {
            if p.extension().is_none() {
                p.set_extension("lsim");
            }
            self.save(Some(p));
        }
    }

    pub fn import_part(&mut self, path: &Path) {
        match self.lib.import(path) {
            Ok(d) => {
                self.runner.send(Cmd::AddDef(d.clone()));
                let brand = d.brand.label();
                self.toast(
                    format!("imported “{}” ({brand}, {} pins)", d.title, d.pins.len()),
                    false,
                );
                self.brand = Some(Brand::Imported);
                let id = d.id.clone();
                self.place(&id, None);
            }
            Err(e) => self.toast(format!("import failed: {e}"), true),
        }
    }

    /// Width of the right dock: the saved width, else a quarter of the
    /// window, kept within [`DOCK_MIN`, `DOCK_MAX`] and never wider than half.
    pub fn dock_w(&self) -> f32 {
        let want = self.settings.dock_w.unwrap_or(self.size.0 * 0.24);
        want.clamp(DOCK_MIN, DOCK_MAX).min(self.size.0 * 0.5)
    }

    pub fn canvas_rect(&self) -> (f32, f32, f32, f32) {
        let top = MENU_H + TAB_H + CTRL_H;
        let w = (self.size.0 - self.dock_w()).max(100.0);
        let h = (self.size.1 - top - STATUS_H).max(100.0);
        (0.0, top, w, h)
    }

    /// The scope overlay inside the canvas, kept on screen.
    pub fn scope_rect(&self) -> (f32, f32, f32, f32) {
        let c = self.canvas_rect();
        let (w, h) = (
            self.scope_size.0.clamp(260.0, (c.2 - 16.0).max(260.0)),
            if self.scope_collapsed {
                26.0
            } else {
                self.scope_size.1.clamp(110.0, (c.3 - 16.0).max(110.0))
            },
        );
        let x =
            (c.0 + c.2 + self.scope_at.0).clamp(c.0 + 4.0, (c.0 + c.2 - w - 4.0).max(c.0 + 4.0));
        let y =
            (c.1 + c.3 + self.scope_at.1).clamp(c.1 + 4.0, (c.1 + c.3 - h - 4.0).max(c.1 + 4.0));
        (x, y, w, h)
    }

    pub fn zoom_pct(&self) -> u16 {
        (self.cam.z / ZOOM_100 * 100.0).round() as u16
    }

    pub fn to_world(&self, x: f32, y: f32) -> (f32, f32) {
        let c = self.canvas_rect();
        (
            (x - c.0) / self.cam.z + self.cam.x,
            (y - c.1) / self.cam.z + self.cam.y,
        )
    }

    /// Zoom to show the whole circuit.
    pub fn fit(&mut self) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &self.project.parts {
            let Some(d) = self.def(&p.part) else { continue };
            let (w, h) = if p.rot % 2 == 1 {
                (d.size.1, d.size.0)
            } else {
                d.size
            };
            let (cx, cy) = (p.x + d.size.0 / 2.0, p.y + d.size.1 / 2.0);
            b = (
                b.0.min(cx - w / 2.0),
                b.1.min(cy - h / 2.0),
                b.2.max(cx + w / 2.0),
                b.3.max(cy + h / 2.0),
            );
        }
        for n in &self.project.notes {
            b = (
                b.0.min(n.x),
                b.1.min(n.y),
                b.2.max(n.x + n.w),
                b.3.max(n.y + n.h),
            );
        }
        // hand-placed corners can lie outside every part
        for (x, y) in self.project.wires.iter().flat_map(|w| &w.bends) {
            b = (b.0.min(*x), b.1.min(*y), b.2.max(*x), b.3.max(*y));
        }
        if b.0 > b.2 {
            self.cam = Cam::default();
            return;
        }
        let c = self.canvas_rect();
        // keep the circuit clear of the scope overlay's band
        let reserved = if self.settings.scope_dock && self.tab == Tab::Breadboard {
            let r = self.scope_rect();
            (c.1 + c.3 - r.1 + 8.0).min(c.3 * 0.45)
        } else {
            0.0
        };
        let ch = c.3 - reserved;
        let (w, h) = (b.2 - b.0 + 8.0, b.3 - b.1 + 8.0);
        let z = (c.2 / w).min(ch / h).clamp(3.0, 18.0);
        self.cam = Cam {
            x: (b.0 + b.2) / 2.0 - c.2 / z / 2.0,
            y: (b.1 + b.3) / 2.0 - ch / z / 2.0,
            z,
        };
    }

    pub fn zoom_at(&mut self, factor: f32, sx: f32, sy: f32) {
        let (wx, wy) = self.to_world(sx, sy);
        let z = (self.cam.z * factor).clamp(2.0, 80.0);
        let c = self.canvas_rect();
        self.cam = Cam {
            x: wx - (sx - c.0) / z,
            y: wy - (sy - c.1) / z,
            z,
        };
    }

    // ------------------------------------------------------------ hit tests

    pub fn pin_at(&self, wx: f32, wy: f32) -> Option<PinRef> {
        let mut best: Option<(f32, PinRef, bool)> = None;
        for p in self.project.parts.iter().rev() {
            let Some(d) = self.def(&p.part) else { continue };
            let (lx, ly) = untransform(p, d, wx, wy);
            if lx < -1.0 || ly < -1.0 || lx > d.size.0 + 1.0 || ly > d.size.1 + 1.0 {
                continue;
            }
            for pin in &d.pins {
                let dist = ((pin.x - lx).powi(2) + (pin.y - ly).powi(2)).sqrt();
                // prefer a component's pin over the breadboard hole under it
                let board = d.kind == Kind::Breadboard;
                if dist < 0.45
                    && best
                        .as_ref()
                        .is_none_or(|b| (b.2 && !board) || (b.2 == board && dist < b.0))
                {
                    best = Some((
                        dist,
                        PinRef {
                            uid: p.uid,
                            pin: pin.id.clone(),
                        },
                        board,
                    ));
                }
            }
        }
        best.map(|b| b.1)
    }

    pub fn part_at(&self, wx: f32, wy: f32) -> Option<u32> {
        self.project.parts.iter().rev().find_map(|p| {
            let d = self.def(&p.part)?;
            let (lx, ly) = untransform(p, d, wx, wy);
            let m = 0.5;
            (lx >= -m && ly >= -m && lx <= d.size.0 + m && ly <= d.size.1 + m).then_some(p.uid)
        })
    }

    pub fn note_at(&self, wx: f32, wy: f32) -> Option<u32> {
        self.project
            .notes
            .iter()
            .rev()
            .find(|n| wx >= n.x && wy >= n.y && wx <= n.x + n.w && wy <= n.y + n.h)
            .map(|n| n.uid)
    }

    /// Points of a wire in world units: its pins and bends, or, without
    /// bends, an orthogonal route out of each pin's edge (kept as parts move).
    pub fn wire_points(&self, w: &Wire) -> Option<Vec<(f32, f32)>> {
        let end = |r: &PinRef| {
            let p = self.project.part(r.uid)?;
            pin_pos(p, self.def(&p.part)?, &r.pin)
        };
        let (a, b) = (end(&w.a)?, end(&w.b)?);
        if !w.bends.is_empty() {
            let mut pts = vec![a];
            pts.extend(&w.bends);
            pts.push(b);
            return Some(pts);
        }
        Some(route(a, self.pin_dir(&w.a), b, self.pin_dir(&w.b)))
    }

    /// The outward direction of a pin on a part's edge (world units), or
    /// `None` for pins inside a part (breadboard holes).
    pub fn pin_dir(&self, r: &PinRef) -> Option<(f32, f32)> {
        let p = self.project.part(r.uid)?;
        let d = self.def(&p.part)?;
        if d.kind == Kind::Breadboard {
            return None;
        }
        let pin = d.pin(&r.pin)?;
        let (w, h) = d.size;
        // the nearest edge; on a tie, the part's long axis (a resistor's
        // leads point sideways, an LED's up)
        let edges = [
            (pin.y, (0.0, -1.0), false),
            (h - pin.y, (0.0, 1.0), false),
            (pin.x, (-1.0, 0.0), true),
            (w - pin.x, (1.0, 0.0), true),
        ];
        let (dist, local, _) = edges.iter().copied().min_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| (a.2 != (w > h)).cmp(&(b.2 != (w > h))))
        })?;
        if dist > 0.6 {
            return None;
        }
        let t = crate::draw_parts::part_transform(p, d);
        let v = (
            t.sx * local.0 + t.kx * local.1,
            t.ky * local.0 + t.sy * local.1,
        );
        Some((v.0.round(), v.1.round()))
    }

    /// Turn a wire's route into editable corners and insert one at `at`;
    /// returns the new corner's index.
    pub fn insert_bend(&mut self, uid: u32, at: (f32, f32)) -> Option<usize> {
        let w = self.project.wires.iter().find(|w| w.uid == uid)?.clone();
        let pts = self.wire_points(&w)?;
        let seg = (0..pts.len() - 1).min_by(|&i, &j| {
            seg_dist(pts[i], pts[i + 1], at).total_cmp(&seg_dist(pts[j], pts[j + 1], at))
        })?;
        let mut bends: Vec<(f32, f32)> = pts[1..pts.len() - 1].to_vec();
        let p = (self.snap(at.0), self.snap(at.1));
        bends.insert(seg, p);
        if let Some(x) = self.project.wires.iter_mut().find(|x| x.uid == uid) {
            x.bends = bends;
        }
        self.generation += 1;
        Some(seg)
    }

    pub fn wire_at(&self, wx: f32, wy: f32) -> Option<u32> {
        self.project.wires.iter().rev().find_map(|w| {
            let pts = self.wire_points(w)?;
            pts.windows(2)
                .any(|s| seg_dist(s[0], s[1], (wx, wy)) < 0.4)
                .then_some(w.uid)
        })
    }

    /// Bend handle of the selected wire under the cursor.
    pub fn bend_at(&self, wx: f32, wy: f32) -> Option<(u32, usize)> {
        let Sel::Wire(uid) = self.sel else {
            return None;
        };
        let w = self.project.wires.iter().find(|w| w.uid == uid)?;
        w.bends
            .iter()
            .position(|b| (b.0 - wx).powi(2) + (b.1 - wy).powi(2) < 0.5 * 0.5)
            .map(|i| (uid, i))
    }

    // ------------------------------------------------------------ editing

    /// Snap a coordinate to the grid setting (Alt held: free).
    pub fn snap(&self, v: f32) -> f32 {
        match (self.settings.snap && !self.alt, self.settings.fine) {
            (true, false) => v.round(),
            (true, true) => (v * 2.0).round() / 2.0,
            _ => (v * 10.0).round() / 10.0,
        }
    }

    /// Place a part; at `at` (world) or the canvas centre.
    pub fn place(&mut self, id: &str, at: Option<(f32, f32)>) {
        let Some(d) = self.def(id).cloned() else {
            return;
        };
        let c = self.canvas_rect();
        let (wx, wy) = at.unwrap_or_else(|| self.to_world(c.0 + c.2 / 2.0, c.1 + c.3 / 2.0));
        let (x, y) = (
            self.snap(wx - d.size.0 / 2.0),
            self.snap(wy - d.size.1 / 2.0),
        );
        let mut uid = 0;
        self.edit(|p| {
            uid = p.uid();
            p.parts.push(Placed {
                uid,
                part: d.id.clone(),
                x,
                y,
                rot: 0,
                flip: false,
                locked: false,
                props: Default::default(),
            });
        });
        self.sel = Sel::Part(uid);
    }

    /// Clip a scope probe onto `pin` on the next free channel.
    pub fn attach_probe(&mut self, pin: PinRef) {
        let Some(pos) = self
            .project
            .part(pin.uid)
            .and_then(|p| pin_pos(p, self.def(&p.part)?, &pin.pin))
        else {
            return;
        };
        let mut used = [false; 4];
        let mut on_net = None;
        let net = self.netlist.net_of.get(&pin).copied();
        for p in &self.project.parts {
            let Some(d) = self.def(&p.part) else { continue };
            if d.kind != Kind::Probe {
                continue;
            }
            let ch = lowlvl_sim_core::project::prop_f32(p, d, "channel", 1.0) as usize;
            if (1..=4).contains(&ch) {
                used[ch - 1] = true;
                if net.is_some() && self.netlist.net(p.uid, "tip") == net {
                    on_net = Some(ch);
                }
            }
        }
        if let Some(ch) = on_net {
            self.toast(format!("CH{ch} already probes this net"), false);
            return;
        }
        let Some(ch) = used.iter().position(|u| !u).map(|i| i + 1) else {
            self.toast(
                "all four scope channels are in use: delete a probe first",
                true,
            );
            return;
        };
        let Some(id) = self
            .lib
            .parts
            .iter()
            .find(|d| d.kind == Kind::Probe)
            .map(|d| d.id.clone())
        else {
            return;
        };
        let mut uid = 0;
        self.edit(|p| {
            uid = p.uid();
            p.parts.push(Placed {
                uid,
                part: id,
                x: pos.0,
                y: pos.1,
                rot: 0,
                flip: false,
                locked: false,
                props: [("channel".to_string(), ch.to_string())]
                    .into_iter()
                    .collect(),
            });
        });
        self.settings.scope_dock = true;
        self.scope_collapsed = false;
        self.toast(
            format!("CH{ch} attached — it streams to the scope and lowlvl-cli's plotter"),
            false,
        );
    }

    pub fn delete_selection(&mut self) {
        match self.sel.clone() {
            Sel::Part(u) => {
                if self.project.part(u).is_some_and(|p| p.locked) {
                    self.toast("the part is locked (Edit → Lock Position)", true);
                    return;
                }
                self.edit(|p| p.remove_part(u));
            }
            Sel::Wire(u) => self.edit(|p| p.wires.retain(|w| w.uid != u)),
            Sel::Note(u) => self.edit(|p| p.notes.retain(|n| n.uid != u)),
            Sel::None => return,
        }
        self.sel = Sel::None;
    }

    pub fn rotate_selection(&mut self, flip: bool) {
        let Sel::Part(u) = self.sel else { return };
        if self.project.part(u).is_some_and(|p| p.locked) {
            return;
        }
        self.edit(|p| {
            if let Some(x) = p.part_mut(u) {
                if flip {
                    x.flip = !x.flip;
                } else {
                    x.rot = (x.rot + 1) % 4;
                }
            }
        });
    }

    pub fn duplicate(&mut self) {
        match self.sel.clone() {
            Sel::Part(u) => {
                let Some(mut copy) = self.project.part(u).cloned() else {
                    return;
                };
                let mut uid = 0;
                self.edit(|p| {
                    uid = p.uid();
                    copy.uid = uid;
                    copy.x += 2.0;
                    copy.y += 2.0;
                    copy.locked = false;
                    p.parts.push(copy);
                });
                self.sel = Sel::Part(uid);
            }
            Sel::Note(u) => {
                let Some(mut copy) = self.project.notes.iter().find(|n| n.uid == u).cloned() else {
                    return;
                };
                let mut uid = 0;
                self.edit(|p| {
                    uid = p.uid();
                    copy.uid = uid;
                    copy.x += 2.0;
                    copy.y += 2.0;
                    p.notes.push(copy);
                });
                self.sel = Sel::Note(uid);
            }
            _ => {}
        }
    }

    pub fn add_note(&mut self) {
        let c = self.canvas_rect();
        let (x, y) = self.to_world(c.0 + c.2 / 2.0, c.1 + c.3 / 2.0);
        let mut uid = 0;
        self.edit(|p| {
            uid = p.uid();
            p.notes.push(Note {
                uid,
                x: x.round(),
                y: y.round(),
                w: 18.0,
                h: 6.0,
                text: "Add a note".into(),
            });
        });
        self.sel = Sel::Note(uid);
        self.focus = Focus::Note(uid);
        self.edit = String::new();
    }

    pub fn set_prop(&mut self, key: &str, value: String) {
        let Sel::Part(u) = self.sel else { return };
        match key {
            "x" | "y" => {
                let Ok(v) = value.trim().parse::<f32>() else {
                    self.toast("enter a number", true);
                    return;
                };
                if !v.is_finite() || v.abs() > 10_000.0 {
                    return;
                }
                self.edit(|p| {
                    if let Some(x) = p.part_mut(u) {
                        if key == "x" {
                            x.x = v;
                        } else {
                            x.y = v;
                        }
                    }
                });
            }
            _ => {
                if key == "ohms"
                    && lowlvl_sim_core::color::parse_ohms(&value)
                        .is_none_or(|o| !(1.0..=10e6).contains(&o))
                {
                    self.toast("resistance must be 1 Ω – 10 MΩ (e.g. 220, 4.7k, 1M)", true);
                    return;
                }
                let text_prop = matches!(key, "ohms" | "color" | "common" | "chip" | "address");
                if !text_prop && value.trim().parse::<f32>().is_err() {
                    self.toast(format!("{key}: enter a number"), true);
                    return;
                }
                let k = key.to_string();
                self.edit(|p| {
                    if let Some(x) = p.part_mut(u) {
                        x.props.insert(k, value.trim().to_string());
                    }
                });
            }
        }
    }

    pub fn finish_wire(&mut self, to: PinRef) {
        let Some(w) = self.wiring.take() else { return };
        if w.from == to {
            return;
        }
        let color = self.default_wire_color(&w.from, &to);
        let mut uid = 0;
        self.edit(|p| {
            uid = p.uid();
            p.wires.push(Wire {
                uid,
                a: w.from,
                b: to,
                bends: w.bends,
                color,
            });
        });
        self.sel = Sel::Wire(uid);
    }

    /// Red for supply pins, black for ground, blue otherwise.
    fn default_wire_color(&self, a: &PinRef, b: &PinRef) -> WireColor {
        let name = |r: &PinRef| {
            let p = self.project.part(r.uid)?;
            let d = self.def(&p.part)?;
            Some(d.pin(&r.pin)?.name.to_ascii_uppercase())
        };
        let names: Vec<String> = [a, b].iter().filter_map(|r| name(r)).collect();
        if names
            .iter()
            .any(|n| n.starts_with("GND") || n.starts_with("BN") || n.starts_with("TN") || n == "-")
        {
            WireColor::Black
        } else if names.iter().any(|n| {
            ["5V", "3V3", "VCC", "VIN", "+", "VM"].contains(&n.as_str())
                || n.starts_with("BP")
                || n.starts_with("TP")
        }) {
            WireColor::Red
        } else {
            WireColor::Blue
        }
    }

    // ------------------------------------------------------------ actions

    /// Do `a`, but ask first if it would throw away unsaved changes.
    pub fn action(&mut self, a: Action) {
        self.menu = None;
        self.commit_focus();
        let replaces = matches!(
            a,
            Action::New | Action::Open | Action::Template(_) | Action::Exit
        );
        if replaces && self.dirty {
            self.confirm = Some(Pending::Action(a));
        } else {
            self.perform(a);
        }
    }

    /// Open a circuit, asking first about unsaved changes to this one.
    pub fn open_asking(&mut self, path: &Path) {
        self.commit_focus();
        if self.dirty {
            self.confirm = Some(Pending::Open(path.to_path_buf()));
        } else {
            self.open(path);
        }
    }

    fn answer(&mut self, a: Action) {
        let Some(p) = self.confirm.take() else { return };
        match a {
            Action::ConfirmSave => {
                self.save(None);
                if self.dirty {
                    // not saved (cancelled, or the disk is full): stay
                    return;
                }
            }
            Action::ConfirmDiscard => {}
            _ => return,
        }
        match p {
            Pending::Action(a) => self.perform(a),
            Pending::Open(path) => self.open(&path),
        }
    }

    fn perform(&mut self, a: Action) {
        let open = self.dropdown.take();
        match a {
            Action::ConfirmSave | Action::ConfirmDiscard | Action::ConfirmCancel => self.answer(a),
            Action::New => {
                self.load_project(Project::default(), None);
            }
            Action::Open => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("lowlvl-sim circuit", &["lsim"])
                    .pick_file()
                {
                    self.open(&p);
                }
            }
            Action::Save => self.save(None),
            Action::SaveAs => self.save_as(),
            Action::ImportPart => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Fritzing part or lowlvl part", &["fzpz", "json"])
                    .pick_file()
                {
                    self.import_part(&p);
                }
            }
            Action::ExportPart => {
                let Sel::Part(u) = self.sel else {
                    self.toast("select a part to export", true);
                    return;
                };
                let Some(d) = self
                    .project
                    .part(u)
                    .and_then(|p| self.def(&p.part))
                    .cloned()
                else {
                    return;
                };
                let name = format!(
                    "{}.lowlvl-part.json",
                    if safe_id(&d.id) { &d.id } else { "part" }
                );
                if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
                    match std::fs::write(&path, lowlvl_sim_core::part::to_json_part(&d)) {
                        Ok(()) => self.toast(format!("exported {}", path.display()), false),
                        Err(e) => self.toast(e.to_string(), true),
                    }
                }
            }
            Action::Template(i) => self.load_template(i),
            Action::Exit => self.quit = true,
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::Duplicate => self.duplicate(),
            Action::Rotate => self.rotate_selection(false),
            Action::Flip => self.rotate_selection(true),
            Action::Delete => self.delete_selection(),
            Action::Lock => {
                if let Sel::Part(u) = self.sel {
                    self.edit(|p| {
                        if let Some(x) = p.part_mut(u) {
                            x.locked = !x.locked;
                        }
                    });
                }
            }
            Action::AddNote => self.add_note(),
            Action::Themes => self.theme_picker = !self.theme_picker,
            Action::Perf(m) => {
                self.settings.performance = m;
                self.runner.send(Cmd::MaxFps(m.fps()));
                self.static_layer = None;
                self.save_settings();
            }
            Action::Grid => {
                self.settings.grid = !self.settings.grid;
                self.save_settings();
            }
            Action::Flow => {
                self.settings.current_flow = !self.settings.current_flow;
                self.save_settings();
            }
            Action::ScopeDock => {
                self.settings.scope_dock = !self.settings.scope_dock;
                self.save_settings();
            }
            Action::ResetZoom => self.fit(),
            Action::Zoom(pct) => {
                let c = self.canvas_rect();
                let f = ZOOM_100 * pct as f32 / 100.0 / self.cam.z;
                self.zoom_at(f, c.0 + c.2 / 2.0, c.1 + c.3 / 2.0);
            }
            Action::GridMode(m) => {
                self.settings.snap = m < 2;
                self.settings.fine = m == 1;
                self.save_settings();
            }
            Action::OpenDropdown(d) => {
                // a second click on the same button closes it
                self.dropdown = if open == Some(d) { None } else { Some(d) };
            }
            Action::Tab(i) => {
                self.tab = Tab::ALL[(i as usize).min(Tab::ALL.len() - 1)];
                self.wiring = None;
            }
            Action::ProbeTool => {
                self.probe_tool = !self.probe_tool;
                self.wiring = None;
                if self.probe_tool {
                    self.toast(
                        "Probe: click a pin or wire to attach the next free channel",
                        false,
                    );
                }
            }
            Action::ScopeCollapse => self.scope_collapsed = !self.scope_collapsed,
            Action::LinkPill => {
                if self.link.as_ref().is_some_and(|l| l.clients() > 0) {
                    self.toast(
                        "lowlvl-cli is linked; use Tools → Disconnect to end the session",
                        false,
                    );
                } else {
                    if self.link.is_none() {
                        self.connect(false);
                    }
                    let r = crate::link::launch_cli(self.sketch_dir().as_deref());
                    self.report(r);
                }
            }
            Action::Run => self.runner.send(Cmd::Run),
            Action::Pause => self.runner.send(Cmd::Pause),
            Action::Step => self.runner.send(Cmd::Step(0.001)),
            Action::Reset => self.runner.send(Cmd::Reset),
            Action::Speed(tenths) => self.runner.send(Cmd::Speed(tenths as f32 / 10.0)),
            Action::LoadFirmware => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Firmware or sketch", &["hex", "elf", "ino", "cpp"])
                    .pick_file()
                {
                    self.flash_file(&p);
                }
            }
            Action::LinkToggle => self.toggle_link(),
            Action::LaunchCli => {
                let r = crate::link::launch_cli(self.sketch_dir().as_deref());
                self.report(r);
            }
            Action::LaunchDesktop => {
                let r = crate::link::launch_desktop(self.sketch_dir().as_deref());
                self.report(r);
            }
            Action::SyncTheme => {
                self.settings.sync_theme = !self.settings.sync_theme;
                self.save_settings();
            }
            Action::Shortcuts => self.shortcuts = !self.shortcuts,
            Action::About => self.toast(
                format!(
                    "lowlvl-sim {} — CPU-only circuit and MCU simulator (Apache-2.0). Theme: {}.",
                    env!("CARGO_PKG_VERSION"),
                    self.settings.theme
                ),
                false,
            ),
        }
    }

    fn report(&mut self, r: Result<String, String>) {
        match r {
            Ok(m) => self.toast(m, false),
            Err(e) => self.toast(e, true),
        }
    }

    /// The folder next to the open `.lsim`, offered to lowlvl-cli.
    fn sketch_dir(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
    }

    pub fn flash_file(&mut self, p: &Path) {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let format = match ext.as_str() {
            "hex" => FirmwareFormat::Hex,
            "elf" => FirmwareFormat::Elf,
            _ => FirmwareFormat::NativeHal,
        };
        let path = if format == FirmwareFormat::NativeHal {
            p.parent().unwrap_or(p).to_path_buf()
        } else {
            p.to_path_buf()
        };
        self.runner.send(Cmd::Flash {
            format,
            path,
            fqbn: String::new(),
        });
    }

    pub fn load_template(&mut self, i: usize) {
        let (p, demo) = templates::build(i);
        self.load_project(p, None);
        if demo {
            match lowlvl_sim_core::avr::load::parse_hex(templates::BLINK_HEX) {
                Ok(image) => self.runner.send(Cmd::FlashImage {
                    image,
                    fqbn: "arduino:avr:uno".into(),
                }),
                Err(e) => self.toast(format!("demo firmware: {e}"), true),
            }
        }
        self.toast(
            format!(
                "template: {}",
                templates::NAMES[i.min(templates::NAMES.len() - 1)]
            ),
            false,
        );
    }

    pub fn toggle_link(&mut self) {
        if self.link.is_some() {
            self.disconnect();
            self.toast("disconnected from lowlvl-cli (session closed)", false);
        } else {
            self.connect(true);
        }
    }

    /// Poll the simulation view and the link; true if something changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Ok(v) = self.runner.view.lock()
            && v.generation != self.last_view_gen
        {
            self.last_view_gen = v.generation;
            if v.serial_total != self.view.serial_total {
                self.tx_flash = Some(Instant::now());
            }
            self.view = v.clone();
            changed = true;
        }
        let inbound: Vec<Inbound> = if self.link.is_some() {
            self.link_rx.try_iter().take(256).collect()
        } else {
            self.link_rx.try_iter().take(256).for_each(drop);
            Vec::new()
        };
        for m in inbound {
            changed = true;
            let Inbound::Msg(msg) = m else { continue };
            match msg {
                CliToSim::FlashFirmware {
                    format,
                    path,
                    board_fqbn,
                    ..
                } => {
                    self.toast(
                        format!("⚡ flashing from lowlvl-cli: {}", path.display()),
                        false,
                    );
                    self.runner.send(Cmd::Flash {
                        format,
                        path,
                        fqbn: board_fqbn,
                    });
                }
                CliToSim::SerialTx { data } => {
                    self.rx_flash = Some(Instant::now());
                    self.runner.send(Cmd::SerialIn(data));
                }
                CliToSim::SetBaud { baud } => self.runner.send(Cmd::SetBaud(baud)),
                CliToSim::SimControl { action } => self.runner.send(match action {
                    SimAction::Run => Cmd::Run,
                    SimAction::Pause => Cmd::Pause,
                    SimAction::Reset => Cmd::Reset,
                }),
                CliToSim::ThemeSync { theme } => {
                    if self.settings.sync_theme {
                        if !self.theme_list.contains(&theme) {
                            // just downloaded in lowlvl-cli
                            self.themes = ThemeRegistry::load(self.themes_dir.as_deref());
                            self.theme_list = theme_names(&self.themes);
                        }
                        self.apply_theme(&theme, true);
                    }
                }
                CliToSim::Hello { .. } => {}
            }
        }
        changed |= self.telemetry.poll();
        if self
            .toast
            .as_ref()
            .is_some_and(|t| t.1.elapsed().as_secs() >= 6)
        {
            self.toast = None;
            changed = true;
        }
        changed
    }
}

/// Replace a file in one step: a crash or a full disk leaves the old one.
fn write_file(path: &Path, text: &str) -> std::io::Result<()> {
    // through a link, to the file it names
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

/// An orthogonal route from `a` to `b`: a short lead straight out of each
/// pin that has an edge direction, joined by one elbow.
pub fn route(
    a: (f32, f32),
    da: Option<(f32, f32)>,
    b: (f32, f32),
    db: Option<(f32, f32)>,
) -> Vec<(f32, f32)> {
    const LEAD: f32 = 1.5;
    if (a.0 - b.0).abs() < 0.05 || (a.1 - b.1).abs() < 0.05 {
        return vec![a, b];
    }
    let out = |p: (f32, f32), d: Option<(f32, f32)>| {
        d.map(|d| (p.0 + d.0 * LEAD, p.1 + d.1 * LEAD)).unwrap_or(p)
    };
    let (a1, b1) = (out(a, da), out(b, db));
    let vertical_lead = |d: Option<(f32, f32)>| d.map(|d| d.1.abs() > 0.5);
    // after a vertical lead go across, after a horizontal one go up or down
    let elbow = match (vertical_lead(da), vertical_lead(db)) {
        (Some(true), _) | (None, Some(true)) => (b1.0, a1.1),
        (Some(false), _) | (None, Some(false)) => (a1.0, b1.1),
        (None, None) if (b.1 - a.1).abs() > (b.0 - a.0).abs() => (a1.0, b1.1),
        (None, None) => (b1.0, a1.1),
    };
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(5);
    for p in [a, a1, elbow, b1, b] {
        if pts
            .last()
            .is_none_or(|q: &(f32, f32)| (q.0 - p.0).abs() + (q.1 - p.1).abs() > 1e-4)
        {
            pts.push(p);
        }
    }
    // drop points in the middle of a straight run
    let mut i = 1;
    while i + 1 < pts.len() {
        let (p, q, r) = (pts[i - 1], pts[i], pts[i + 1]);
        let cross = (q.0 - p.0) * (r.1 - q.1) - (q.1 - p.1) * (r.0 - q.0);
        if cross.abs() < 1e-4 {
            pts.remove(i);
        } else {
            i += 1;
        }
    }
    pts
}

pub fn seg_dist(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let (x, y) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt()
}
