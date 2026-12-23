// SPDX-License-Identifier: Apache-2.0
//! Application state, key routing and frame rendering. Actions, jobs and the
//! clangd glue live in `actions.rs`, `jobs.rs` and `lspglue.rs`.

use crate::diag::{self, DiagStore};
use crate::editor::Editor;
use crate::editor::view::{self as edview, ViewOpts, clip, display_width};
use crate::input::{has_alt, has_control, has_shift, to_chord, typed_char};
use crate::lspglue::LspState;
use crate::msg::AppEvent;
use crate::overlays::{self, Overlay};
use crate::style::Palette;
use crate::views::home::{self, Health, HomeAction, HomeStatus};
use crate::views::manager::ManagerView;
use crate::views::output::OutputView;
use crate::widgets::InputResult;
use crate::workspace::{Content, WindowKey, Workspace};
use lowlvl_core::config::{Config, DiagnosticStyle};
use lowlvl_core::keymap::{Action, Keymap};
use lowlvl_core::paths::AppPaths;
use lowlvl_core::theme::{ColorDepth, Slot, ThemeRegistry};
use lowlvl_engine::project::Project;
use lowlvl_engine::serial::PortInfo;
use lowlvl_engine::toolchain::Toolchains;
use ratatui::Frame;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

pub const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum RestartTrigger {
    #[default]
    Idle,
    Waiting(Instant),
    Restarting,
}

impl RestartTrigger {
    fn schedule(&mut self, now: Instant) {
        *self = Self::Waiting(now + Duration::from_secs(1));
    }

    fn pending(self) -> bool {
        matches!(self, Self::Waiting(_))
    }

    fn advance(&mut self, now: Instant) -> bool {
        if matches!(self, Self::Waiting(deadline) if now >= *deadline) {
            *self = Self::Restarting;
            true
        } else {
            false
        }
    }
}

/// What `lowlvl-cli` was started with.
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub path: Option<PathBuf>,
    pub theme: Option<String>,
    pub paths: Option<AppPaths>,
    /// Target triple of this build (for the self-updater).
    pub target: String,
    /// `--offline`: no update checks of any kind.
    pub offline: bool,
}

/// An external program that needs the real terminal (debugger, $EDITOR).
#[derive(Debug, Clone)]
pub struct ExternalCmd {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// Window to reload from disk afterwards.
    pub reload: Option<u64>,
}

pub struct RunningJob {
    pub id: u64,
    pub abort: tokio::task::AbortHandle,
    pub stdin: Option<UnboundedSender<Vec<u8>>>,
    pub window: WindowKey,
}

pub struct App {
    pub tx: UnboundedSender<AppEvent>,
    pub detect_ports: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub paths: Option<AppPaths>,
    pub config: Config,
    pub registry: ThemeRegistry,
    pub depth: ColorDepth,
    pub pal: Palette,
    pub keymap: Keymap,
    pub ws: Workspace,
    pub overlays: Vec<Overlay>,
    pub diags: DiagStore,
    pub banner_armed: bool,
    pub(crate) reading: crate::telemetry::Reading,
    pub(crate) meter_start: u16,
    pub desk: crate::studio::Desk,
    pub home_sel: usize,
    tool_column: usize,
    pub(crate) host_plot: Option<Box<crate::views::serial::PlotView>>,
    pub status: Option<(String, bool, Instant)>,
    pub toolchains: Option<Toolchains>,
    pub ports: Vec<PortInfo>,
    pub project: Option<Project>,
    pub env_name: Option<String>,
    pub selected_port: Option<String>,
    pub clipboard: String,
    pub quit: bool,
    pub dirty: bool,
    pub enhanced_keys: bool,
    pub job: Option<RunningJob>,
    pub next_job: u64,
    pub suspend: Option<ExternalCmd>,
    pub lsp: Option<LspState>,
    pub frame: usize,
    pub screen: Rect,
    pub cursor_screen: Option<(u16, u16)>,
    pub untitled_seq: u64,
    pub format_then_save: std::collections::HashSet<u64>,
    pub pending_board_picker: Option<u64>,
    pub launch_path: Option<PathBuf>,
    pub serial_tx: tokio::sync::mpsc::Sender<lowlvl_engine::serial::SerialEvent>,
    pub serial: std::collections::HashMap<String, crate::serialglue::SerialConn>,
    pub next_session: u64,
    pub handoff: Option<crate::serialglue::Handoff>,
    /// (section, used, max) from the last arduino-cli build.
    pub build_sizes: Vec<(String, u64, u64)>,
    pub target: String,
    /// After the port picker: open the monitor (false) or plotter (true).
    pub pending_serial: Option<bool>,
    pub update_checked: bool,
    pub offline: bool,
    /// The first frame has been drawn (background checks wait for it).
    pub started: bool,
    pub boards: crate::boardglue::BoardWatch,
    /// A newer lowlvl-cli release found by the background check.
    pub cli_update: Option<lowlvl_engine::updater::Release>,
    /// The Home banner was dismissed with Esc ("Later") this session.
    pub cli_banner_hidden: bool,
    /// Quit, then start the updated executable.
    pub restart_requested: bool,
    restart_trigger: RestartTrigger,
}

/// Window names in the tab bar, and the short form a narrow bar uses.
pub(crate) const TABS: [(&str, &str); 8] = [
    ("Home", "Home"),
    ("Code Studio", "Code"),
    ("Serial", "Serial"),
    ("Plotter", "Plotter"),
    ("Libs & Pkgs", "Libs"),
    ("Preferences", "Prefs"),
    ("RTOS/GDB", "RTOS"),
    ("Hex/Mem/SVD", "Hex"),
];

impl App {
    pub fn new(
        opts: LaunchOptions,
        tx: UnboundedSender<AppEvent>,
        serial_tx: tokio::sync::mpsc::Sender<lowlvl_engine::serial::SerialEvent>,
        enhanced_keys: bool,
    ) -> Self {
        let _ = crate::terminal_env::name();
        let mut warnings = Vec::new();
        let mut config = match &opts.paths {
            Some(p) => {
                let l = Config::load(&p.config_file());
                warnings.extend(l.warnings);
                l.config
            }
            None => Config::default(),
        };
        // CLI releases remain manual. Board checks have their own persisted opt-in.
        config.updates.auto_check_updates = false;
        let registry =
            ThemeRegistry::load(opts.paths.as_ref().map(AppPaths::themes_dir).as_deref());
        warnings.extend(registry.warnings.iter().cloned());
        let depth = std::env::var("LOWLVL_COLORS")
            .ok()
            .and_then(|v| ColorDepth::parse(&v))
            .unwrap_or(ColorDepth::TrueColor);
        let wanted = opts.theme.clone().unwrap_or_else(|| config.theme.clone());
        let (theme, missing) = registry.resolve(&wanted);
        warnings.extend(missing);
        let keymap = match Keymap::build(&config.keys) {
            Ok(k) => k,
            Err(errs) => {
                warnings.extend(errs.iter().map(ToString::to_string));
                Keymap::defaults()
            }
        };
        let first_run = !config.first_run_completed && opts.theme.is_none();
        let mut app = Self {
            detect_ports: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
                config.studio.detect,
            )),
            tx,
            paths: opts.paths,
            config,
            pal: Palette::new(theme.for_depth(depth)),
            registry,
            depth,
            keymap,
            ws: Workspace::new(),
            overlays: Vec::new(),
            diags: DiagStore::default(),
            banner_armed: false,
            reading: Default::default(),
            meter_start: u16::MAX,
            desk: crate::studio::Desk::default(),
            home_sel: 0,
            tool_column: 0,
            host_plot: None,
            status: None,
            toolchains: None,
            ports: Vec::new(),
            project: None,
            env_name: None,
            selected_port: None,
            clipboard: String::new(),
            quit: false,
            dirty: true,
            enhanced_keys,
            job: None,
            next_job: 1,
            suspend: None,
            lsp: None,
            frame: 0,
            screen: Rect::default(),
            cursor_screen: None,
            untitled_seq: 0,
            format_then_save: Default::default(),
            pending_board_picker: None,
            launch_path: opts.path,
            serial_tx,
            serial: Default::default(),
            next_session: 1,
            handoff: None,
            build_sizes: Vec::new(),
            target: opts.target,
            pending_serial: None,
            update_checked: false,
            offline: opts.offline,
            started: false,
            boards: Default::default(),
            cli_update: None,
            cli_banner_hidden: false,
            restart_requested: false,
            restart_trigger: RestartTrigger::default(),
        };
        app.init_modules();
        if first_run {
            let names = app.theme_names();
            let sel = names
                .iter()
                .position(|n| n.eq_ignore_ascii_case(&app.pal.theme.name))
                .unwrap_or(0);
            app.overlays.push(Overlay::ThemePicker {
                sel,
                first_run: true,
                custom: None,
                previous: app.pal.theme.name.clone(),
            });
        }
        if !warnings.is_empty() {
            app.set_status(warnings.join(" · "), true);
        }
        app
    }

    pub fn theme_names(&self) -> Vec<String> {
        self.registry
            .names()
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    pub fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some((text.into(), error, Instant::now()));
        self.dirty = true;
    }

    /// How long the loop may sleep before it needs to wake for timers.
    pub fn live_plot(&self) -> bool {
        (matches!(&self.ws.active().content, Content::Plot(p) if !p.paused)
            || self.desk.inline.is_some() && matches!(self.ws.active().content, Content::Editor(_)))
            && self.overlays.is_empty()
            && !self.diags.drawer_open
    }

    /// Serial data or a live plot may arrive at any rate: redraws are paced.
    pub fn streaming(&self) -> bool {
        self.live_plot() || !self.serial.is_empty()
    }

    pub fn tick_interval(&self) -> Duration {
        if self.desk.hub.is_some()
            || self.desk.standalone.is_some()
            || self.live_plot()
            || self.package_busy()
        {
            return Duration::from_millis(34);
        }
        if matches!(
            self.overlays.last(),
            Some(Overlay::ThemePicker { custom: None, .. })
        ) || matches!(&self.ws.active().content, Content::Output(o) if o.busy)
            || matches!(&self.ws.active().content, Content::Manager(m) if m.busy || m.search_due.is_some())
        {
            return Duration::from_millis(80);
        }
        let needs_timer = self.restart_trigger.pending()
            || self.diags.toast_until.is_some()
            || self.lsp.as_ref().is_some_and(LspState::has_pending)
            || self.status.is_some();
        if needs_timer {
            Duration::from_millis(120)
        } else {
            Duration::from_secs(2)
        }
    }

    pub fn on_tick(&mut self) {
        self.poll_library_search();
        // A plugged-in board's My Boards prompt waits for other modals and checks.
        if self.overlays.is_empty()
            && self.job.is_none()
            && self.boards.inflight.is_none()
            && let Some((name, fqbn, port)) = self.desk.plugged.take()
        {
            self.board_plugged(name, &fqbn, &port);
        }
        let mut detach = false;
        let mut export = None;
        for w in self.ws.windows_mut() {
            if let Content::Plot(p) = &mut w.content {
                detach |= std::mem::take(&mut p.scope.detach);
                if std::mem::take(&mut p.scope.export) {
                    export = Some(p.data.clone());
                }
            }
        }
        if let Some(data) = export {
            crate::views::scope::analysis::export(self, data);
        }
        if detach && self.desk.standalone.is_none() {
            self.detach_plot();
        }
        self.poll_hub();
        if self.desk.standalone.is_some() {
            if self.desk.peer.is_some() {
                self.poll_peer();
            } else {
                self.watch_plot();
            }
            return;
        }
        self.poll_package();
        self.maybe_check_boards();
        self.frame = self.frame.wrapping_add(1);
        if self.tick_interval() <= Duration::from_millis(80) {
            self.dirty = true;
        }
        if self.diags.tick() {
            self.dirty = true;
        }
        if let Some((_, _, at)) = &self.status
            && at.elapsed() > Duration::from_secs(6)
        {
            self.status = None;
            self.dirty = true;
        }
        if self.restart_trigger.advance(Instant::now()) {
            self.restart_requested = true;
            self.dispatch(Action::Quit);
        }
        self.lsp_flush(false);
        for w in self.ws.windows_mut() {
            if let Content::Serial(v) = &mut w.content {
                v.flush_log();
            }
        }
    }

    pub fn request_restart(&mut self) {
        self.restart_trigger.schedule(Instant::now());
    }

    pub fn spinner(&self) -> &'static str {
        SPINNER[self.frame % SPINNER.len()]
    }

    pub fn styles(&self) -> &[DiagnosticStyle] {
        &self.config.diagnostics.styles
    }

    pub fn active_editor(&mut self) -> Option<&mut Editor> {
        match &mut self.ws.active_mut().content {
            Content::Editor(e) => Some(e),
            _ => None,
        }
    }

    pub fn editor_by_id(&mut self, id: u64) -> Option<&mut Editor> {
        match &mut self.ws.get_mut_by_id(id)?.content {
            Content::Editor(e) => Some(e),
            _ => None,
        }
    }

    pub fn output_mut(&mut self, key: &WindowKey) -> Option<&mut OutputView> {
        let i = self.ws.index_of(key)?;
        match &mut self.ws.windows_mut()[i].content {
            Content::Output(o) => Some(o),
            _ => None,
        }
    }

    pub fn manager_mut(&mut self, name: &'static str) -> Option<&mut ManagerView> {
        let i = self.ws.index_of(&WindowKey::Manager(name))?;
        match &mut self.ws.windows_mut()[i].content {
            Content::Manager(m) => Some(m),
            _ => None,
        }
    }

    // ---- events ----------------------------------------------------------

    pub fn handle_event(&mut self, ev: AppEvent) {
        if let AppEvent::Term(Event::Mouse(m)) = &ev
            && m.kind == ratatui::crossterm::event::MouseEventKind::Moved
        {
            // u16::MAX = the pointer left the window (lowlvl-desktop).
            let inside = m.column != u16::MAX && self.config.mouse_enabled;
            if matches!(self.overlays.last(), Some(Overlay::Rtos))
                && self.rtos_hover(if inside { m.column } else { u16::MAX }, m.row)
            {
                self.dirty = true;
            }
            self.hover_move(inside.then_some((m.column, m.row)));
            return;
        }
        self.dirty = true;
        if matches!(ev, AppEvent::Term(Event::Mouse(_) | Event::Paste(_))) {
            self.desk.last_escape = None;
        }
        let from = self.ws.active().id;
        if let Some(project) = &self.project {
            self.desk.bridge.remember(
                &project.root,
                self.env_name.clone(),
                self.selected_port.clone(),
            );
        }
        let transient = matches!(self.ws.active().content, Content::Manager(_));
        match ev {
            AppEvent::Term(Event::Mouse(m)) if self.config.mouse_enabled => self.mouse(m),
            AppEvent::Term(Event::Key(k)) => self.handle_key(k),
            AppEvent::Term(Event::Paste(text)) => self.handle_paste(&text),
            AppEvent::Term(_) => {}
            other => self.handle_background(other),
        }
        if self.ws.active().id != from {
            self.switch_context();
            if !matches!(self.ws.active().content, Content::Editor(_)) {
                self.desk.bridge.disconnect();
            }
        }
        if transient
            && self.ws.active().id != from
            && let Some(i) = self.ws.windows().iter().position(|w| w.id == from)
        {
            self.ws.close(i);
        }
    }

    fn handle_paste(&mut self, text: &str) {
        if let Some(d) = &mut self.desk.dialog {
            d.paste(text);
            return;
        }
        if let Some(ov) = self.overlays.last_mut() {
            match ov {
                Overlay::Palette { input, .. }
                | Overlay::Prompt { input, .. }
                | Overlay::Picker { input, .. } => input.insert_str(text),
                _ => {}
            }
            return;
        }
        match &mut self.ws.active_mut().content {
            Content::Editor(e) => {
                if let Some(fs) = &mut e.find {
                    let field = if fs.field == 1 {
                        &mut fs.replacement
                    } else {
                        &mut fs.query
                    };
                    field.push_str(&text.replace(['\n', '\r'], " "));
                } else {
                    e.insert_text(text);
                    let id = self.ws.active().id;
                    self.lsp_changed(id);
                }
            }
            Content::Output(o) if o.accepts_input => o.input.insert_str(text),
            Content::Manager(m) => {
                m.input().insert_str(text);
                if m.form.is_none() {
                    m.typing = true;
                    m.refresh();
                }
            }
            Content::Serial(v) => v.input.insert_str(&text.replace(['\n', '\r'], " ")),
            Content::Memory(m) => m.filter.insert_str(text),
            _ => {}
        }
    }

    /// Whether the focused place takes typed text (editor, inputs, dialogs).
    pub(crate) fn accepts_text(&self) -> bool {
        if self.desk.dialog.is_some() {
            return true;
        }
        match self.overlays.last() {
            Some(Overlay::Palette { .. } | Overlay::Prompt { .. } | Overlay::Picker { .. }) => {
                return true;
            }
            Some(Overlay::Packages) => return self.desk.packages.typing(),
            Some(Overlay::Rtos) => return self.rtos_typing(),
            Some(_) => return false,
            None => {}
        }
        match &self.ws.active().content {
            Content::Editor(_) | Content::Serial(_) => true,
            Content::Output(o) => o.accepts_input,
            Content::Manager(m) => m.typing || m.form.is_some(),
            _ => false,
        }
    }

    pub(crate) fn handle_key(&mut self, mut k: KeyEvent) {
        if !crate::keybindings::is_press(&k) {
            return;
        }
        if cfg!(target_os = "macos") && self.config.macos_option_symbols {
            crate::keybindings::option_as_alt(&mut k, self.accepts_text());
        }
        // Esc, then a digit: a universal Alt+digit for terminals that send neither.
        let plain = k.modifiers.difference(KeyModifiers::SHIFT).is_empty();
        if let Some(at) = self.desk.esc_prefix.take()
            && plain
            && matches!(k.code, KeyCode::Char('1'..='9'))
            && at.elapsed() <= std::time::Duration::from_millis(1000)
            && !self.accepts_text()
        {
            k.modifiers = KeyModifiers::ALT;
        }
        if k.code == KeyCode::Esc && plain {
            self.desk.esc_prefix = Some(Instant::now());
        }
        if self.desk.dialog.is_some() {
            if has_control(&k) && matches!(k.code, KeyCode::Char('1'..='9')) {
                self.desk.dialog = None;
            } else {
                if k.code == KeyCode::Esc {
                    self.desk.last_escape = Some(Instant::now())
                }
                self.dialog_key(&k);
                return;
            }
        }
        if self.section_key(&k) {
            return;
        }
        if cfg!(target_os = "macos") && has_alt(&k) {
            use ratatui::crossterm::event::KeyModifiers as M;
            match k.code {
                KeyCode::Char('n' | 'w' | 'o' | ',') => k.modifiers = M::CONTROL,
                KeyCode::F(1 | 4 | 8) => k.modifiers = M::NONE,
                _ => {}
            }
        }
        if self.overlays.is_empty() && has_control(&k) && k.code == KeyCode::Char('p') {
            self.dispatch(Action::CommandPalette);
            return;
        }
        if k.code == KeyCode::Esc && k.kind == ratatui::crossterm::event::KeyEventKind::Press {
            let now = std::time::Instant::now();
            if self.desk.last_escape.replace(now).is_some_and(|last| {
                now.duration_since(last) <= std::time::Duration::from_millis(400)
            }) && self.job.is_none()
            {
                self.desk.last_escape = None;
                self.overlays.clear();
                self.pending_board_picker = None;
                if let Some(id) = self.desk.escape_from.take()
                    && let Some(i) = self
                        .ws
                        .windows()
                        .iter()
                        .position(|w| w.id == id && !w.content.is_dirty())
                    && i > 0
                {
                    self.close_window_at(i, false);
                }
                self.desk.bridge.disconnect();
                self.workspace_tab(1);
                return;
            }
            self.desk.escape_from = self.overlays.is_empty().then(|| self.ws.active().id);
        } else {
            self.desk.last_escape = None;
        }
        if matches!(
            self.overlays.last(),
            Some(Overlay::Prefs { .. } | Overlay::Packages | Overlay::Rtos)
        ) && (has_control(&k) || crate::input::has_command(&k) || crate::input::has_alt(&k))
            && let KeyCode::Char(n @ '1'..='9') = k.code
        {
            self.workspace_tab(n as u8 - b'0');
            return;
        }
        if self.overlays.is_empty()
            && let Content::Manager(m) = &mut self.ws.active_mut().content
        {
            if k.code == KeyCode::Esc
                && self
                    .job
                    .as_ref()
                    .is_some_and(|j| matches!(j.window, WindowKey::Manager(_)))
            {
                self.cancel_job();
                return;
            }
            if k.code == KeyCode::Esc && m.searching && m.form.is_none() {
                m.exit_search();
                return;
            }
            if k.code == KeyCode::Esc && (m.form.take().is_some() || std::mem::take(&mut m.typing))
            {
                return;
            }
            if k.code != KeyCode::Esc
                && !has_control(&k)
                && !has_alt(&k)
                && !matches!(k.code, KeyCode::F(_))
            {
                self.manager_key(&k);
                return;
            }
        }
        if self.tab_shortcut(&k) {
            return;
        }
        // 1. overlays are modal
        if let Some(ov) = self.overlays.pop() {
            let depth = self.overlays.len();
            if let Some(keep) = self.overlay_key(ov, &k) {
                self.overlays.insert(depth, keep);
            }
            return;
        }
        if k.code == KeyCode::Esc {
            if self.pending_board_picker.take().is_some() {
                self.set_status("Board selection cancelled", false);
                return;
            }
            if self.diags.toast_expanded {
                self.diags.toast_expanded = false;
                return;
            }
            if self.diags.drawer_open && self.diags.drawer_focused {
                self.drawer_key(&k);
                return;
            }
            let history = self.ws.has_history();
            match &mut self.ws.active_mut().content {
                Content::Home if !history || self.cli_update.is_some() => {
                    self.cli_banner_key(k.code);
                }
                Content::Editor(e) if e.find.is_some() => e.find = None,
                Content::Manager(m) if !m.query.text.is_empty() || !m.last_query.is_empty() => {
                    m.query.set("");
                    m.last_query.clear();
                    m.show_installed();
                }
                Content::Memory(m) if !m.filter.text.is_empty() => {
                    m.filter.set("");
                    m.sel = 0;
                }
                Content::Serial(v) if !v.input.text.is_empty() => v.input.set(""),
                Content::Output(o) if !o.input.text.is_empty() => o.input.set(""),
                _ => {
                    self.banner_armed = false;
                    self.diags.banner_dismissed = true;
                    self.diags.toast_until = None;
                    self.ws.back(&mut self.overlays, &mut self.desk.prefs);
                }
            }
            return;
        }
        if (crate::input::has_command(&k) || has_control(&k))
            && matches!(
                self.ws.active().content,
                Content::Editor(_) | Content::Output(_)
            )
            && (k.code == KeyCode::Char('4')
                && !self
                    .ws
                    .windows()
                    .get(3)
                    .is_some_and(|w| matches!(w.content, Content::Editor(_)))
                || has_shift(&k) && matches!(k.code, KeyCode::Char('l' | 'L')))
            && (self.host_plot.is_some()
                || self
                    .ws
                    .index_of(&WindowKey::Plot(crate::views::serial::HOST.into()))
                    .is_some()
                || self.selected_port.is_some()
                || !self.ports.is_empty())
        {
            self.open_serial(true);
            return;
        }
        // 2. right after a failed build, Enter jumps and Esc dismisses
        if self.banner_armed {
            self.banner_armed = false;
            match k.code {
                KeyCode::Enter if self.diags.current().is_some() => {
                    self.jump_to_current_diag();
                    return;
                }
                KeyCode::Esc => {
                    self.diags.banner_dismissed = true;
                    self.diags.toast_until = None;
                    return;
                }
                _ => {}
            }
        }
        if k.code == KeyCode::F(7) && !self.diags.all().is_empty() {
            self.diags.toast_expanded = !self.diags.toast_expanded;
            if self.diags.toast_expanded {
                self.diags.toast_until = Some(Instant::now());
            }
            return;
        }
        if k.code == KeyCode::Esc && self.diags.toast_expanded {
            self.diags.toast_expanded = false;
            self.diags.toast_until = None;
            return;
        }
        // 3. focused problems drawer
        if self.diags.drawer_open && self.diags.drawer_focused && self.drawer_key(&k) {
            return;
        }
        // Debugger keys (F5/F9/F10/F11 and Shift variants) while debugging.
        if self.overlays.is_empty() && self.debug_key(&k) {
            return;
        }
        if self.studio_key(&k) {
            return;
        }
        // Opt/Alt+B (baud) and Opt/Alt+M (plot mode) win over the global
        // Boards Manager / Serial Monitor chords inside the Monitor and Plotter.
        if matches!(
            self.ws.active().content,
            Content::Serial(_) | Content::Plot(_)
        ) && self.serial_option_key(&k)
        {
            return;
        }
        // 4. global keymap
        if let Some(ch) = to_chord(&k)
            && let Some(action) = self.keymap.lookup(ch)
        {
            self.dispatch(action);
            return;
        }
        // 5. window-specific keys
        match &self.ws.active().content {
            Content::Home => self.home_key(&k),
            Content::Editor(_) => self.editor_key(&k),
            Content::Output(_) => self.output_key(&k),
            Content::Doctor(_) => self.doctor_key(&k),
            Content::Manager(_) => self.manager_key(&k),
            Content::Serial(_) => self.serial_key(&k),
            Content::Plot(_) => self.plot_key(&k),
            Content::Memory(_) => self.memory_key(&k),
        }
    }

    /// Quit and the shortcuts that go somewhere else, on the tabs drawn as
    /// overlays (Libs & Pkgs, RTOS, Preferences). They are places, not
    /// dialogs, so they must not swallow these keys. Editing shortcuts stay
    /// out: the file they would change is not on screen.
    fn tab_shortcut(&mut self, k: &KeyEvent) -> bool {
        use Action::*;
        if !matches!(
            self.overlays.last(),
            Some(Overlay::Prefs { .. } | Overlay::Packages | Overlay::Rtos)
        ) {
            return false;
        }
        let Some(action) = to_chord(k).and_then(|c| self.keymap.lookup(c)) else {
            return false;
        };
        if action == Quit {
            self.dispatch(Quit);
            return true;
        }
        if !matches!(
            action,
            CommandPalette
                | NewSketch
                | NewProject
                | OpenExample
                | Open
                | Preferences
                | RtosManager
                | CppToolchain
                | SerialMonitor
                | SerialPlotter
                | LibraryManager
                | BoardsManager
                | SelectBoardPort
                | KeyHelp
                | Doctor
        ) {
            return false;
        }
        let id = self.ws.active().id;
        let previous = std::mem::take(&mut self.overlays);
        self.dispatch(action);
        // Nothing opened (no serial port, say): stay on this tab.
        if self.overlays.is_empty() && self.ws.active().id == id && self.desk.dialog.is_none() {
            self.overlays = previous;
        }
        true
    }

    fn drawer_key(&mut self, k: &KeyEvent) -> bool {
        let n = self.diags.drawer_items().len();
        match k.code {
            KeyCode::Esc => {
                self.diags.drawer_open = false;
                self.diags.drawer_focused = false;
            }
            KeyCode::Up => self.diags.drawer_sel = self.diags.drawer_sel.saturating_sub(1),
            KeyCode::Down => {
                self.diags.drawer_sel = (self.diags.drawer_sel + 1).min(n.saturating_sub(1))
            }
            KeyCode::Enter => {
                let items = self.diags.drawer_items();
                if let Some(&i) = items.get(self.diags.drawer_sel) {
                    self.diags.cursor = i;
                    self.diags.drawer_focused = false;
                    self.jump_to_current_diag();
                }
            }
            KeyCode::Backspace => {
                self.diags.drawer_filter.pop();
                self.diags.drawer_sel = 0;
            }
            _ => {
                if let Some(c) = typed_char(k) {
                    self.diags.drawer_filter.push(c);
                    self.diags.drawer_sel = 0;
                } else {
                    return false;
                }
            }
        }
        true
    }

    fn home_key(&mut self, k: &KeyEvent) {
        if self.cli_banner_key(k.code) {
            return;
        }
        let items = self.home_items();
        let n = items.len();
        match k.code {
            KeyCode::Tab => self.home_sel = (self.home_sel + 1) % n,
            KeyCode::BackTab => self.home_sel = (self.home_sel + n - 1) % n,
            KeyCode::Left | KeyCode::Char('h') => {
                self.home_sel = home::navigate(&items, self.home_sel, &mut self.tool_column, 0)
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.home_sel = home::navigate(&items, self.home_sel, &mut self.tool_column, 1)
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.home_sel = home::navigate(&items, self.home_sel, &mut self.tool_column, 2)
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.home_sel = home::navigate(&items, self.home_sel, &mut self.tool_column, 3)
            }
            KeyCode::Home => self.home_sel = 0,
            KeyCode::End => self.home_sel = n.saturating_sub(1),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(it) = items.get(self.home_sel) {
                    match it.action.clone() {
                        HomeAction::Act(a) => self.dispatch(a),
                        HomeAction::Recent(p) => self.open_path(PathBuf::from(p)),
                    }
                }
            }
            KeyCode::Char('q') => self.dispatch(Action::Quit),
            _ => {}
        }
    }

    pub fn home_items(&self) -> Vec<home::HomeItem> {
        let recent: Vec<(String, String)> = self
            .config
            .recent_projects
            .iter()
            .map(|p| {
                let path = std::path::Path::new(p);
                let badge = if path.join("lowlvl.toml").is_file() {
                    "lowlvl.toml"
                } else if path.join("platformio.ini").is_file() {
                    "PlatformIO"
                } else if path.extension().is_some_and(|e| e == "ino")
                    || path.file_name().is_some_and(|n| {
                        path.join(format!("{}.ino", n.to_string_lossy())).is_file()
                    })
                {
                    "Arduino"
                } else {
                    "C/C++"
                };
                (p.clone(), badge.to_string())
            })
            .collect();
        let mut recent = recent;
        recent.retain(|(_, label)| match self.desk.filter {
            1 => label == "Arduino",
            2 => label == "C/C++",
            _ => true,
        });
        home::items(&recent)
    }

    fn editor_key(&mut self, k: &KeyEvent) {
        let id = self.ws.active().id;
        let ctrl = has_control(k);
        let alt = has_alt(k);
        let shift = has_shift(k);
        let mut changed = false;
        let mut status: Option<String> = None;
        let mut copied: Option<String> = None;
        let clip_text = self.clipboard.clone();
        let Some(e) = self.active_editor() else {
            return;
        };

        if let Some((replace_mode, field)) = e.find.as_ref().map(|f| (f.replace_mode, f.field)) {
            let field_is_replace = replace_mode && field == 1;
            match k.code {
                KeyCode::Esc => e.find = None,
                KeyCode::Tab | KeyCode::BackTab if replace_mode => {
                    if let Some(f) = e.find.as_mut() {
                        f.field ^= 1;
                    }
                }
                KeyCode::Char('c') if alt => {
                    if let Some(f) = e.find.as_mut() {
                        f.case_sensitive = !f.case_sensitive;
                    }
                }
                KeyCode::Char('a') if alt && replace_mode => {
                    let n = e.replace_all();
                    changed = n > 0;
                    status = Some(format!("replaced {n} occurrence(s)"));
                }
                KeyCode::Enter if field_is_replace => {
                    let before = e.version;
                    e.replace_current();
                    changed = e.version != before;
                }
                KeyCode::Enter => {
                    e.find_next(!shift);
                }
                KeyCode::Backspace => {
                    if let Some(f) = e.find.as_mut() {
                        if field_is_replace {
                            f.replacement.pop();
                        } else {
                            f.query.pop();
                        }
                    }
                }
                _ => {
                    if let Some(c) = typed_char(k) {
                        if field_is_replace {
                            if let Some(f) = e.find.as_mut() {
                                f.replacement.push(c);
                            }
                        } else {
                            if let Some(f) = e.find.as_mut() {
                                f.query.push(c);
                            }
                            // incremental: search again from the current match start
                            if let Some((s0, _)) = e.selection() {
                                let line = e.rope().char_to_line(s0);
                                let col = s0 - e.rope().line_to_char(line);
                                e.set_cursor_line_col(line, col);
                            }
                            e.find_next(true);
                        }
                    }
                }
            }
        } else {
            match k.code {
                KeyCode::Char('a') if ctrl => e.select_all(),
                KeyCode::Char('c') if ctrl => {
                    copied = e.selected_text();
                    if copied.is_none() {
                        let l = e.cursor_line_col().0;
                        copied = Some(format!("{}\n", e.line(l)));
                    }
                }
                KeyCode::Char('x') if ctrl => {
                    copied = e.cut();
                    changed = copied.is_some();
                }
                KeyCode::Char('v') if ctrl => {
                    if !clip_text.is_empty() {
                        e.insert_text(&clip_text);
                        changed = true;
                    }
                }
                KeyCode::Enter => {
                    e.newline();
                    changed = true;
                }
                KeyCode::Backspace => {
                    e.backspace();
                    changed = true;
                }
                KeyCode::Delete => {
                    e.delete();
                    changed = true;
                }
                KeyCode::Tab => {
                    e.tab();
                    changed = true;
                }
                KeyCode::BackTab => {
                    e.backtab();
                    changed = true;
                }
                KeyCode::Left => e.move_left(shift, ctrl || alt),
                KeyCode::Right => e.move_right(shift, ctrl || alt),
                KeyCode::Up => e.move_vertical(-1, shift),
                KeyCode::Down => e.move_vertical(1, shift),
                KeyCode::PageUp => e.page(false, shift),
                KeyCode::PageDown => e.page(true, shift),
                KeyCode::Home => e.home(shift, ctrl),
                KeyCode::End => e.end(shift, ctrl),
                KeyCode::Esc => e.clear_selection(),
                _ => {
                    if let Some(c) = typed_char(k) {
                        e.insert_char(c);
                        changed = true;
                    }
                }
            }
            if e.read_only && changed {
                status = Some("read-only: file contains invalid UTF-8".into());
                changed = false;
            }
        }
        if let Some(c) = copied {
            crate::copied(&c);
            self.clipboard = c;
        }
        if let Some(s) = status {
            self.set_status(s, false);
        }
        if changed {
            self.lsp_changed(id);
        }
    }

    fn output_key(&mut self, k: &KeyEvent) {
        let job_stdin = self.job.as_ref().and_then(|j| j.stdin.clone());
        let mut send: Option<String> = None;
        let Content::Output(o) = &mut self.ws.active_mut().content else {
            return;
        };
        match k.code {
            KeyCode::Enter | KeyCode::Esc if !o.busy && o.job.is_some() => {
                self.dispatch(Action::CloseWindow)
            }
            KeyCode::Up => o.scroll(1),
            KeyCode::Down => o.scroll(-1),
            KeyCode::PageUp => o.scroll(o.page()),
            KeyCode::PageDown => o.scroll(-o.page()),
            KeyCode::End => o.scroll_back = 0,
            KeyCode::Home => o.scroll(isize::MAX / 4),
            _ if o.accepts_input && o.input.handle(k) == InputResult::Submit => {
                let line = std::mem::take(&mut o.input.text);
                o.input.set("");
                o.push(format!("› {line}"), crate::views::output::LineKind::Info);
                send = Some(line);
            }
            _ => {}
        }
        if let (Some(line), Some(tx)) = (send, job_stdin) {
            let _ = tx.send(format!("{line}\n").into_bytes());
        }
    }

    fn doctor_key(&mut self, k: &KeyEvent) {
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => {
                if let Content::Doctor(view) = &mut self.ws.active_mut().content {
                    view.select(-1);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Content::Doctor(view) = &mut self.ws.active_mut().content {
                    view.select(1);
                }
            }
            KeyCode::Enter => self.doctor_install_selected(),
            KeyCode::Char('d' | 'D') | KeyCode::Delete => self.doctor_uninstall_selected(),
            _ => {}
        }
    }

    // ---- rendering -------------------------------------------------------

    pub fn render(&mut self, f: &mut Frame) {
        crate::hover::begin();
        if let Some(w) = &self.desk.standalone
            && let Content::Plot(v) = &mut self.ws.active_mut().content
        {
            self.screen = f.area();
            let connected = self
                .desk
                .peer
                .as_ref()
                .map_or_else(|| self.serial.contains_key(&v.port), |peer| peer.connected);
            let advanced = self.config.plotter_mode == lowlvl_core::config::PlotMode::Advanced;
            let area = v.link_header(f, f.area(), &self.pal, connected, advanced);
            if advanced {
                v.advanced(f, area, &self.pal, &self.config.studio);
            } else {
                v.render(f, area, &self.pal, connected);
            }
            if let Some((text, _, _)) = &self.status
                && text.contains(".csv")
            {
                f.render_widget(
                    ratatui::widgets::Paragraph::new(text.as_str()),
                    Rect::new(0, f.area().bottom().saturating_sub(1), f.area().width, 1),
                );
            }
            if !connected && self.desk.peer.is_none() {
                f.render_widget(
                    ratatui::widgets::Paragraph::new(if w.paused {
                        "Paused during upload..."
                    } else {
                        self.status
                            .as_ref()
                            .map_or("Waiting for serial port…", |s| s.0.as_str())
                    })
                    .style(self.pal.fg(Slot::UiAccent)),
                    Rect::new(0, 0, f.area().width, 1),
                );
            }
        } else {
            self.render_content(f);
        }
        self.draw_dialog(f);
        self.draw_choice(f);
        // Clear widgets reset terminal colors. Restore the active surface behind them.
        let bg = crate::style::rgb(self.pal.bg_color(Slot::UiBg), (12, 14, 20));
        for cell in &mut f.buffer_mut().content {
            cell.bg = if cell.bg == ratatui::style::Color::Reset {
                bg
            } else {
                crate::style::rgb(cell.bg, (12, 14, 20))
            };
            cell.fg = crate::style::rgb(cell.fg, (226, 232, 240));
        }
        self.settle_hover(f);
    }

    /// Resolve the frame's clickable areas, then tint whatever the pointer is on.
    fn settle_hover(&mut self, f: &mut Frame) {
        let mut map = crate::hover::finish();
        if matches!(
            self.overlays.last(),
            Some(Overlay::Packages | Overlay::Rtos | Overlay::Prefs { .. })
        ) && self.desk.dialog.is_none()
            && self.desk.choice.is_none()
        {
            map.pinned = Some(Rect::new(0, 0, f.area().width, 1));
        }
        // The workspace's own click areas (tabs, Home cards and rows, tools),
        // drawn before any popup.
        let workspace: Vec<_> = (self.desk.tabs.iter().map(|t| t.0))
            .chain(self.desk.home.iter().map(|h| h.0))
            .chain(self.desk.modules.iter().map(|m| m.0))
            .chain([self.desk.filter_hit])
            .filter(|r| r.area() > 0)
            .map(|rect| crate::hover::Hit {
                rect,
                kind: crate::hover::Kind::Button,
                layer: 0,
            })
            .collect();
        map.hits.splice(0..0, workspace);
        map.settle(f.buffer_mut());
        self.desk.hovered = self.desk.hover_pos.and_then(|(x, y)| map.at(x, y));
        self.desk.hover = map;
        if let Some(hit) = self.desk.hovered {
            let tone = |slot, default| match crate::style::rgb(self.pal.bg_color(slot), default) {
                ratatui::style::Color::Rgb(r, g, b) => (r, g, b),
                _ => default,
            };
            crate::hover::paint(
                f.buffer_mut(),
                hit,
                tone(Slot::UiAccent, (122, 162, 247)),
                tone(Slot::UiFg, (226, 232, 240)),
            );
        }
    }

    /// A bare mouse move: redraw only if the hovered control changed, so
    /// moving across empty space or within one button costs no frame.
    pub fn hover_move(&mut self, pos: Option<(u16, u16)>) {
        self.desk.hover_pos = pos;
        let now = pos.and_then(|(x, y)| self.desk.hover.at(x, y));
        if now != self.desk.hovered {
            self.desk.hovered = now;
            self.dirty = true;
        }
    }

    fn render_content(&mut self, f: &mut Frame) {
        let area = f.area();
        self.screen = area;
        let base = self.pal.base();
        f.render_widget(Paragraph::new("").style(base), area);
        if area.height < 4 || area.width < 20 {
            f.render_widget(Paragraph::new("terminal too small").style(base), area);
            return;
        }
        if let Some(Overlay::Creator(st)) = self.overlays.last() {
            overlays::render_creator(
                f,
                Rect::new(0, 1, area.width, area.height - 2),
                &self.pal,
                st,
            );
            self.desk.tabs.clear();
            self.render_tabs(f, Rect::new(0, 0, area.width, 1));
            self.render_status(f, Rect::new(0, area.height - 1, area.width, 1));
            return;
        }

        let banner = self.diags.banner_visible(self.styles());
        let drawer = self.diags.drawer_open;
        let drawer_h = if drawer {
            (area.height / 3).clamp(4, 12)
        } else {
            0
        };
        let banner_h = u16::from(banner);
        let main = Rect {
            y: area.y + 1,
            height: area.height.saturating_sub(2 + drawer_h + banner_h),
            ..area
        };

        self.desk.begin(main);
        self.render_tabs(f, Rect { height: 1, ..area });
        self.render_main(f, main);
        if drawer {
            diag::render_drawer(
                &self.diags,
                f,
                Rect {
                    y: main.y + main.height,
                    height: drawer_h,
                    ..area
                },
                &self.pal,
            );
        }
        if banner {
            diag::render_banner(
                &self.diags,
                f,
                Rect {
                    y: main.y + main.height + drawer_h,
                    height: 1,
                    ..area
                },
                &self.pal,
            );
        }
        self.render_status(
            f,
            Rect {
                y: area.y + area.height - 1,
                height: 1,
                ..area
            },
        );
        if self.styles().contains(&DiagnosticStyle::Toast) {
            diag::render_toast(&self.diags, f, area, &self.pal);
        }
        self.render_overlay(f, area);
        if matches!(
            self.overlays.last(),
            Some(Overlay::Packages | Overlay::Rtos | Overlay::Prefs { .. })
        ) {
            self.desk.tabs.clear();
            self.render_tabs(f, Rect::new(0, 0, area.width, 1));
            self.render_status(f, Rect::new(0, area.height - 1, area.width, 1));
        }
    }

    fn render_tabs(&mut self, f: &mut Frame, area: Rect) {
        let mut spans = Vec::new();
        let active = self.tab_number();
        let narrow = area.width < 125;
        for (i, (name, short)) in TABS.iter().enumerate() {
            if i >= 6 && !self.unlocked(i - 6) {
                continue;
            }
            let n = i + 1;
            // A narrow bar still names the open window.
            let text = if narrow && active == n as u8 && area.width >= 60 {
                format!("[{n}: {short}] ")
            } else if narrow {
                format!("[{n}] ")
            } else {
                format!("[{n}: {name}] ")
            };
            let x = spans.iter().map(Span::width).sum::<usize>() as u16;
            self.desk
                .tabs
                .push((Rect::new(x, 0, text.len() as u16, 1), n));
            let style = if active == n as u8 {
                self.pal.selected(self.pal.fg(Slot::UiAccent))
            } else if (n == 3 && !self.board_present()) || (n == 4 && !self.plot_available()) {
                crate::noboard::unavailable(&self.pal)
            } else {
                self.pal.fg(Slot::UiTabInactiveFg)
            };
            spans.push(Span::styled(text, style));
        }
        let hint = crate::keybindings::TABS;
        let room =
            (area.width as usize).saturating_sub(spans.iter().map(Span::width).sum::<usize>());
        let meter = self
            .reading
            .spans(self.config.telemetry_style, room, &self.pal);
        let width = meter.iter().map(Span::width).sum::<usize>();
        self.meter_start = area.right() - width as u16;
        let hint = if hint.len() + width < room { hint } else { "" };
        spans.push(Span::styled(
            format!("{}{hint}", " ".repeat(room - width - hint.len())),
            self.pal.fg(Slot::UiMuted),
        ));
        spans.extend(meter);
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(self.pal.bg(Slot::UiBgAlt)),
            area,
        );
    }

    fn render_main(&mut self, f: &mut Frame, area: Rect) {
        let focused = !self.diags.drawer_focused && self.overlays.is_empty();
        self.cursor_screen = None;
        let inline = self.styles().contains(&DiagnosticStyle::Inline);
        let spinner = self.spinner();
        let idx = self.ws.active_index();
        let path = self.ws.windows()[idx].content_path();
        let diags = path
            .as_ref()
            .map(|p| self.diags.for_file(p))
            .unwrap_or_default();
        let bps = self.bp_lines(path.as_deref());
        let exec_line = self
            .desk
            .debug
            .as_ref()
            .and_then(|d| d.location.clone())
            .and_then(|(f, l)| {
                (path.as_deref() == Some(f.as_path())).then(|| (l as usize).saturating_sub(1))
            });
        let home_items =
            matches!(self.ws.windows()[idx].content, Content::Home).then(|| self.home_items());
        let status = home_items.as_ref().map(|_| self.home_status());
        let pal = self.pal.clone();
        let plot_connected = match &self.ws.windows()[idx].content {
            Content::Plot(p) if p.port == crate::views::serial::HOST => {
                self.job.as_ref().is_some_and(|j| j.stdin.is_some())
            }
            Content::Plot(p) => self.serial.contains_key(&p.port),
            _ => false,
        };
        let area = if matches!(self.ws.active().content, Content::Editor(_)) {
            self.render_studio(f, area)
        } else {
            area
        };
        match &mut self.ws.windows_mut()[idx].content {
            Content::Home => {
                if let (Some(items), Some(st)) = (home_items, status) {
                    self.home_sel = self.home_sel.min(items.len().saturating_sub(1));
                    self.desk.home =
                        home::render(f, area, &pal, &items, self.home_sel, &self.keymap, &st);
                }
            }
            Content::Editor(e) => {
                let opts = ViewOpts {
                    syntax: self.config.studio.syntax,
                    diags: &diags,
                    gutter_icons: inline,
                    inline_text: inline,
                    focused,
                    breakpoints: bps.as_deref(),
                    exec_line,
                };
                edview::render(e, f, area, &pal, &opts);
                let (l, c) = e.cursor_line_col();
                let digits = e.len_lines().to_string().len().max(3) as u16;
                let gutter = opts.icon_width() + digits + 1;
                let x = area.x
                    + gutter
                    + edview::display_col(&e.line(l), c, e.tab_width.max(1))
                        .saturating_sub(e.scroll_left) as u16;
                let y = area.y + l.saturating_sub(e.scroll_top) as u16;
                self.cursor_screen = Some((x, y));
            }
            Content::Output(o) => o.render(f, area, &pal, focused, spinner),
            Content::Doctor(view) => view.render(f, area, &pal),
            Content::Manager(m) => m.render(f, area, &pal, focused, spinner),
            Content::Serial(v) => v.render(f, area, &pal, focused),
            Content::Plot(p) => {
                let advanced = self.config.plotter_mode == lowlvl_core::config::PlotMode::Advanced;
                let area = p.link_header(f, area, &pal, plot_connected, advanced);
                if advanced {
                    if p.data.capacity != self.config.studio.samples.clamp(16, 4096) {
                        p.data
                            .set_capacity(self.config.studio.samples.clamp(16, 4096));
                    }
                    if p.scope.preset != self.config.studio.trigger {
                        p.scope.preset.clone_from(&self.config.studio.trigger);
                        p.scope.trigger.clone_from(&p.scope.preset);
                    }
                    p.advanced(f, area, &pal, &self.config.studio);
                } else {
                    p.scope.preset.clear();
                    p.scope.trigger = "Auto".into();
                    p.render(f, area, &pal, plot_connected);
                }
            }
            Content::Memory(m) => m.render(f, area, &pal, focused),
        }
    }

    /// The robot's face and line: the single most useful thing to say now.
    fn robot_says(&self) -> (home::Mood, String) {
        use lowlvl_core::diag::Severity;
        let errors = self.diags.count(Severity::Error);
        if errors > 0 {
            let key = self
                .keymap
                .best_chord(Action::NextDiagnostic, !self.enhanced_keys)
                .map(|c| c.to_string())
                .unwrap_or_else(|| "F8".into());
            let s = if errors == 1 { "" } else { "s" };
            return (
                home::Mood::Oops,
                format!("{errors} error{s} to fix - {key} jumps to the first one."),
            );
        }
        if self.job.is_some() {
            return (
                home::Mood::Busy,
                "Working on it... output is in its window.".into(),
            );
        }
        if let Some(p) = self.connected_board() {
            let board = self.board_name(p);
            let port = p.name.rsplit(['/', '\\']).next().unwrap_or(&p.name);
            return (
                home::Mood::Happy,
                format!("{board} on {port} - ready to build & flash!"),
            );
        }
        if self
            .toolchains
            .as_ref()
            .is_some_and(|t| t.get("arduino-cli").is_none())
        {
            return (
                home::Mood::Idle,
                "arduino-cli is missing - Environment Doctor shows the fix.".into(),
            );
        }
        (
            home::Mood::Idle,
            "Plug in a board, or open a sketch to get started.".into(),
        )
    }

    pub fn home_status(&self) -> HomeStatus {
        let mut lines = Vec::new();
        match &self.toolchains {
            None => lines.push((
                format!("detecting toolchains {}", self.spinner()),
                Health::Info,
            )),
            Some(tc) => {
                let v = |id: &str| {
                    tc.get(id)
                        .map(|t| t.version.clone().unwrap_or_else(|| "found".into()))
                };
                match v("arduino-cli") {
                    Some(ver) => {
                        lines.push((format!("arduino-cli {}", short_version(&ver)), Health::Ok))
                    }
                    None => lines.push((
                        "arduino-cli not found — run Environment Doctor".into(),
                        Health::Warn,
                    )),
                }
                let host: Vec<&str> = ["clang", "gcc", "zig"]
                    .into_iter()
                    .filter(|t| tc.get(t).is_some())
                    .collect();
                lines.push(if host.is_empty() {
                    ("no host C/C++ compiler".into(), Health::Warn)
                } else {
                    (format!("host C/C++: {}", host.join(", ")), Health::Ok)
                });
                lines.push(match tc.get("clangd") {
                    Some(_) => (
                        format!(
                            "clangd: {}",
                            if self.lsp.as_ref().is_some_and(|l| l.ready) {
                                "running"
                            } else {
                                "available"
                            }
                        ),
                        Health::Ok,
                    ),
                    None => (
                        "clangd not found (live diagnostics off)".into(),
                        Health::Warn,
                    ),
                });
                // board toolchains arrive with board cores: none yet is normal
                lines.push(if tc.embedded.is_empty() {
                    (
                        "embedded toolchains: none yet (installed with board cores)".into(),
                        Health::Info,
                    )
                } else {
                    (
                        format!("embedded toolchains: {}", tc.embedded.len()),
                        Health::Ok,
                    )
                });
            }
        }
        if self.ports.is_empty() {
            lines.push(("no boards connected".into(), Health::Info));
        } else {
            for p in self.ports.iter().take(4) {
                lines.push((clip(&p.describe(), 48), Health::Ok));
            }
        }
        if let Some(p) = &self.project {
            lines.push((format!("project: {} ({:?})", p.name, p.kind), Health::Ok));
        }
        let u = &self.config.updates;
        lines.push((
            match (
                self.offline,
                u.auto_check_updates,
                u.auto_check_board_updates,
            ) {
                (true, _, _) => "update checks: off (--offline)".into(),
                (_, true, true) => "update checks: lowlvl-cli + boards".into(),
                (_, true, false) => "update checks: lowlvl-cli".into(),
                (_, false, true) => "update checks: boards".into(),
                _ => "update checks: off".into(),
            },
            Health::Info,
        ));
        if let Some(info) = self.connected_board() {
            let port = &info.name;
            let board = self.board_name(info);
            lines.push((format!("Board: {board}"), Health::Ok));
            if info.is_sim() {
                lines.push((format!("Port: {port} (Virtual USB)"), Health::Ok));
                lines.push(("Status: ● Connected to lowlvl-sim".into(), Health::Ok));
            } else {
                lines.push((
                    format!("Port: {port} @ {}", self.config.serial.default_baud),
                    Health::Ok,
                ));
            }
        }
        let (mood, speech) = self.robot_says();
        let update = self.board_status();
        let manifest = match self.project.as_ref() {
            Some(project) if project.manifest.is_some() => "lowlvl.toml loaded",
            Some(_) => "lowlvl.toml missing",
            None => "no project manifest",
        };
        let banner_short = self
            .cli_update_banner()
            .and(self.cli_update.as_ref())
            .map(|rel| {
                format!(
                    "⬆ lowlvl-cli v{} — [U] Update  [S] Skip  [Esc] Later",
                    rel.version
                )
            });
        HomeStatus {
            banner: self.cli_update_banner(),
            banner_short,
            lines,
            enhanced_keys: self.enhanced_keys,
            version: env!("CARGO_PKG_VERSION").into(),
            mood,
            speech,
            update,
            manifest: manifest.into(),
            serial_ready: self.board_present(),
            plot_ready: self.plot_available(),
        }
    }

    fn render_status(&self, f: &mut Frame, area: Rect) {
        let bar = self
            .pal
            .bg(Slot::UiStatusBg)
            .patch(self.pal.fg(Slot::UiStatusFg));
        let mut left = format!(
            " lowlvl-cli v{} │ {}",
            env!("CARGO_PKG_VERSION"),
            self.connected_board()
                .map(|p| self.board_name(p))
                .unwrap_or("No board")
        );
        let board_width = display_width(&left);
        if let Some(p) = &self.project
            && let Some((name, env)) = p.env(self.env_name.as_deref())
        {
            left.push_str(&format!(" │ {name}"));
            if let Some(fqbn) = self
                .connected_board()
                .and_then(|p| self.board_target(&p.name))
                .or(env.fqbn)
            {
                left.push_str(&format!(" │ {fqbn}"));
            }
        }
        let active_serial = match &self.ws.active().content {
            Content::Serial(serial) => Some((serial.port.as_str(), Some(serial.baud))),
            Content::Plot(plot) => Some((plot.port.as_str(), None)),
            _ => None,
        };
        let port = self
            .selected_port
            .as_deref()
            .or_else(|| active_serial.map(|(port, _)| port));
        if let Some(port) = port {
            left.push_str(&format!(" │ {port}"));
            let baud = active_serial
                .filter(|(active_port, _)| *active_port == port)
                .and_then(|(_, baud)| baud)
                .or_else(|| {
                    self.ws.windows().iter().find_map(|window| match &window.content {
                        Content::Serial(serial) if serial.port == port => Some(serial.baud),
                        _ => None,
                    })
                })
                .or_else(|| {
                    self.ws.windows().iter().any(
                        |window| matches!(&window.content, Content::Plot(plot) if plot.port == port),
                    ).then_some(self.config.serial.default_baud)
                });
            if let Some(baud) = baud {
                left.push_str(&format!(" @ {baud}"));
            }
        }
        if !self.serial.is_empty() {
            left.push_str(&format!(" │ ⇄ {}", self.serial.len()));
        }
        let errors = self.diags.count(lowlvl_core::diag::Severity::Error);
        let mut error_label = if errors == 0 {
            " │ ✔ 0 err".to_string()
        } else {
            format!(" │ ✖ {errors} err")
        };
        let mut right = String::new();
        if let Some(rel) = &self.cli_update {
            right.push_str(&format!("⬆ v{} │ ", rel.version));
        }
        if let Content::Editor(e) = &self.ws.active().content {
            let (l, c) = e.cursor_line_col();
            right.push_str(&format!("Ln {}, Col {} │ ", l + 1, c + 1));
        }
        let next_diagnostic = self
            .keymap
            .best_chord(Action::NextDiagnostic, !self.enhanced_keys)
            .map(|chord| chord.to_string())
            .unwrap_or_else(|| "F8".into());
        right.push_str(&format!(
            "! {} {next_diagnostic}",
            self.diags.count(lowlvl_core::diag::Severity::Warning)
        ));
        if let Some(l) = &self.lsp {
            right.push_str(if l.ready {
                " │ clangd ●"
            } else {
                " │ clangd ○"
            });
        }
        if self.job.is_some() {
            right.push_str(&format!(" │ {} busy", self.spinner()));
        }
        let m = crate::studio::mod_key();
        if area.width >= 120 {
            right = format!(
                "{m}+S Save • {m}+R Compile • {m}+U Upload • {m}+, Prefs • F1 • Esc: Back · 2×Esc: Close → Home"
            );
        }
        if area.width >= 85
            && let Some(hint) = self.section_hint()
        {
            right = format!("{hint} · Esc Back · 2×Esc Home");
        }
        right = crate::keybindings::labels(right);
        let w = area.width as usize;
        let (mid, mid_style) = match &self.status {
            Some((t, err, _)) => (
                format!("  {t}"),
                if *err {
                    bar.patch(self.pal.fg(Slot::DiagError))
                } else {
                    bar.patch(self.pal.fg(Slot::UiAccent))
                },
            ),
            None => (String::new(), bar),
        };
        let mut theme = format!(" │ {} ", self.pal.theme.name);
        if board_width + display_width(&theme) + display_width(&error_label) + 1 > w {
            theme.clear();
        }
        if board_width + display_width(&error_label) + 1 > w {
            error_label.clear();
        }
        if w < 100
            || display_width(&right)
                + display_width(&theme)
                + display_width(&error_label)
                + board_width
                + 1
                > w
        {
            right.clear();
        }
        let right_w = display_width(&right) + display_width(&theme) + display_width(&error_label);
        let left = clip(&left, w.saturating_sub(right_w + 1));
        let mid = clip(&mid, w.saturating_sub(display_width(&left) + right_w + 1));
        let pad = w.saturating_sub(display_width(&left) + display_width(&mid) + right_w);
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    left,
                    bar.patch(self.pal.fg(Slot::UiAccent))
                        .add_modifier(ratatui::style::Modifier::BOLD),
                ),
                Span::styled(
                    error_label,
                    bar.patch(self.pal.fg(if errors == 0 {
                        Slot::UiOk
                    } else {
                        Slot::DiagError
                    })),
                ),
                Span::styled(mid, mid_style),
                Span::styled(" ".repeat(pad), bar),
                Span::styled(right, bar),
                Span::styled(theme, bar.patch(self.pal.fg(Slot::UiAccent2))),
            ])),
            area,
        );
    }

    fn render_overlay(&mut self, f: &mut Frame, area: Rect) {
        let n = self.overlays.len();
        if matches!(self.overlays.last(), Some(Overlay::Storage)) {
            self.render_storage(f, area);
            return;
        }
        // The Packages screen stays visible under its [Y]/[N] install prompt.
        if matches!(self.overlays.last(), Some(Overlay::Packages))
            || (n >= 2
                && matches!(self.overlays[n - 1], Overlay::Install { .. })
                && matches!(self.overlays[n - 2], Overlay::Packages))
        {
            self.render_packages(f, area);
        }
        // The RTOS Manager stays visible under its prompts and info boxes.
        if matches!(self.overlays.last(), Some(Overlay::Rtos))
            || (n >= 2
                && matches!(
                    self.overlays[n - 1],
                    Overlay::Install { .. }
                        | Overlay::Info { .. }
                        | Overlay::Confirm { .. }
                        | Overlay::Picker { .. }
                        | Overlay::Prompt { .. }
                )
                && matches!(self.overlays[n - 2], Overlay::Rtos))
        {
            self.render_rtos(f, area);
        }
        let Some(ov) = self.overlays.last() else {
            return;
        };
        let pal = &self.pal;
        match ov {
            Overlay::BoardUpdate { check, sel } => {
                crate::boardglue::render_board_prompt(f, area, pal, check, *sel, &self.boards);
            }
            Overlay::Palette { input, sel } => {
                let items: Vec<(String, String)> = self
                    .palette_items(&input.text)
                    .into_iter()
                    .map(|(a, _)| {
                        (
                            self.action_title(a),
                            crate::keybindings::labels(self.keymap.hint(a)),
                        )
                    })
                    .collect();
                overlays::render_list(
                    f,
                    area,
                    pal,
                    "Command Palette",
                    Some(input),
                    &items,
                    *sel,
                    "Enter run · Esc close",
                );
            }
            Overlay::Prompt {
                title, input, hint, ..
            } => overlays::render_prompt(f, area, pal, title, input, hint),
            Overlay::Confirm { title, body, .. } => {
                overlays::render_confirm(f, area, pal, title, body)
            }
            Overlay::NoBoard { note, .. } => {
                crate::noboard::render(f, area, pal, &self.no_board_body(), note.as_deref());
            }
            Overlay::Install { title, body, then } => {
                crate::install::render(f, area, pal, title, body, then)
            }
            Overlay::Changelog { scroll } => {
                crate::changelog::render(f, area, pal, *scroll);
            }
            Overlay::Storage => {}
            Overlay::Picker {
                title,
                input,
                items,
                sel,
                ..
            } => {
                let filtered: Vec<(&str, &str)> = Self::picker_filter(items, &input.text)
                    .into_iter()
                    .map(|i| (items[i].0.as_str(), items[i].1.as_str()))
                    .collect();
                overlays::render_list(
                    f,
                    self.desk.picker_screen(area),
                    pal,
                    title,
                    Some(input),
                    &filtered,
                    *sel,
                    "Enter select · Esc cancel",
                );
            }
            Overlay::Prefs { sel } => self.render_preferences(f, area, *sel),
            Overlay::Packages | Overlay::Rtos => {}
            Overlay::Completion { items, sel, .. } => {
                let at = self.cursor_screen.unwrap_or((area.x + 2, area.y + 2));
                overlays::render_completion(f, area, at, pal, items, *sel);
            }
            Overlay::Info {
                title,
                text,
                scroll,
            } => overlays::render_info(f, area, pal, title, text, *scroll),
            Overlay::ThemePicker {
                sel,
                first_run,
                custom,
                ..
            } => overlays::render_theme_picker(f, pal, self, *sel, *first_run, custom.as_deref()),
            Overlay::Creator(_) => {}
        }
    }

    pub fn picker_filter(items: &[(String, String, String)], q: &str) -> Vec<usize> {
        if q.is_empty() {
            return (0..items.len().min(500)).collect();
        }
        let mut v: Vec<(i64, usize)> = items
            .iter()
            .enumerate()
            .filter_map(|(i, (l, h, _))| {
                crate::widgets::fuzzy_score(q, &format!("{l} {h}")).map(|s| (-s, i))
            })
            .collect();
        v.sort();
        v.into_iter().map(|(_, i)| i).take(500).collect()
    }

    /// The palette names the windows, and says how to get the optional ones.
    fn action_title(&self, a: Action) -> String {
        match a {
            Action::FocusWindow(n @ 1..=8) => {
                let i = usize::from(n) - 1;
                let get = if i >= 6 && !self.unlocked(i - 6) {
                    " (optional: install it in window 5)"
                } else {
                    ""
                };
                format!("{}: {}{get}", a.title(), TABS[i].0)
            }
            _ => a.title(),
        }
    }

    pub fn palette_items(&self, q: &str) -> Vec<(Action, i64)> {
        let mut v: Vec<(Action, i64)> = Action::all()
            .into_iter()
            .filter_map(|a| crate::widgets::fuzzy_score(q, &self.action_title(a)).map(|s| (a, s)))
            .collect();
        if !q.is_empty() {
            v.sort_by_key(|(_, s)| -s);
        }
        v
    }

    /// Run `lowlvl-tui` until the user quits.
    pub fn channel() -> (
        UnboundedSender<AppEvent>,
        tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
    ) {
        unbounded_channel()
    }
}

impl crate::workspace::Window {
    /// Path of the file shown in this window, if it is an editor.
    pub fn content_path(&self) -> Option<PathBuf> {
        match &self.content {
            Content::Editor(e) => e.path.clone(),
            _ => None,
        }
    }
}

/// `arduino-cli  Version: 1.6.1 Commit: …` → `1.6.1`; other text is clipped.
pub fn short_version(v: &str) -> String {
    v.split(|c: char| c.is_whitespace() || c == ',')
        .map(|w| w.trim_start_matches('v'))
        .find(|w| {
            w.starts_with(|c: char| c.is_ascii_digit())
                && w.split('.').count() >= 2
                && w.split('.').all(|p| {
                    !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                })
        })
        .map(str::to_string)
        .unwrap_or_else(|| clip(v, 40))
}

#[cfg(test)]
mod version_tests {
    #[test]
    fn short_versions() {
        use super::short_version;
        assert_eq!(
            short_version("arduino-cli  Version: 1.6.1 Commit: 5c6e1a4 Date: 2026"),
            "1.6.1"
        );
        assert_eq!(short_version("arduino-cli Version: 0.35.3"), "0.35.3");
        assert_eq!(short_version("v1.2.0-rc1"), "1.2.0-rc1");
        assert_eq!(short_version("found"), "found");
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::overlays::ConfirmKind;
    use crate::workspace::{Content, WindowKey};
    use lowlvl_core::config::PlotMode as PlotModeT;
    use ratatui::crossterm::event::KeyModifiers;

    #[test]
    fn draft_save_and_cancel() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.handle_key(ratatui::crossterm::event::KeyEvent::new(
            KeyCode::Char('n'),
            if cfg!(target_os = "macos") {
                ratatui::crossterm::event::KeyModifiers::ALT
            } else {
                ratatui::crossterm::event::KeyModifiers::CONTROL
            },
        ));
        assert!(a.active_editor().unwrap().is_dirty());
        a.dispatch(Action::Save);
        assert!(a.desk.dialog.is_some());
        a.key_click(KeyCode::Esc);
        assert!(a.desk.dialog.is_none());
        a.handle_key(ratatui::crossterm::event::KeyEvent::new(
            KeyCode::Char('e'),
            ratatui::crossterm::event::KeyModifiers::ALT,
        ));
        assert!(a.desk.dialog.is_some());
        a.key_click(KeyCode::Enter);
        assert!(a.active_editor().unwrap().path.is_none());
    }
    #[test]
    fn section_shortcuts_and_preview() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.paths.as_mut().unwrap().portable_root = Some(dir.path().into());
        a.ports.push(uno_port());
        let alt = |a: &mut App, c| press(a, KeyCode::Char(c), KeyModifiers::ALT);
        alt(&mut a, 'e');
        a.key_click(KeyCode::Enter);
        let ed = a.active_editor().unwrap();
        assert!(ed.is_example_preview && !ed.is_dirty() && ed.title().ends_with("[Example]"));
        a.dispatch(Action::Verify);
        let file = a.desk.source.clone().unwrap();
        assert!(
            file.starts_with(
                dir.path()
                    .canonicalize()
                    .unwrap()
                    .join("cache/example-runs")
            ) && file.exists()
        );
        a.active_editor().unwrap().insert_text("//test");
        a.dispatch(Action::Upload);
        assert!(
            a.desk.dialog.is_none() && std::fs::read_to_string(&file).unwrap().contains("//test")
        );
        a.dispatch(Action::Save);
        assert!(a.desk.dialog.is_some());
        a.key_click(KeyCode::Esc);
        alt(&mut a, 'w');
        a.key_click(KeyCode::Char('n'));
        assert!(!file.exists());
        assert!(
            a.active_editor()
                .unwrap()
                .title()
                .starts_with("Untitled-1.ino")
        );
        for _ in 1..9 {
            alt(&mut a, 'n');
        }
        for n in '1'..='9' {
            alt(&mut a, n);
            assert_eq!(
                a.active_editor().unwrap().untitled_id,
                n.to_digit(10).unwrap() as u64
            );
        }
        alt(&mut a, 'w');
        a.key_click(KeyCode::Char('n'));
        assert_eq!(a.active_editor().unwrap().untitled_id, 8);
        a.config.studio.source = "Host stdout".into();
        alt(&mut a, 'p');
        a.key_click(KeyCode::Char('1'));
        assert!(a.desk.inline.is_some() && a.active_editor().is_some());
        alt(&mut a, 's');
        assert!(a.desk.inline.is_none());
        press(&mut a, KeyCode::Char('4'), KeyModifiers::CONTROL);
        alt(&mut a, 'p');
        assert!(matches!(&a.ws.active().content,Content::Plot(v) if v.paused));
        a.open_serial_on("mock-serial-invalid", false);
        alt(&mut a, 'h');
        assert!(matches!(&a.ws.active().content,Content::Serial(v) if v.filters.hexlify));
        a.settings(0);
        alt(&mut a, 'p');
        assert_eq!(a.desk.prefs.group, 2);
        a.overlays.clear();
        a.show_packages();
        alt(&mut a, 'p');
        assert!(a.desk.packages.probe_preset());
        assert!(!crate::sections::HELP.contains("Fn"));
        assert_eq!(
            crate::keybindings::ALT_LABEL,
            if cfg!(target_os = "macos") {
                "Opt"
            } else {
                "Alt"
            }
        );
    }
    #[test]
    fn board_tools_are_dimmed_and_prompt_without_a_board() {
        use crate::noboard::BoardTool;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        let sketch = d.path().join("test.c.ino");
        std::fs::write(&sketch, crate::builtins::EXAMPLES[0].3).unwrap();
        a.open_file(&sketch);
        a.ports.clear();
        assert!(!a.board_present());
        assert!(!a.plot_available() && !a.run_available());
        let text = screen_text(&mut a, 140, 30);
        assert!(text.contains("[3: Serial]") && text.contains("Verify"));
        for (tab, want) in [(3, BoardTool::Serial), (4, BoardTool::Plotter)] {
            a.workspace_tab(tab);
            assert!(
                matches!(a.overlays.last(), Some(Overlay::NoBoard { want: w, .. }) if *w == want)
            );
            let text = screen_text(&mut a, 140, 30);
            assert!(text.contains(crate::noboard::TITLE) && text.contains("[R] Rescan Ports"));
            assert!(
                text.contains("lowlvl-sim") && text.contains("Ctrl+U"),
                "{text}"
            );
            assert!(!text.contains("Ctrl+U /"), "one key is enough");
            let (row, line) = text
                .lines()
                .enumerate()
                .find(|(_, l)| l.contains("[B] Boards Manager"))
                .unwrap();
            let col = line[..line.find("[B]").unwrap()].chars().count() as u16;
            assert_eq!(
                a.no_board_click(col + 2, row as u16),
                Some(KeyCode::Char('b'))
            );
            let col = line[..line.find("[R]").unwrap()].chars().count() as u16;
            assert_eq!(a.no_board_click(col, row as u16), Some(KeyCode::Char('r')));
            press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
            assert!(a.overlays.is_empty());
            assert!(matches!(a.ws.active().content, Content::Editor(_)));
        }
        press(&mut a, KeyCode::Char('p'), KeyModifiers::ALT);
        assert!(matches!(
            a.overlays.last(),
            Some(Overlay::NoBoard {
                want: BoardTool::PlotPrompt,
                ..
            })
        ));
        press(&mut a, KeyCode::Char('r'), KeyModifiers::NONE);
        assert!(matches!(
            a.overlays.last(),
            Some(Overlay::NoBoard { note: Some(_), .. })
        ));
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        a.dispatch(Action::Upload);
        assert!(matches!(
            a.overlays.last(),
            Some(Overlay::NoBoard {
                want: BoardTool::Upload,
                ..
            })
        ));
        press(&mut a, KeyCode::Char('b'), KeyModifiers::NONE);
        assert!(!matches!(a.overlays.last(), Some(Overlay::NoBoard { .. })));
        assert!(matches!(a.ws.active().content, Content::Manager(_)));
        a.overlays.clear();
        a.no_board(BoardTool::PlotPrompt);
        a.ports.push(uno_port());
        assert!(a.board_present() && a.plot_available() && a.run_available());
        press(&mut a, KeyCode::Char('r'), KeyModifiers::NONE);
        assert!(
            !a.overlays
                .iter()
                .any(|o| matches!(o, Overlay::NoBoard { .. }))
        );
    }

    #[test]
    fn narrow_tab_bar_names_the_open_window() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.workspace_tab(1);
        let bar = |a: &mut App, w| screen_text(a, w, 30).lines().next().unwrap().to_string();
        assert!(bar(&mut a, 140).contains("[1: Home] [2: Code Studio]"));
        for w in [80, 100, 124] {
            assert!(bar(&mut a, w).contains("[1: Home] [2] [3]"), "{w}");
        }
        assert!(bar(&mut a, 50).starts_with("[1] [2] [3]"));
        a.workspace_tab(6);
        assert!(bar(&mut a, 80).contains("[5] [6: Prefs]"));
        // A click after the wider label still opens the right window.
        let first = a.desk.tabs[0].0;
        let last = a.desk.tabs[5].0;
        assert_eq!((first.width, last.x), (4, 20));
    }

    #[test]
    fn optional_windows_say_how_to_get_them() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.workspace_tab(1);
        for (n, name) in [(7, "RTOS/GDB"), (8, "Hex/Mem/SVD")] {
            assert!(!a.unlocked(usize::from(n) - 7));
            a.workspace_tab(n);
            assert_eq!(a.tab_number(), 1);
            let text = screen_text(&mut a, 140, 30);
            assert!(text.contains(&format!("{name} is optional")), "{text}");
        }
        let titles: Vec<String> = a
            .palette_items("window 7")
            .into_iter()
            .map(|(x, _)| a.action_title(x))
            .collect();
        assert!(
            titles
                .iter()
                .any(|t| t == "Go to Window 7: RTOS/GDB (optional: install it in window 5)"),
            "{titles:?}"
        );
    }

    #[test]
    fn local_programs_run_and_plot_without_a_board() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        let src = d.path().join("main.c");
        std::fs::write(&src, "int main(void) { return 0; }\n").unwrap();
        a.open_file(&src);
        a.ports.clear();
        a.config.studio.source = "Host stdout".into();
        assert!(a.plot_available());
        a.config.studio.detect = false;
        assert!(a.board_present(), "detection off never blocks");
    }

    #[test]
    fn run_targets_follow_selection() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.ports.push(uno_port());
        for name in ["test.c.ino", "test2.ino"] {
            let p = d.path().join(name);
            std::fs::write(&p, crate::builtins::EXAMPLES[0].3).unwrap();
            a.open_file(&p);
        }
        for (action, key, file) in [
            (Action::Verify, KeyCode::Enter, "test2.ino"),
            (Action::Upload, KeyCode::Char('1'), "test.c.ino"),
        ] {
            a.dispatch(action);
            assert!(a.desk.choice.is_some());
            a.key_click(key);
            assert!(a.desk.source.as_ref().unwrap().ends_with(file));
            assert_eq!(a.project.as_ref().unwrap().main_file, a.desk.source);
        }
        press(&mut a, KeyCode::Char('w'), KeyModifiers::ALT);
        assert!(a.active_editor().unwrap().title().contains("test2"));
    }
    fn app(dir: &std::path::Path) -> App {
        let paths = AppPaths::resolve(
            |k: &str| (k == "LOWLVL_CONFIG_DIR").then(|| dir.to_path_buf()),
            None,
        );
        let (tx, _rx) = App::channel();
        let (serial_tx, _srx) = tokio::sync::mpsc::channel(4);
        App::new(
            LaunchOptions {
                path: None,
                theme: Some("Lowlvl Dark".into()),
                paths,
                target: String::new(),
                offline: true,
            },
            tx,
            serial_tx,
            true,
        )
    }

    fn uno_port() -> PortInfo {
        PortInfo {
            name: "/dev/cu.usbmodem1".into(),
            kind: "USB",
            chip: Some("Arduino"),
            usb: Some(lowlvl_engine::serial::UsbInfo {
                vid: 0x2341,
                pid: 0x1002,
                serial_number: Some("uno".into()),
                manufacturer: Some("Arduino".into()),
                product: None,
            }),
        }
    }

    #[test]
    fn board_preferences_persist_and_home_uses_usb_model() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.desk.prefs.group = 4;
        let fields = a
            .settings_rows()
            .into_iter()
            .map(|(_, k, _)| k)
            .collect::<Vec<_>>();
        assert_eq!(
            fields,
            [
                "Environment Doctor",
                "C/C++ Toolchain",
                "RTOS Manager",
                "Packages & Optional Modules",
                "Board update",
                "Board update check every",
                "Check for update"
            ]
        );
        a.pref_change(10, 1);
        let mut a = app(d.path());
        assert!(a.config.updates.auto_check_board_updates);
        a.offline = false;
        a.ports = vec![uno_port()];
        a.board_ports_changed();
        assert!(
            a.home_status()
                .lines
                .iter()
                .any(|(s, _)| s == "Board: Arduino UNO R4 WiFi")
        );
        assert_ne!(a.home_status().update.0, "automatic checks off");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn chip_mismatch_recompiles_once() {
        use lowlvl_engine::toolchain::DetectedTool;
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.paths.as_mut().unwrap().portable_root = Some(d.path().into());
        a.offline = false;
        a.overlays.clear();
        let (tx, mut rx) = App::channel();
        a.tx = tx;
        let path = d.path().join("arduino-cli");
        std::fs::write(&path,r#"#!/bin/sh
echo "$*" >> "$0.calls"
case "$1" in
compile) echo '{"success":true}' ;;
upload) echo 'A fatal error occurred: This chip is ESP32-S3, not ESP32-C6. Wrong --chip argument?' >&2; exit 1 ;;
*) exit 2 ;;
esac
"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut tc = Toolchains::default();
        tc.tools.insert(
            "arduino-cli".into(),
            DetectedTool {
                id: "arduino-cli".into(),
                path: path.clone(),
                version: None,
            },
        );
        a.toolchains = Some(tc);
        let src = d.path().join("test.c");
        std::fs::write(&src, "void setup() {}\nvoid loop() {}\n").unwrap();
        a.open_path(src);
        let mut port = uno_port();
        let u = port.usb.as_mut().unwrap();
        u.vid = 0x303a;
        u.pid = 0x1001;
        u.serial_number = None;
        let key = port.name.clone();
        a.ports = vec![port];
        a.board_ports_changed();
        a.choose_board(&key, "esp32:esp32:XIAO_ESP32C6", "XIAO-ESP32-C6");
        a.build(crate::jobs::Intent::Upload);
        while a.job.is_some() {
            a.handle_event(
                tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        let log = std::fs::read_to_string(path.with_extension("calls")).unwrap();
        let lines = log.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 4, "{log}");
        for (i, l) in lines.iter().enumerate() {
            assert!(
                l.starts_with(if i % 2 == 0 { "compile" } else { "upload" }),
                "{log}"
            );
            assert!(
                l.contains(if i < 2 {
                    "XIAO_ESP32C6"
                } else {
                    "XIAO_ESP32S3"
                }),
                "{log}"
            );
        }
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn board_check_manual_defer_and_update_in_place() {
        use crate::boardglue::Phase;
        use lowlvl_engine::toolchain::DetectedTool;
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.paths.as_mut().unwrap().portable_root = Some(d.path().into());
        a.offline = false;
        a.overlays.clear();
        let (tx, mut rx) = App::channel();
        a.tx = tx;
        let path = d.path().join("arduino-cli");
        std::fs::write(&path,r#"#!/bin/sh
case "$1 $2" in
"board list") echo '{"detected_ports":[{"port":{"address":"other"},"matching_boards":[{"name":"Wrong Board","fqbn":"a:b:c"}]},{"port":{"address":"/dev/cu.usbmodem1"},"matching_boards":[{"name":"Arduino UNO R4 WiFi","fqbn":"arduino:renesas_uno:unor4wifi"}]}]}' ;;
"core list") if test -f "$0.new"; then v=2.0.0; else v=1.0.0; fi
installed=1.0.0; if test -f "$0.installed"; then installed=2.0.0; fi
echo "[{\"id\":\"arduino:renesas_uno\",\"installed\":\"$installed\",\"latest\":\"$v\"}]" ;;
"core update-index") exit 0 ;;
"core upgrade") echo "Installing 80%"; if test -f "$0.fail"; then echo "permission denied" >&2; exit 7; fi; touch "$0.installed" ;;
*) exit 2 ;;
esac
"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut tc = Toolchains::default();
        tc.tools.insert(
            "arduino-cli".into(),
            DetectedTool {
                id: "arduino-cli".into(),
                path: path.clone(),
                version: None,
            },
        );
        a.toolchains = Some(tc);
        a.config.updates.auto_check_board_updates = true;
        a.ports = vec![uno_port()];
        a.board_ports_changed();
        a.after_first_frame();
        let id = a.boards.inflight;
        assert!(id.is_some());
        a.maybe_check_boards();
        assert_eq!(a.boards.inflight, id);
        assert_eq!(a.board_status().0, "checking...");
        macro_rules! next {
            () => {
                a.handle_event(
                    tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
                        .await
                        .unwrap()
                        .unwrap(),
                )
            };
        }
        next!();
        next!();
        assert!(matches!(a.home_status().update,(ref s,Health::Ok) if s=="up to date"));
        std::fs::write(path.with_extension("new"), "").unwrap();
        a.pref_change(10, 1);
        std::fs::write(path.with_extension("fail"), "").unwrap();
        for key in [KeyCode::Char('N'), KeyCode::Esc, KeyCode::Char('y')] {
            a.check_connected_board();
            next!();
            next!();
            assert!(matches!(
                a.overlays.last(),
                Some(Overlay::BoardUpdate { .. })
            ));
            a.key_click(key);
            if key != KeyCode::Char('y') {
                assert!(a.overlays.is_empty() && a.job.is_none() && !a.restart_trigger.pending());
                assert_eq!(a.board_status().0, "update available");
            } else if path.with_extension("fail").exists() {
                while a.job.is_some() {
                    next!();
                }
                assert_eq!(a.boards.phase, Phase::Failed);
                assert!(!a.restart_trigger.pending());
                let log = a.boards.failure.as_ref().unwrap().path.as_ref().unwrap();
                let text = std::fs::read_to_string(log).unwrap();
                assert!(
                    text.contains("Installing 80%") && text.contains("Some(7)"),
                    "{text}"
                );
                // The popup names the real cause, not a vague "could not be verified".
                assert_eq!(
                    a.boards.failure.as_ref().unwrap().detail,
                    "exit code 7: permission denied"
                );
                std::fs::remove_file(path.with_extension("fail")).unwrap();
                // [R] retries in place; nothing from the failed attempt survives.
                a.key_click(KeyCode::Char('r'));
                assert!(a.boards.failure.is_none() && a.boards.lines.is_empty());
                assert!(a.boards.progress.is_none());
            }
        }
        assert_eq!(a.boards.phase, Phase::Running);
        a.key_click(KeyCode::PageUp);
        assert!(matches!(
            a.overlays.last(),
            Some(Overlay::BoardUpdate { .. })
        ));
        while a.job.is_some() {
            next!();
        }
        assert_eq!(a.boards.phase, Phase::Complete);
        assert!(!a.restart_trigger.pending());
        assert_eq!(a.board_status().0, "up to date");
        a.key_click(KeyCode::Enter);
        assert!(a.overlays.is_empty());
    }

    #[test]
    fn rendered_workspace_clicks_and_package_arrows() {
        use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.paths.as_mut().unwrap().portable_root = Some(d.path().into());
        a.overlays.clear();
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(152, 42)).unwrap();
        let mouse = |a: &mut App, kind, column, row| {
            a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
                kind,
                column,
                row,
                modifiers: KeyModifiers::NONE,
            })))
        };
        let click = |a: &mut App, column, row| {
            mouse(a, MouseEventKind::Down(MouseButton::Left), column, row)
        };
        let center = |r: ratatui::layout::Rect| (r.x + r.width / 2, r.y + r.height / 2);
        term.draw(|f| a.render(f)).unwrap();
        // Home card → Preferences, then a sidebar group.
        let card = a.desk.home.iter().find(|(_, i)| *i == 2).unwrap().0;
        click(&mut a, card.x + 1, card.y + 1);
        assert_eq!(a.tab_number(), 6);
        term.draw(|f| a.render(f)).unwrap();
        click(&mut a, 6, 12);
        assert_eq!(a.desk.prefs.group, 2);
        // The renamed tab is on the bar and opens the Libraries section.
        let text = screen_text(&mut a, 152, 42);
        assert!(text.contains("[5: Libs & Pkgs]") && !text.contains("[5: Packages]"));
        let tab = a.desk.tabs.iter().find(|(_, i)| *i == 5).unwrap().0;
        click(&mut a, tab.x + 1, tab.y);
        assert_eq!(a.tab_number(), 5);
        assert!(
            matches!(&a.ws.active().content, Content::Manager(m) if m.kind == crate::views::manager::ManagerKind::Libraries)
        );
        let text = screen_text(&mut a, 152, 42);
        for part in [
            "Library & Package Manager",
            "[1: Libraries]",
            "[2: Packages]",
            " Details ",
            "Author / Maintainer",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
        // Click the [2: Packages] switcher, then [1: Libraries] back.
        let hit = |a: &App, n: u8| match &a.ws.active().content {
            Content::Manager(m) => m.switch_hits.iter().find(|(_, k)| *k == n).map(|(r, _)| *r),
            _ => None,
        };
        let (x, y) = center(hit(&a, 2).unwrap());
        click(&mut a, x, y);
        assert!(matches!(a.overlays.last(), Some(Overlay::Packages)));
        assert_eq!(a.tab_number(), 5);
        let text = screen_text(&mut a, 152, 42);
        assert!(
            text.contains("Packages (")
                && text.contains("[LOWLVL PKG]")
                && text.contains("[3RD-PARTY]"),
            "{text}"
        );
        let back = a
            .desk
            .packages
            .switch_hits
            .iter()
            .find(|(_, n)| *n == 1)
            .unwrap()
            .0;
        click(&mut a, back.x + 1, back.y);
        assert!(a.overlays.is_empty());
        assert_eq!(a.tab_number(), 5);
        // Keyboard switching: Tab → Packages, ← → Libraries.
        a.key_click(KeyCode::Tab);
        assert!(matches!(a.overlays.last(), Some(Overlay::Packages)));
        a.key_click(KeyCode::Left);
        assert!(a.overlays.is_empty());
        // The Details action bar opens the [Y]/[N] prompt; N, Esc and clicks cancel.
        if let Content::Manager(m) = &mut a.ws.active_mut().content {
            m.sel = m.items.iter().position(|i| i.name() == "FastLED").unwrap();
        }
        term.draw(|f| a.render(f)).unwrap();
        let install = match &a.ws.active().content {
            Content::Manager(m) => m.action_hits.iter().find(|(_, k)| *k == '\n').unwrap().0,
            _ => unreachable!(),
        };
        click(&mut a, install.x + 1, install.y);
        assert!(
            matches!(a.overlays.last(), Some(Overlay::Install { title, .. }) if title.starts_with("Install FastLED"))
        );
        let text = screen_text(&mut a, 152, 42);
        assert!(
            text.contains("[Y] Yes, Install") && text.contains("[N] No, Cancel"),
            "{text}"
        );
        assert!(text.contains("arduino-cli lib install"), "{text}");
        // Find the [N] button on screen and click it.
        let row = text
            .lines()
            .position(|l| l.contains("[N] No, Cancel"))
            .unwrap();
        let col = text.lines().nth(row).unwrap().find("[N] No").unwrap();
        let col = text.lines().nth(row).unwrap()[..col].chars().count() as u16;
        click(&mut a, col + 2, row as u16);
        assert!(
            a.overlays.is_empty() && a.job.is_none(),
            "{:?}",
            a.overlays.last().is_some()
        );
        for cancel in [KeyCode::Char('n'), KeyCode::Char('N'), KeyCode::Esc] {
            a.key_click(KeyCode::Char('i'));
            assert!(matches!(a.overlays.last(), Some(Overlay::Install { .. })));
            a.key_click(cancel);
            assert!(a.overlays.is_empty() && a.job.is_none());
        }
        // Y runs the install path (offline here, so nothing is downloaded).
        a.key_click(KeyCode::Enter);
        a.key_click(KeyCode::Char('y'));
        assert!(a.overlays.is_empty() && a.job.is_none());
        // The mouse wheel over Details scrolls it.
        mouse(&mut a, MouseEventKind::ScrollDown, 120, 20);
        assert!(
            matches!(&a.ws.active().content, Content::Manager(m) if m.details && m.offset == 1)
        );
    }

    #[test]
    fn library_search_queries_the_cached_registry_and_never_installs() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("arduino-data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            data.join("library_index.json"),
            r#"{"libraries":[
              {"name":"Servo","version":"1.2.2","author":"Michael Margolis","sentence":"Control servo motors.","category":"Device Control","architectures":["avr","samd"],"providesIncludes":["Servo.h"],"repository":"https://github.com/arduino-libraries/Servo.git","size":64000},
              {"name":"ESP32Servo","version":"3.0.6","author":"Kevin Harrington","sentence":"Servo for ESP32","category":"Device Control","architectures":["esp32"]},
              {"name":"ZZZ Unrelated","version":"1.0.0","sentence":"Nothing to see"}
            ]}"#,
        )
        .unwrap();
        let mut a = app(d.path());
        a.paths.as_mut().unwrap().portable_root = Some(d.path().into());
        a.overlays.clear();
        a.workspace_tab(5);
        for c in "/servo".chars() {
            a.key_click(KeyCode::Char(c));
        }
        let due = |a: &mut App| match &mut a.ws.active_mut().content {
            Content::Manager(m) => m.search_due.take().map(|_| {
                m.search_due = Some(Instant::now() - std::time::Duration::from_millis(1));
            }),
            _ => None,
        };
        assert!(due(&mut a).is_some(), "typing schedules a registry search");
        a.on_tick();
        let Content::Manager(m) = &a.ws.active().content else {
            unreachable!()
        };
        let names: Vec<&str> = m.items.iter().map(|i| i.name()).collect();
        assert!(
            names.contains(&"Servo") && names.contains(&"ESP32Servo"),
            "{names:?}"
        );
        assert!(!names.contains(&"ZZZ Unrelated"));
        assert!(m.message.contains("lookup only"), "{}", m.message);
        let servo = m.items.iter().find(|i| i.name() == "Servo").unwrap();
        let meta = servo.meta.as_ref().unwrap();
        assert_eq!(meta.version, "1.2.2");
        assert_eq!(meta.url, "https://github.com/arduino-libraries/Servo");
        assert!(
            a.job.is_none() && a.overlays.is_empty(),
            "searching never installs"
        );
        // Typing pauses, then Enter asks first.
        a.key_click(KeyCode::Enter);
        a.key_click(KeyCode::Enter);
        assert!(matches!(a.overlays.last(), Some(Overlay::Install { .. })));
    }

    #[test]
    fn keyboard_fallbacks_reach_tabs_on_every_terminal() {
        use ratatui::crossterm::event::KeyEventKind;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        let key = |a: &mut App, code, m| {
            a.handle_event(AppEvent::Term(Event::Key(KeyEvent::new(code, m))))
        };
        // Alt+digit and Ctrl+digit.
        key(&mut a, KeyCode::Char('5'), KeyModifiers::ALT);
        assert_eq!(a.tab_number(), 5);
        key(&mut a, KeyCode::Char('1'), KeyModifiers::CONTROL);
        assert_eq!(a.tab_number(), 1);
        // Esc, then a digit: the universal fallback.
        key(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        key(&mut a, KeyCode::Char('6'), KeyModifiers::NONE);
        assert_eq!(a.tab_number(), 6);
        a.overlays.clear();
        a.workspace_tab(1);
        // Key releases (Windows reports them) never act.
        let mut release = KeyEvent::new(KeyCode::Char('5'), KeyModifiers::ALT);
        release.kind = KeyEventKind::Release;
        a.handle_event(AppEvent::Term(Event::Key(release)));
        assert_eq!(a.tab_number(), 1);
        // macOS Option symbols (Ghostty without macos-option-as-alt): ∞ is Opt+5.
        key(&mut a, KeyCode::Char('∞'), KeyModifiers::NONE);
        assert_eq!(
            a.tab_number(),
            if cfg!(target_os = "macos") { 5 } else { 1 }
        );
        a.workspace_tab(1);
        a.config.macos_option_symbols = false;
        key(&mut a, KeyCode::Char('∞'), KeyModifiers::NONE);
        assert_eq!(a.tab_number(), 1);
        // Labels stay native: no Cmd anywhere, Opt only on macOS.
        let help = crate::keybindings::labels("Alt+1 Cmd+S".into());
        assert!(!help.contains("Cmd+"));
        assert_eq!(help.contains("Opt+"), cfg!(target_os = "macos"));
    }

    #[test]
    fn changelog_modal_buttons_and_wheel() {
        use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.config.first_run_completed = true;
        a.config.updates.last_seen_changelog_version = "0.0.1".into();
        a.after_first_frame();
        assert!(matches!(a.overlays.last(), Some(Overlay::Changelog { .. })));
        assert_eq!(
            a.config.updates.last_seen_changelog_version,
            env!("CARGO_PKG_VERSION")
        );
        let text = screen_text(&mut a, 152, 42);
        assert!(
            text.contains("What's New") && text.contains("[D] Don't show again"),
            "{text}"
        );
        let wheel = |a: &mut App, kind| {
            a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
                kind,
                column: 70,
                row: 15,
                modifiers: KeyModifiers::NONE,
            })))
        };
        wheel(&mut a, MouseEventKind::ScrollDown);
        assert!(matches!(
            a.overlays.last(),
            Some(Overlay::Changelog { scroll: 1 })
        ));
        let r = crate::changelog::area(a.screen);
        wheel(&mut a, MouseEventKind::Down(MouseButton::Left));
        assert!(
            a.overlays.last().is_some(),
            "a click on the text does nothing"
        );
        a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: r.x + 2 + crate::changelog::CLOSE.chars().count() as u16 + 5,
            row: r.bottom() - 2,
            modifiers: KeyModifiers::NONE,
        })));
        assert!(a.overlays.is_empty());
        assert!(!a.config.updates.show_update_changelog);
        // Never again for this version.
        a.config.updates.show_update_changelog = true;
        a.after_first_frame();
        assert!(a.overlays.is_empty());
    }

    #[test]
    fn double_escape_and_transient_tabs() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.open_window(
            WindowKey::Manager("boards"),
            Content::Manager(Box::new(ManagerView::new(
                crate::views::manager::ManagerKind::Boards,
            ))),
        );
        a.workspace_tab(6);
        assert!(a.manager_mut("boards").is_none());
        a.overlays.clear();
        a.open_window(
            WindowKey::Untitled(22),
            Content::Editor(Box::new(Editor::from_text(None, "int a;"))),
        );
        a.settings(0);
        a.key_click(KeyCode::Esc);
        assert_eq!(a.tab_number(), 2);
        a.key_click(KeyCode::Esc);
        assert_eq!(a.tab_number(), 1);
    }
    #[test]
    fn shared_header_protects_independent_edits() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        let left = dir.path().join("alpha");
        let right = dir.path().join("beta");
        for d in [&left, &right] {
            std::fs::create_dir(d).unwrap();
        }
        a.desk.bridge.roots = [left.clone(), right.clone()];
        a.desk.bridge.linked = true;
        let path = left.join("shared_proto.h");
        let copy = right.join("shared_proto.h");
        std::fs::write(&path, "#define V 1").unwrap();
        a.sync_header(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "#define V 1");
        std::fs::write(&copy, "private").unwrap();
        assert!(a.sync_header(&path).is_err());
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "private");
    }

    #[test]
    fn board_retry_requires_explicit_r_and_failure_does_not_restart() {
        use crate::boardglue::Phase;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.ports = vec![uno_port()];
        a.board_ports_changed();
        let failure = crate::board_diag::Failure {
            reason: "Intel only".into(),
            fix: crate::board_diag::INTEL.into(),
            detail: String::new(),
            step: 0,
            retry: true,
            path: None,
        };
        a.boards.failure = Some(failure);
        a.board_finished(false, "failed".into());
        assert_eq!(a.boards.phase, Phase::Rosetta);
        a.overlays.push(Overlay::BoardUpdate {
            check: lowlvl_engine::boards::BoardCheck {
                port: a.ports[0].name.clone(),
                key: "2341:1002:uno".into(),
                board: "Arduino".into(),
                fqbn: None,
                updates: vec![],
            },
            sel: 0,
        });
        a.key_click(KeyCode::Enter);
        assert_eq!(a.boards.phase, Phase::Rosetta);
        assert!(a.job.is_none());
        a.key_click(KeyCode::Esc);
        assert!(a.overlays.is_empty() && !a.restart_trigger.pending());
        // Closing forgets the failure: it can never bleed into the next attempt.
        assert!(a.boards.failure.is_none());
        assert_eq!(a.boards.phase, Phase::Ask);
    }

    fn studio_files(a: &mut App, root: &std::path::Path) {
        for (n,(name,src)) in [("sensor.hpp","#pragma once\n#include <cstdint>\n\nnamespace adc {\n  constexpr float vref = 3.3f;\n  constexpr uint32_t mask = 0xFFF;\n\n  struct Sample {\n    uint32_t raw;\n    float volts() const;\n  };\n}\n"),("sensor.cpp","#include \"sensor.hpp\"\n#include <cassert>\n\n// Convert a right-aligned 12-bit ADC sample.\nfloat adc::Sample::volts() const {\n  return vref * (raw & mask) / mask;\n}\n\nint main() {\n  const adc::Sample full{0xFFF};\n  assert(full.volts() == adc::vref);\n  assert(adc::Sample{0}.volts() == 0);\n  return 0;\n}\n")].into_iter().enumerate(){
            a.open_window(WindowKey::Untitled(n as u64+1),Content::Editor(Box::new(Editor::from_text(Some(root.join(name)),src))));
        }
    }
    #[test]
    fn board_popup_leaves_toolbar_visible_and_releases_rows() {
        use crate::msg::ManagerMsg;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.open_window(
            WindowKey::Untitled(1),
            Content::Editor(Box::new(Editor::from_text(None, "void setup() {}"))),
        );
        let reply = |id| {
            AppEvent::Manager(ManagerMsg::Boards(
                id,
                Ok((0..423)
                    .map(|n| lowlvl_engine::arduino_cli::BoardMatch {
                        name: format!("ESP32 Dev Module {n}"),
                        fqbn: format!("esp32:esp32:dev{n}"),
                    })
                    .collect()),
            ))
        };
        a.pending_board_picker = Some(1);
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        a.handle_background(reply(1));
        assert!(a.overlays.is_empty());
        for width in [64, 90, 152, 188] {
            a.pending_board_picker = Some(2);
            a.handle_background(reply(2));
            let mut term =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 40)).unwrap();
            term.draw(|f| a.render(f)).unwrap();
            let lines: Vec<String> = term
                .backend()
                .buffer()
                .content
                .chunks(width as usize)
                .map(|r| r.iter().map(|c| c.symbol()).collect())
                .collect();
            let row = lines.iter().position(|l| l.contains("Verify")).unwrap();
            assert!(
                ["Run", "Verify", "Save", "Examples", "Split", "Plotter"]
                    .iter()
                    .all(|label| lines[row].contains(label))
            );
            assert!(!lines.iter().any(|l| l.contains("#pre")));
            assert!(
                lines
                    .iter()
                    .position(|l| l.contains("Select Board"))
                    .unwrap()
                    > row
            );
            assert!(lines.iter().any(|l| l.contains("esp32:esp32:dev0")));
            press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
            assert!(a.overlays.is_empty() && a.pending_board_picker.is_none());
        }
    }
    #[test]
    fn studio_save_navigation_and_modes() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.overlays.clear();
        a.config.editor.format_on_save = false;
        studio_files(&mut a, dir.path());
        press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
        assert_eq!(a.ws.active_index(), 1);
        press(&mut a, KeyCode::Char('x'), KeyModifiers::NONE);
        press(&mut a, KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert!(
            std::fs::read_to_string(dir.path().join("sensor.hpp"))
                .unwrap()
                .contains("x#pragma")
        );
        assert!(matches!(&a.ws.active().content,Content::Editor(e) if !e.is_dirty()));
        a.settings(0);
        assert!(a.desk.prefs.tree);
        let before = a.config.to_toml().unwrap();
        let mut release = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
        release.kind = ratatui::crossterm::event::KeyEventKind::Release;
        a.handle_key(release);
        assert_eq!(a.desk.prefs.group, 0);
        for key in [KeyCode::Right, KeyCode::Right, KeyCode::Left] {
            a.key_click(key);
        }
        assert!(a.desk.prefs.tree);
        assert_eq!(before, a.config.to_toml().unwrap());
        for key in [KeyCode::Down, KeyCode::Down, KeyCode::Right, KeyCode::Enter] {
            press(&mut a, key, KeyModifiers::NONE);
        }
        assert_eq!(a.desk.prefs.group, 2);
        assert_eq!(
            a.config.plotter_mode,
            lowlvl_core::config::PlotMode::Advanced
        );
        let round = Config::parse(&a.config.to_toml().unwrap()).unwrap();
        assert_eq!(round.plotter_mode, a.config.plotter_mode);
        let (tokens, _) =
            lowlvl_core::lex::tokenize_line("TaskHandle_t worker = 0xFF;", &Default::default());
        assert_eq!(tokens[0].kind, lowlvl_core::lex::TokenKind::Type);
    }
    #[test]
    fn home_labels_match_foreground() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.overlays.clear();
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(152, 42)).unwrap();
        term.draw(|f| a.render(f)).unwrap();
        for label in ["Preferences", "Library & Pkg Mgr"] {
            let b = term.backend().buffer();
            assert!(
                b.content.windows(label.len()).any(|cells| cells
                    .iter()
                    .zip(label.chars())
                    .all(|(cell, ch)| cell.symbol() == ch.to_string()
                        && Some(cell.fg) == a.pal.fg(Slot::UiFg).fg)),
                "{label}"
            );
        }
    }

    #[tokio::test]
    #[ignore = "Regenerate documentation with scripts/capture-studio.py"]
    async fn capture_studio() {
        use crate::views::{output::LineKind, serial::PlotView};
        use lowlvl_core::config::PlotMode;
        use std::io::Write;
        let root = std::path::PathBuf::from(std::env::var_os("LOWLVL_CAPTURE_DIR").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.paths.as_mut().unwrap().portable_root = Some(dir.path().to_owned());
        a.overlays.clear();
        a.offline = false;
        let snap = |a: &mut App, name: &str| {
            let mut term =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(152, 42)).unwrap();
            term.draw(|f| a.render(f)).unwrap();
            let mut out = std::io::BufWriter::new(std::fs::File::create(root.join(name)).unwrap());
            for cell in &term.backend().buffer().content {
                writeln!(
                    out,
                    "{:?}\t{:?}\t{}\t{}",
                    cell.fg,
                    cell.bg,
                    u8::from(cell.modifier.contains(ratatui::style::Modifier::BOLD)),
                    cell.symbol()
                )
                .unwrap();
            }
        };
        // Seed illustrative state only in the documentation harness.
        a.reading = crate::telemetry::Reading {
            cpu: Some(1.1),
            mb: Some(11.4),
        };
        a.config.recent_projects = ["Blink.ino", "rgb_demo.ino", "sensor.cpp"]
            .map(String::from)
            .to_vec();
        a.ports = vec![uno_port()];
        a.offline = false;
        a.config.updates.auto_check_board_updates = true;
        a.board_ports_changed();
        a.board_checked(a.boards.capture_id(), true, true, Ok(None));
        snap(&mut a, "home");
        a.examples();
        snap(&mut a, "examples");
        a.desk.dialog = None;
        a.settings(4);
        snap(&mut a, "board-settings");
        a.overlays.clear();
        let check = lowlvl_engine::boards::BoardCheck {
            board: "Arduino UNO R4 WiFi".into(),
            port: a.ports[0].name.clone(),
            fqbn: Some("arduino:renesas_uno:unor4wifi".into()),
            key: "2341:1002:uno".into(),
            updates: vec![lowlvl_engine::boards::BoardUpdate {
                kind: lowlvl_engine::boards::UpdateKind::Firmware {
                    fqbn: "arduino:renesas_uno:unor4wifi".into(),
                    module: "ESP32-S3".into(),
                },
                current: Some("0.4.1".into()),
                latest: "0.5.2".into(),
            }],
        };
        a.board_checked(a.boards.capture_id(), true, true, Ok(Some(check)));
        snap(&mut a, "board-update");
        a.boards.phase = crate::boardglue::Phase::Rosetta;
        a.boards.failure = Some(crate::board_diag::Failure {
            reason: "Intel-only flashing tool".into(),
            fix: crate::board_diag::INTEL.into(),
            detail: String::new(),
            path: None,
            retry: true,
            step: 0,
        });
        snap(&mut a, "rosetta");
        a.overlays.clear();
        a.boards = Default::default();
        a.ports.clear();
        a.offline = true;
        a.config.updates.auto_check_board_updates = false;
        {
            use crate::views::manager::ManagerKind;
            use lowlvl_core::memory::{ElfMachine, Usage, parse_nm};
            use lowlvl_engine::arduino_cli::LibraryInfo;
            for (kind, name) in [
                (ManagerKind::Boards, "boards"),
                (ManagerKind::Libraries, "libraries"),
            ] {
                let mut view = ManagerView::new(kind);
                view.busy = false;
                view.message = "↑ ↓ Browse · → Details · / Search".into();
                if kind == ManagerKind::Boards {
                    view.ports.push("/dev/cu.usbmodem1".into());
                    view.installed_platforms =
                        ["arduino:avr", "arduino:renesas_uno", "esp32:esp32"]
                            .map(|s| lowlvl_engine::arduino_cli::InstalledPlatform {
                                id: s.into(),
                                name: s.into(),
                                latest: String::new(),
                                installed: "1.0".into(),
                            })
                            .to_vec();
                    view.mine = false;
                    view.refresh();
                    view.boards = [
                        ("Arduino Uno", "uno"),
                        ("Arduino Nano", "nano"),
                        ("Arduino Mega 2560", "mega"),
                        ("Arduino Leonardo", "leonardo"),
                        ("Arduino Micro", "micro"),
                        ("Arduino Pro Mini", "pro"),
                    ]
                    .map(|(name, id)| lowlvl_engine::arduino_cli::BoardMatch {
                        name: name.into(),
                        fqbn: format!("arduino:avr:{id}"),
                    })
                    .to_vec();
                }
                if kind == ManagerKind::Libraries {
                    view.installed_libs = [
                        ("ArduinoJson", "7.0.4", "Parse structured serial messages"),
                        ("Servo", "1.2.2", "Drive hobby servos"),
                        ("Wire", "1.0", "Communicate with I²C sensors"),
                        ("SPI", "1.0", "Exchange data with SPI peripherals"),
                    ]
                    .map(|(name, version, sentence)| LibraryInfo {
                        name: name.into(),
                        version: version.into(),
                        sentence: sentence.into(),
                    })
                    .to_vec();
                    view.show_installed();
                    view.sel = view
                        .items
                        .iter()
                        .position(|i| i.name() == "ArduinoJson")
                        .unwrap();
                    view.message = format!(
                        "{} starter libraries · type to search 10,000+ in the Arduino Library Registry",
                        crate::catalog::STARTER.len()
                    );
                }
                a.open_window(WindowKey::Manager(name), Content::Manager(Box::new(view)));
                snap(&mut a, name);
                if kind == ManagerKind::Libraries {
                    if let Some(m) = a.manager_mut("libraries") {
                        m.sel = m.items.iter().position(|i| i.name() == "FastLED").unwrap();
                    }
                    a.key_click(KeyCode::Char('i'));
                    snap(&mut a, "install-confirm");
                    a.overlays.clear();
                }
                if kind == ManagerKind::Boards {
                    if let Some(m) = a.manager_mut("boards") {
                        m.searching = true;
                        m.query.set("xiao");
                        m.refresh();
                        m.sel = m
                            .items
                            .iter()
                            .position(|i| i.detail == "Seeeduino:nrf52")
                            .unwrap_or(0);
                        m.message =
                            "3rd-party catalog · lookup only, nothing is downloaded until [Y]"
                                .into();
                    }
                    snap(&mut a, "boards-search");
                    if let Some(m) = a.manager_mut("boards") {
                        m.exit_search();
                        m.message = "↑ ↓ Browse · → Details · / Search".into();
                    }
                }
                if kind == ManagerKind::Boards {
                    if let Some(m) = a.manager_mut("boards") {
                        m.begin_import();
                        m.fields[1].set("Lab Controller");
                        m.fields[3].set("esp32:esp32:esp32s3");
                        m.form = Some(4);
                    }
                    snap(&mut a, "custom-board");
                }
                a.ws.close(a.ws.active_index());
            }
            let report = lowlvl_engine::memory::MemoryReport {
                elf: "build/sensor.elf".into(),
                machine: ElfMachine::Arm,
                tools: "arm-none-eabi-size · nm".into(),
                usage: Usage {
                    flash: 91820,
                    ram: 11736,
                    eeprom: 0,
                },
                sections: vec![],
                symbols: parse_nm(
                    "20000000 00001000 B samples\n00004000 00000c30 T setup\n00006000 00000830 T loop\n20001000 00000400 B serial_rx\n00008000 00000148 T adc::volts",
                ),
            };
            let limits = crate::views::memory::Limits {
                flash_max: Some(262144),
                ram_max: Some(32768),
                ..Default::default()
            };
            a.open_window(
                WindowKey::Memory,
                Content::Memory(Box::new(crate::views::memory::MemoryView::new(
                    report, limits,
                ))),
            );
            snap(&mut a, "memory");
            a.ws.close(a.ws.active_index());
        }
        // My Boards: the Boards Manager's default list.
        {
            use lowlvl_core::my_boards::{MyBoard, MyBoards};
            let mut m = ManagerView::new(crate::views::manager::ManagerKind::Boards);
            m.ports.push("/dev/cu.usbmodem1101".into());
            m.ports.push("/dev/cu.usbmodem2101".into());
            m.my = MyBoards {
                boards: [
                    (
                        "XIAO-ESP32-S3",
                        "esp32:esp32:XIAO_ESP32S3",
                        "plugged",
                        "303A:1001",
                    ),
                    (
                        "XIAO-ESP32-C6",
                        "esp32:esp32:XIAO_ESP32C6",
                        "plugged",
                        "303A:1001",
                    ),
                    (
                        "Arduino UNO R4 WiFi",
                        "arduino:renesas_uno:unor4wifi",
                        "plugged",
                        "2341:1002",
                    ),
                    ("Arduino UNO R3", "arduino:avr:uno", "pinned", ""),
                ]
                .map(|(n, f, s, u)| MyBoard {
                    name: n.into(),
                    fqbn: f.into(),
                    source: s.into(),
                    usb: u.into(),
                })
                .to_vec(),
            };
            m.installed_platforms = [
                ("arduino:avr", "1.8.6"),
                ("arduino:renesas_uno", "1.5.1"),
                ("esp32:esp32", "3.3.5"),
            ]
            .map(|(id, v)| lowlvl_engine::arduino_cli::InstalledPlatform {
                id: id.into(),
                name: id.into(),
                latest: v.into(),
                installed: v.into(),
            })
            .to_vec();
            m.connected = vec![
                (
                    "/dev/cu.usbmodem1101".into(),
                    "esp32:esp32:XIAO_ESP32S3".into(),
                ),
                (
                    "/dev/cu.usbmodem2101".into(),
                    "arduino:renesas_uno:unor4wifi".into(),
                ),
            ];
            m.footprint = [
                ("esp32:esp32".to_string(), 2_480_000_000u64),
                ("arduino:renesas_uno".to_string(), 560_000_000),
                ("arduino:avr".to_string(), 245_000_000),
            ]
            .into();
            m.busy = false;
            m.message = "4 boards · 3 cores · 423 more boards hidden until you search".into();
            m.show_installed();
            m.sel = 0;
            a.open_window(WindowKey::Manager("boards"), Content::Manager(Box::new(m)));
            snap(&mut a, "my-boards");
            a.ws.close(a.ws.active_index());
        }
        // Storage & Cleanup with the author's measured dry run (example).
        {
            use lowlvl_engine::storage::{Category, Entry, Report, Root, Usage};
            let gb = |g: f64| (g * 1e9) as u64;
            let roots = vec![
                Root {
                    path: "~/Developer/lowlvl-cli/arduino-data".into(),
                    label: "lowlvl-cli data".into(),
                    shared: false,
                },
                Root {
                    path: "~/Library/Arduino15".into(),
                    label: "Arduino IDE data (shared)".into(),
                    shared: true,
                },
            ];
            let usage = vec![
                (
                    gb(11.1),
                    vec![
                        Usage {
                            label: "Installer archives".into(),
                            path: "".into(),
                            bytes: gb(2.3),
                        },
                        Usage {
                            label: "Board cores & toolchains".into(),
                            path: "".into(),
                            bytes: gb(8.7),
                        },
                    ],
                ),
                (
                    gb(20.3),
                    vec![
                        Usage {
                            label: "Installer archives".into(),
                            path: "".into(),
                            bytes: gb(4.2),
                        },
                        Usage {
                            label: "Board cores & toolchains".into(),
                            path: "".into(),
                            bytes: gb(16.1),
                        },
                    ],
                ),
            ];
            let entry = |category, root, bytes, what: &str| Entry {
                category,
                root: Some(root),
                path: "".into(),
                bytes,
                what: what.into(),
                restore: None,
            };
            let entries = vec![
                entry(Category::Staging, 0, gb(2.3), "staging/packages"),
                entry(Category::Staging, 1, gb(4.2), "staging/packages"),
                entry(Category::OldVersions, 1, gb(6.4), "esp32:esp32 3.3.12"),
                entry(
                    Category::UnusedPlatforms,
                    1,
                    gb(0.882),
                    "arduino:esp32 2.0.18",
                ),
                entry(Category::UnusedChips, 0, gb(2.4), "esp32p4 SDK"),
                entry(Category::UnusedChips, 1, gb(2.4), "esp32p4 SDK"),
            ];
            a.desk.storage = crate::storage_ui::StorageState {
                report: Some(Report {
                    roots,
                    usage,
                    entries,
                    report_only: Vec::new(),
                    caches: Vec::new(),
                }),
                picked: [true, true, false, true, true],
                keep: vec!["esp32c6".into(), "esp32s3".into()],
                message: "31.4 GB in 2 Arduino folders · nothing is deleted before [Y]".into(),
                ..Default::default()
            };
            a.overlays.push(Overlay::Storage);
            snap(&mut a, "storage");
            a.overlays.clear();
        }
        // A board stays connected for the remaining frames, so Serial,
        // Plotter and Run show their normal styling.
        a.ports = vec![uno_port()];
        a.settings(2);
        a.config.plotter_mode = PlotMode::Advanced;
        snap(&mut a, "preferences");
        a.overlays.clear();
        a.settings(5);
        snap(&mut a, "application");
        a.dispatch(Action::About);
        snap(&mut a, "about");
        a.overlays.clear();
        a.dispatch(Action::ThemePicker);
        snap(&mut a, "theme-picker");
        a.overlays.clear();
        a.overlays.push(Overlay::Changelog { scroll: 0 });
        snap(&mut a, "changelog");
        a.overlays.clear();
        a.show_packages();
        snap(&mut a, "packages");
        a.overlays.clear();
        let log = dir.path().join("tasks.csv");
        std::fs::write(&log,"TASK,adc,Running,128\nTASK,uart,Blocked,12\nQUEUE,samples,Ready,8\nMUTEX,bus,Locked,adc\n").unwrap();
        a.demo_package(0, log.to_str().unwrap()).await;
        snap(&mut a, "rtos");
        a.overlays.clear();
        a.demo_package(1, "0x40021000 3").await;
        snap(&mut a, "memhex");
        a.overlays.clear();
        let mut p = PlotView::new("Demo");
        for i in 0..540 {
            let x = (i as f64 * 0.052).sin();
            p.feed(format!("V:{:.3} mA:{:.3}\n", 1.6 + x, 1.4 + x * x).as_bytes());
            *p.data.times.back_mut().unwrap() = i as f64;
        }
        a.open_window(WindowKey::Plot("Demo".into()), Content::Plot(Box::new(p)));
        snap(&mut a, "plotter");
        a.config.plotter_mode = PlotMode::Minimal;
        snap(&mut a, "minimal");
        open_output(&mut a, "C++20");
        a.desk.output = Some(a.ws.active().id);
        if let Content::Output(o) = &mut a.ws.active_mut().content {
            o.push("clang++ -std=c++20 sensor.cpp -o sensor", LineKind::Info);
            o.push("./sensor", LineKind::Normal);
            o.push("Process exited with code 0", LineKind::Success);
        }
        studio_files(&mut a, std::path::Path::new(""));
        a.config.studio.split = false;
        snap(&mut a, "studio");
        let ports = std::mem::take(&mut a.ports);
        a.no_board(crate::noboard::BoardTool::Serial);
        snap(&mut a, "no-board");
        a.overlays.clear();
        a.ports = ports;
        a.desk.inline = Some("Demo".into());
        a.config.plotter_mode = PlotMode::Advanced;
        snap(&mut a, "split-plotter");
        a.desk.inline = None;
        a.build(crate::jobs::Intent::Upload);
        assert!(a.desk.choice.is_some());
        snap(&mut a, "run-picker");
        a.desk.choice = None;
        a.config.studio.split = true;
        a.desk.bridge.open = true;
        snap(&mut a, "bridge");
        a.desk.bridge.open = false;
        a.config.studio.split = false;
        if let Content::Editor(e) = &mut a.ws.active_mut().content {
            e.replace_all_text(&e.text().replace("return 0;", "return 0"));
        }
        let error = "sensor.cpp:13:11: error: expected ';' after return statement";
        a.diags.set(
            crate::diag::Origin::Build,
            lowlvl_core::diag::parse_gcc(error.as_bytes(), lowlvl_core::diag::Source::Compiler),
            0,
        );
        if let Some(w) = a.ws.get_mut_by_id(a.desk.output.unwrap())
            && let Content::Output(o) = &mut w.content
        {
            o.clear();
            o.push(error, LineKind::Error);
        }
        snap(&mut a, "editor-error");
        a.diags.clear_origin(&crate::diag::Origin::Build);
        // Integrated debugger paused at a gutter breakpoint in sensor.cpp.
        if let Content::Editor(e) = &mut a.ws.active_mut().content {
            e.replace_all_text(&e.text().replace("return 0\n", "return 0;\n"));
        }
        if let Some(w) = a.ws.get_mut_by_id(a.desk.output.unwrap())
            && let Content::Output(o) = &mut w.content
        {
            o.clear();
        }
        {
            use lowlvl_engine::debug::{DebugEvent, Frame, Var};
            let src = a.ws.active().content_path().unwrap();
            a.desk.breakpoints.insert(src.clone(), [6, 11].into());
            let at = |level, func: &str, line| Frame {
                level,
                func: func.into(),
                file: Some(src.clone()),
                line: Some(line),
                addr: None,
            };
            let var = |name: &str, value: &str, ty: &str| Var {
                name: name.into(),
                value: value.into(),
                ty: Some(ty.into()),
            };
            let mut d = crate::debugger::DebugUi::new("sensor".into(), "LLDB (DAP)");
            d.apply(DebugEvent::Output(
                "Launched ./sensor (pid 4821)".into(),
                false,
            ));
            d.apply(DebugEvent::Stopped {
                reason: "breakpoint".into(),
                frame: Some(at(0, "adc::Sample::volts", 6)),
            });
            d.apply(DebugEvent::Stack(vec![
                at(0, "adc::Sample::volts", 6),
                at(1, "main", 11),
            ]));
            d.apply(DebugEvent::Locals(vec![
                var("this->raw", "4095", "uint32_t"),
                var("adc::vref", "3.29999995", "const float"),
                var("adc::mask", "4095", "const uint32_t"),
            ]));
            a.desk.watches = vec!["raw & mask".into()];
            d.watches = a.desk.watches.clone();
            d.apply(DebugEvent::Watches(vec![var(
                "raw & mask",
                "4095",
                "uint32_t",
            )]));
            d.apply(DebugEvent::Output(
                "Breakpoint 1: sensor.cpp:6".into(),
                false,
            ));
            a.desk.debug = Some(Box::new(d));
            snap(&mut a, "debugger");
            a.desk.debug = None;
            a.desk.breakpoints.clear();
            a.desk.watches.clear();
        }
        // RTOS Manager: the bundled board catalog with the MMU rule.
        a.open_rtos_manager(crate::rtos_ui::Panel::Catalog);
        a.desk.rtos.sel = lowlvl_core::rtos::Catalog::bundled()
            .query(&lowlvl_core::rtos::catalog::Filter {
                text: "",
                rtos: None,
                fqbns: None,
            })
            .iter()
            .position(|b| b.id == "xiao_esp32c6")
            .unwrap();
        a.desk.rtos.message = "FreeRTOS V11.3.3 · Zephyr v4.5.1 · QNX and VxWorks: setup wizards (never redistributed)".into();
        snap(&mut a, "rtos-manager");
        a.overlays.clear();
        open_output(&mut a, "Board update");
        if let Content::Output(o) = &mut a.ws.active_mut().content {
            o.busy = true;
            o.job = Some(1);
            for l in [
                "Board Core SDK esp32:esp32",
                "Downloading packages...",
                "esp32:esptool_py  5.0 MB / 5.0 MB  100%",
                "esp32:esp32-libs  142.4 MB / 284.0 MB • 50% • 18.2 MB/s",
            ] {
                o.push(l, LineKind::Normal);
            }
        }
        snap(&mut a, "progress");
        a.ws = app(dir.path()).ws;
        a.open_window(
            WindowKey::Doctor,
            Content::Doctor(Box::new({
                let mut view = crate::views::doctor::tests::view();
                use lowlvl_engine::doctor::{Check, Status};
                view.selected = 10;
                view.report.as_mut().unwrap().checks = [
                    ("Config file", "config/config.toml"),
                    ("Themes", "9 built-in palettes"),
                    ("Terminal", "TrueColor • UTF-8"),
                    ("arduino-cli", "1.3.1"),
                    ("clang", "18.1"),
                    ("clang++", "18.1"),
                    ("gcc", "14.2"),
                    ("clangd", "18.1"),
                    ("clang-format", "18.1"),
                    ("clang-tidy", "18.1"),
                    ("cppcheck", "missing"),
                    ("gdb", "15.2"),
                    ("Arduino cores", "arduino:renesas_uno • arduino:avr"),
                    ("Serial ports", "UNO R4 WiFi"),
                    ("Python", "3.12"),
                ]
                .into_iter()
                .map(|(name, detail)| {
                    let missing = name == "cppcheck";
                    Check {
                        id: name.into(),
                        title: name.into(),
                        status: if missing { Status::Warn } else { Status::Ok },
                        detail: detail.into(),
                        fix: missing.then(|| "brew install cppcheck\ncppcheck --version".into()),
                    }
                })
                .collect();
                view
            })),
        );
        snap(&mut a, "doctor");
    }
    fn open_output(a: &mut App, name: &str) {
        let key = WindowKey::Output(name.into());
        let view = crate::views::output::OutputView::new(name);
        a.open_window(key, Content::Output(Box::new(view)));
    }

    fn press(a: &mut App, code: KeyCode, m: KeyModifiers) {
        // Each test step here is a separate gesture. Rapid pairs use handle_key directly.
        a.desk.last_escape = None;
        a.handle_key(KeyEvent::new(code, m));
    }

    /// A real left-button press at a cell, through the same event path the
    /// terminal reader and the desktop window use.
    fn left_down(a: &mut App, column: u16, row: u16) {
        use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })));
    }

    /// Draw a frame (hitboxes are recorded while drawing) and return its text.
    fn frame(a: &mut App) -> Vec<String> {
        screen_text(a, 152, 42).lines().map(String::from).collect()
    }

    /// Cell of the first occurrence of `needle` on screen.
    fn find(lines: &[String], needle: &str) -> (u16, u16) {
        for (y, l) in lines.iter().enumerate() {
            if let Some(b) = l.find(needle) {
                return (l[..b].chars().count() as u16, y as u16);
            }
        }
        panic!("{needle:?} not on screen:\n{}", lines.join("\n"));
    }

    fn click_text(a: &mut App, needle: &str) {
        let lines = frame(a);
        let (x, y) = find(&lines, needle);
        left_down(a, x + 1, y);
    }

    #[test]
    fn mouse_down_hits_tabs_home_preferences_and_storage() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.paths.as_mut().unwrap().portable_root = Some(d.path().into());
        a.overlays.clear();
        assert!(a.config.mouse_enabled, "mouse capture is on by default");
        // Every workspace tab on the top bar.
        for n in [6usize, 5, 1] {
            frame(&mut a);
            let r = a.desk.tabs.iter().find(|(_, i)| *i == n).unwrap().0;
            left_down(&mut a, r.x + 1, r.y);
            assert_eq!(a.tab_number() as usize, n, "tab {n}");
            a.overlays.clear();
        }
        // Home card opens Preferences; Application rows toggle the mouse and
        // open Storage & Cleanup.
        frame(&mut a);
        let card = a.desk.home.iter().find(|(_, i)| *i == 2).unwrap().0;
        left_down(&mut a, card.x + 1, card.y + 1);
        assert_eq!(a.tab_number(), 6);
        a.desk.prefs.group = 5;
        click_text(&mut a, "Mouse clicks");
        assert!(!a.config.mouse_enabled, "a click on the row toggles it off");
        assert!(!app(d.path()).config.mouse_enabled, "saved");
        // With capture off the terminal keeps the clicks, so turn it back on
        // with the keyboard, like a person would.
        left_down(&mut a, 0, 0);
        assert!(
            !a.config.mouse_enabled && a.tab_number() == 6,
            "clicks are ignored while off"
        );
        a.key_click(KeyCode::Enter);
        assert!(a.config.mouse_enabled);
        let staging = d
            .path()
            .join("arduino-data/staging/packages/esp32-core-4.0.0.zip");
        std::fs::create_dir_all(staging.parent().unwrap()).unwrap();
        std::fs::write(&staging, vec![1u8; 70_000]).unwrap();
        click_text(&mut a, "Storage & Cleanup");
        assert!(matches!(a.overlays.last(), Some(Overlay::Storage)));
        assert!(matches!(a.overlays.first(), Some(Overlay::Prefs { .. })));
        let text = frame(&mut a).join("\n");
        for part in [
            "lowlvl-cli data",
            "Installer archives (staging/)",
            "ESP32 chip SDKs & compilers not in My Boards",
            "[Enter] Clean Selected",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
        // Untick and tick the archives row with the mouse, then clean.
        click_text(&mut a, "Installer archives (staging/)");
        assert!(!a.desk.storage.picked[0]);
        click_text(&mut a, "Installer archives (staging/)");
        assert!(a.desk.storage.picked[0] && a.desk.storage.selected_bytes() > 0);
        click_text(&mut a, "[Enter] Clean Selected");
        assert!(a.desk.storage.confirm);
        assert!(staging.exists(), "nothing is deleted before [Y]");
        click_text(&mut a, "[N] No, Cancel");
        assert!(!a.desk.storage.confirm && staging.exists());
        click_text(&mut a, "[Enter] Clean Selected");
        click_text(&mut a, "[Y] Yes, Delete");
        assert!(!staging.exists());
        assert!(
            a.desk.storage.message.starts_with("Freed"),
            "{}",
            a.desk.storage.message
        );
        click_text(&mut a, "[Esc] Close");
        assert!(matches!(a.overlays.last(), Some(Overlay::Prefs { .. })));
    }

    #[test]
    fn mouse_down_drives_my_boards_and_board_manager_buttons() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.paths.as_mut().unwrap().portable_root = Some(d.path().into());
        a.overlays.clear();
        std::fs::create_dir_all(d.path().join("config")).unwrap();
        std::fs::write(
            d.path().join("config/my-boards.toml"),
            "[[board]]\nname = \"XIAO-ESP32-S3\"\nfqbn = \"esp32:esp32:XIAO_ESP32S3\"\nsource = \"plugged\"\n\n[[board]]\nname = \"Arduino UNO R3\"\nfqbn = \"arduino:avr:uno\"\nsource = \"added\"\n",
        )
        .unwrap();
        a.dispatch(Action::BoardsManager);
        let text = frame(&mut a).join("\n");
        for part in [
            "Boards Manager · My Boards",
            "[A] Browse All Platform Boards",
            "[/] Search Any Board",
            "My Boards (2)",
            "XIAO-ESP32-S3",
            "○ Not connected",
            "Board Details",
            "esp32:esp32:XIAO_ESP32S3",
            "[C] Clean Storage",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
        assert!(
            !text.contains("Installed Platforms"),
            "My Boards is the default view"
        );
        let manager = |a: &mut App| match &a.ws.active().content {
            Content::Manager(m) => (m.sel, m.mine, m.my_view(), m.searching),
            _ => panic!("Boards Manager is not active"),
        };
        click_text(&mut a, "Arduino UNO R3");
        assert_eq!(manager(&mut a).0, 1, "list row click selects the board");
        click_text(&mut a, "[A] Browse All Platform Boards");
        assert!(!manager(&mut a).2);
        assert!(
            frame(&mut a)
                .join("\n")
                .contains("Boards Manager · All Platforms")
        );
        click_text(&mut a, "[A] My Boards");
        assert!(manager(&mut a).2);
        {
            // Search loads the platform catalog in the background.
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let _guard = rt.enter();
            click_text(&mut a, "[/] Search Any Board");
            assert!(manager(&mut a).3, "search opens the full catalog");
            click_text(&mut a, "[A] My Boards");
        }
        assert!(manager(&mut a).2, "[A] returns from search to My Boards");
        frame(&mut a);
        // [D] in the footer forgets the board; its core was never installed,
        // so there is nothing to uninstall.
        click_text(&mut a, "Arduino UNO R3");
        click_text(&mut a, "[D] Remove Board");
        assert!(a.overlays.is_empty());
        let saved = lowlvl_core::my_boards::MyBoards::load(&d.path().join("config/my-boards.toml"));
        assert_eq!(saved.boards.len(), 1);
        assert!(frame(&mut a).join("\n").contains("My Boards (1)"));
        // Enter on a board whose core is missing asks before installing it.
        click_text(&mut a, "[Enter] Select / Install Core");
        assert!(
            matches!(a.overlays.last(), Some(Overlay::Install { title, .. }) if title.contains("esp32:esp32")),
            "{:?}",
            a.overlays.last().map(|_| ())
        );
        click_text(&mut a, "[N] No, Cancel");
        assert!(a.overlays.is_empty());
        click_text(&mut a, "[C] Clean Storage");
        assert!(matches!(a.overlays.last(), Some(Overlay::Storage)));
        assert_eq!(a.desk.storage.keep, ["esp32s3"]);
    }

    #[test]
    fn plugging_a_board_installs_only_its_core_adds_or_restores() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.paths.as_mut().unwrap().portable_root = Some(d.path().into());
        a.overlays.clear();
        a.offline = false;
        let mine =
            || lowlvl_core::my_boards::MyBoards::load(&d.path().join("config/my-boards.toml"));
        // Core missing: one prompt naming the single platform and the cache clean.
        a.board_plugged(
            Some("XIAO-ESP32-C6".into()),
            "esp32:esp32:XIAO_ESP32C6",
            "/dev/cu.usbmodem1",
        );
        match a.overlays.last() {
            Some(Overlay::Install { title, body, .. }) => {
                assert!(
                    title.starts_with(
                        "Detected XIAO-ESP32-C6. Install required core (esp32:esp32, "
                    ) && title.ends_with("and auto-clean installer cache?"),
                    "{title}"
                );
                assert!(
                    body.iter()
                        .any(|(_, v)| v.contains("arduino-cli cache clean"))
                );
            }
            _ => panic!("no prompt"),
        }
        click_text(&mut a, "[N] No, Cancel");
        assert!(a.overlays.is_empty() && mine().boards.is_empty());
        a.board_plugged(
            Some("XIAO-ESP32-C6".into()),
            "esp32:esp32:XIAO_ESP32C6",
            "/dev/cu.usbmodem1",
        );
        assert!(
            a.overlays.is_empty(),
            "a declined board is not asked again this session"
        );
        // Core installed: only asks to save it, with an Add button.
        let tools = d.path().join("arduino-data/packages/esp32");
        std::fs::create_dir_all(tools.join("hardware/esp32/4.0.0")).unwrap();
        std::fs::create_dir_all(tools.join("tools/esp32s3-libs/4.0.0")).unwrap();
        a.board_plugged(
            Some("XIAO-ESP32-S3".into()),
            "esp32:esp32:XIAO_ESP32S3",
            "/dev/cu.usbmodem2",
        );
        assert!(frame(&mut a).join("\n").contains("[Y] Yes, Add"));
        click_text(&mut a, "[Y] Yes, Add");
        assert!(mine().contains("esp32:esp32:XIAO_ESP32S3"));
        a.board_plugged(
            Some("XIAO-ESP32-S3".into()),
            "esp32:esp32:XIAO_ESP32S3",
            "/dev/cu.usbmodem2",
        );
        assert!(a.overlays.is_empty(), "known boards are quiet");
        // A chip whose SDK was pruned offers to restore it.
        a.desk.declined.clear();
        lowlvl_engine::storage::record_pruned(
            &d.path().join("config/pruned.toml"),
            &["esp32:esp32@4.0.0".to_string()].into(),
        )
        .unwrap();
        a.board_plugged(
            Some("XIAO-ESP32-C6".into()),
            "esp32:esp32:XIAO_ESP32C6",
            "/dev/cu.usbmodem1",
        );
        assert!(
            matches!(a.overlays.last(), Some(Overlay::Install { title, .. }) if title.contains("Restore the pruned esp32c6 SDK (esp32:esp32@4.0.0")),
        );
    }

    #[test]
    fn mouse_down_on_plotter_legend_and_mode() {
        use crate::views::serial::PlotView;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.config.plotter_mode = PlotModeT::Minimal;
        let mut p = PlotView::new("/dev/cu.test");
        for _ in 0..40 {
            p.feed(b"sin:0.5 cos:0.25\n");
        }
        a.open_window(
            WindowKey::Plot("/dev/cu.test".into()),
            Content::Plot(Box::new(p)),
        );
        frame(&mut a);
        let hit = match &a.ws.active().content {
            Content::Plot(v) => v.channel_hits.first().copied(),
            _ => None,
        }
        .expect("legend entries are clickable");
        left_down(&mut a, hit.x, hit.y);
        assert!(matches!(&a.ws.active().content, Content::Plot(v) if v.hidden & 1 == 1));
        left_down(&mut a, hit.x, hit.y);
        assert!(matches!(&a.ws.active().content, Content::Plot(v) if v.hidden == 0));
        let body = match &a.ws.active().content {
            Content::Plot(v) => v.body,
            _ => unreachable!(),
        };
        left_down(&mut a, body.x + 1, body.y);
        assert!(matches!(a.overlays.last(), Some(Overlay::Prefs { .. })));
        assert_eq!(
            a.desk.prefs.group, 2,
            "plot header opens Braille Plotter settings"
        );
    }

    #[test]
    fn plotter_wheel_zoom_never_blanks_the_canvas() {
        use crate::views::serial::PlotView;
        use ratatui::crossterm::event::{MouseEvent, MouseEventKind};
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.config.plotter_mode = PlotModeT::Advanced;
        a.config.studio.trigger = "Auto".into();
        a.config.studio.wheel = true;
        let mut p = PlotView::new("/dev/cu.test");
        // `x` stops printing halfway: its newest samples are NaN padding.
        for i in 0..400 {
            p.feed(format!("x:{} y:2\n", i % 5).as_bytes());
        }
        for _ in 0..400 {
            p.feed(b"y:2\n");
        }
        a.open_window(
            WindowKey::Plot("/dev/cu.test".into()),
            Content::Plot(Box::new(p)),
        );
        frame(&mut a);
        let body = match &a.ws.active().content {
            Content::Plot(v) => v.body,
            _ => unreachable!(),
        };
        let scroll = |a: &mut App, kind, column, shift: bool| {
            a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
                kind,
                column,
                row: body.y + body.height / 2,
                modifiers: if shift {
                    KeyModifiers::SHIFT
                } else {
                    KeyModifiers::NONE
                },
            })))
        };
        let right = body.right() - 3;
        for i in 0..300 {
            scroll(&mut a, MouseEventKind::ScrollUp, right, false);
            if i % 4 == 3 {
                frame(&mut a);
            }
        }
        let text = frame(&mut a).join("\n");
        for part in [
            "[Reset]",
            "40.00×",
            "Min",
            "No samples in zoomed range",
            "lowlvl-cli v",
        ] {
            assert!(text.contains(part), "missing {part:?}:\n{text}");
        }
        // Shift + wheel (sent as horizontal scrolling by macOS terminals)
        // zooms Y and locks it; the chart stays.
        for _ in 0..3 {
            scroll(&mut a, MouseEventKind::ScrollLeft, body.x + 20, true);
        }
        let text = frame(&mut a).join("\n");
        assert!(text.contains("Lock Y") && text.contains("Min"), "{text}");
        // Double-click resets zoom and brings the waveform back.
        let r = (body.x + 20, body.y + body.height / 2);
        for _ in 0..2 {
            a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left),
                column: r.0,
                row: r.1,
                modifiers: KeyModifiers::NONE,
            })));
        }
        let text = frame(&mut a).join("\n");
        assert!(
            text.contains("1.00×") && !text.contains("No samples in zoomed range"),
            "{text}"
        );
    }

    #[test]
    fn resize_and_focus_reassert_mouse_capture() {
        use ratatui::crossterm::event::Event as E;
        assert!(crate::resets_modes(&AppEvent::Term(E::Resize(80, 24))));
        assert!(crate::resets_modes(&AppEvent::Term(E::FocusGained)));
        assert!(!crate::resets_modes(&AppEvent::Term(E::FocusLost)));
    }

    #[test]
    fn mouse_hover_follows_z_order_and_leaves_keyboard_focus_alone() {
        use ratatui::crossterm::event::{MouseEvent, MouseEventKind};
        use ratatui::style::Modifier;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(152, 42)).unwrap();
        let mv = |a: &mut App, column, row| {
            a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
                kind: MouseEventKind::Moved,
                column,
                row,
                modifiers: KeyModifiers::NONE,
            })))
        };
        term.draw(|f| a.render(f)).unwrap();
        a.dirty = false;
        let sel = a.home_sel;
        // A workspace tab lights up; moving within it costs no redraw.
        let tab = a.desk.tabs[1].0;
        mv(&mut a, tab.x + 1, tab.y);
        assert!(a.dirty);
        assert_eq!(a.desk.hovered.map(|h| h.rect), Some(tab));
        a.dirty = false;
        mv(&mut a, tab.x + 2, tab.y);
        assert!(!a.dirty, "same control must not redraw");
        term.draw(|f| a.render(f)).unwrap();
        let cell = &term.backend().buffer()[(tab.x + 1, tab.y)];
        assert!(cell.modifier.contains(Modifier::UNDERLINED));
        // A Home card: hover, not selection.
        let card = a.desk.home.iter().find(|(_, i)| *i != sel).unwrap().0;
        mv(&mut a, card.x + 1, card.y + 1);
        assert_eq!(a.desk.hovered.map(|h| h.rect), Some(card));
        assert_eq!(a.home_sel, sel, "hover must not move keyboard focus");
        // Empty space clears it.
        mv(&mut a, 151, 41);
        assert!(a.desk.hovered.is_none());
        // A popup: what is behind it is dead, its own buttons are live.
        a.overlays.push(Overlay::Confirm {
            title: "Quit".into(),
            body: "Unsaved changes.".into(),
            kind: crate::overlays::ConfirmKind::QuitDirty,
        });
        term.draw(|f| a.render(f)).unwrap();
        let popup = *a.desk.hover.layers.last().unwrap();
        mv(&mut a, tab.x + 1, tab.y);
        assert!(a.desk.hovered.is_none(), "tabs behind a popup stay dark");
        let yes = (popup.x + 3, popup.bottom() - 1);
        mv(&mut a, yes.0, yes.1);
        let hit = a.desk.hovered.expect("popup button");
        assert_eq!(hit.layer, a.desk.hover.layers.len() as u16);
        assert_eq!(a.pointer_shape(yes.0, yes.1), crate::Pointer::Hand);
        // The desktop's pointer-left event clears hover.
        mv(&mut a, u16::MAX, u16::MAX);
        assert!(a.desk.hovered.is_none());
        // Closing the popup brings the workspace back.
        a.overlays.clear();
        term.draw(|f| a.render(f)).unwrap();
        mv(&mut a, tab.x + 1, tab.y);
        assert_eq!(a.desk.hovered.map(|h| h.rect), Some(tab));
        assert_eq!(a.pointer_shape(tab.x + 1, tab.y), crate::Pointer::Hand);
    }

    fn screen_text(a: &mut App, w: u16, h: u16) -> String {
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        term.draw(|f| a.render(f)).unwrap();
        let buf = term.backend().buffer();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn plotter_baud_cards_sit_below_plot_mode_and_only_enter_mutates() {
        use lowlvl_core::config::BaudMatch;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.settings(2);
        let rows: Vec<String> = a.settings_rows().into_iter().map(|(_, k, _)| k).collect();
        assert_eq!(
            rows[..3],
            ["Plotter mode", "Baud rate match", "Plotter baud rate"]
        );
        assert!(
            a.desk.prefs.tree,
            "Preferences opens on the Settings sidebar"
        );
        let sel = |a: &App| match a.overlays.last() {
            Some(Overlay::Prefs { sel }) => *sel,
            _ => usize::MAX,
        };
        let before = a.config.clone();
        // ←/→ only move focus between the sidebar and the cards
        press(&mut a, KeyCode::Right, KeyModifiers::NONE);
        assert!(!a.desk.prefs.tree);
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(sel(&a), 1);
        for _ in 0..3 {
            press(&mut a, KeyCode::Right, KeyModifiers::NONE);
        }
        press(&mut a, KeyCode::Left, KeyModifiers::NONE);
        assert!(a.desk.prefs.tree);
        assert_eq!(a.config, before, "arrow keys never change a value");
        press(&mut a, KeyCode::Right, KeyModifiers::NONE);
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        // Enter / Space toggle Baud rate match
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(a.config.plotter.baud_match, BaudMatch::Manual);
        press(&mut a, KeyCode::Char(' '), KeyModifiers::NONE);
        assert_eq!(a.config.plotter.baud_match, BaudMatch::Auto);
        // cycling the rate while in Auto flips to Manual
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(a.config.plotter.baud_rate, 230_400);
        assert_eq!(a.config.plotter.baud_match, BaudMatch::Manual);
        let text = screen_text(&mut a, 120, 40);
        assert!(text.contains("Baud rate match"), "{text}");
        assert!(text.contains("[ Manual ]"), "{text}");
        assert!(text.contains("[ 230400 ]"), "{text}");
        // auto-saved
        let b = app(d.path());
        assert_eq!(b.config.plotter.baud_match, BaudMatch::Manual);
        assert_eq!(b.config.plotter.baud_rate, 230_400);
    }

    #[test]
    fn auto_baud_follows_serial_begin_and_manual_choice_locks_it() {
        use lowlvl_core::config::BaudMatch;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.config.serial.default_baud = 921_600;
        assert_eq!(a.effective_baud(), 921_600, "no sketch: the default");
        a.open_window(
            WindowKey::Untitled(77),
            Content::Editor(Box::new(Editor::from_text(
                Some(d.path().join("SineAndCosinePlot.ino")),
                "// Serial.begin(921600);\nvoid setup() {\n  Serial.begin(115200);\n}\n",
            ))),
        );
        assert_eq!(a.sketch_baud(), Some(115_200));
        assert_eq!(a.effective_baud(), 115_200, "Serial.begin wins in Auto");
        a.config.plotter.baud_match = BaudMatch::Manual;
        a.config.plotter.baud_rate = 57_600;
        assert_eq!(a.effective_baud(), 57_600);
        a.config.plotter.baud_match = BaudMatch::Auto;
        // picking the detected rate keeps Auto; any other locks Manual
        a.set_baud("/dev/null-test-port", "115200");
        assert_eq!(a.config.plotter.baud_match, BaudMatch::Auto);
        a.set_baud("/dev/null-test-port", "9600");
        assert_eq!(a.config.plotter.baud_match, BaudMatch::Manual);
        assert_eq!(a.config.plotter.baud_rate, 9600);
    }

    #[test]
    fn garbled_stream_shows_banner_and_plot_header_shows_link() {
        use crate::views::serial::{PlotView, SerialView};
        use lowlvl_core::config::LineEnding;
        use lowlvl_core::keymap::OPTION_MODIFIER;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        let noise: Vec<u8> = (0..4000u32)
            .map(|i| [0x80, 0xfe, 0x00, b'x', 0xf8, 0x06, 0xc0][i as usize % 7])
            .collect();
        let mut v = SerialView::new(
            "/dev/cu.test",
            921_600,
            lowlvl_core::serial::Filters::default(),
            LineEnding::Nl,
            2_000,
        );
        v.suggest = 115_200;
        v.feed(&noise);
        assert!(v.garbled());
        assert!(v.len() <= 2_000, "ring stays bounded");
        a.open_window(
            WindowKey::Serial("/dev/cu.test".into()),
            Content::Serial(Box::new(v)),
        );
        let text = screen_text(&mut a, 140, 30);
        assert!(
            text.contains(&format!(
                "Garbled serial data at 921600 baud — likely baud mismatch. [{OPTION_MODIFIER}+B] Switch to 115200"
            )),
            "{text}"
        );
        let mut p = PlotView::new("/dev/cu.test");
        p.baud = 115_200;
        for i in 0..50 {
            let x = f64::from(i) / 8.0;
            p.feed(format!("sin:{:.3} cos:{:.3}\r\n", x.sin(), x.cos()).as_bytes());
        }
        assert!(!p.garbled());
        a.open_window(
            WindowKey::Plot("/dev/cu.test".into()),
            Content::Plot(Box::new(p)),
        );
        for mode in [PlotModeT::Minimal, PlotModeT::Advanced] {
            a.config.plotter_mode = mode.clone();
            let text = screen_text(&mut a, 140, 30);
            assert!(text.contains("/dev/cu.test @ 115200 baud (Auto)"), "{text}");
            assert!(
                if mode == PlotModeT::Advanced {
                    text.contains("[F3] Baud")
                } else {
                    text.contains(&format!("[{OPTION_MODIFIER}+B] Baud"))
                },
                "{text}"
            );
            assert!(
                text.contains(&format!("[{OPTION_MODIFIER}+M] Mode: {mode:?}")),
                "{text}"
            );
        }
        a.config.plotter_mode = PlotModeT::Minimal;
        let text = screen_text(&mut a, 140, 30);
        assert!(text.contains("sin") && text.contains("cos"), "{text}");
        // Alt/Opt+M toggles the mode from the plotter
        press(&mut a, KeyCode::Char('m'), KeyModifiers::ALT);
        assert_eq!(a.config.plotter_mode, PlotModeT::Advanced);
    }

    #[test]
    fn advanced_cursor_b_and_baud_are_separate_and_option_m_is_saved() {
        use crate::views::serial::PlotView;
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.config.plotter_mode = PlotModeT::Advanced;
        let mut p = PlotView::new("/dev/cu.test");
        p.feed(b"sin:0.5 cos:0.25\n");
        a.open_window(
            WindowKey::Plot("/dev/cu.test".into()),
            Content::Plot(Box::new(p)),
        );
        press(&mut a, KeyCode::Char('b'), KeyModifiers::ALT);
        assert!(a.overlays.is_empty());
        press(&mut a, KeyCode::F(3), KeyModifiers::NONE);
        assert!(
            matches!(
                a.overlays.last(),
                Some(Overlay::Picker {
                    kind: crate::overlays::PickerKind::Baud(_),
                    ..
                })
            ),
            "F3 opens the baud picker in the Plotter"
        );
        a.overlays.clear();
        press(&mut a, KeyCode::Char('m'), KeyModifiers::ALT);
        assert_eq!(a.config.plotter_mode, PlotModeT::Minimal);
        assert_eq!(
            app(d.path()).config.plotter_mode,
            PlotModeT::Minimal,
            "saved"
        );
    }

    #[test]
    fn terminal_releases_do_not_repeat_actions() {
        use ratatui::crossterm::event::KeyEventKind::{Press, Release, Repeat};
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.home_sel = 0;
        for (kind, expected) in [(Press, 1), (Release, 1), (Repeat, 2), (Release, 2)] {
            let key = KeyEvent::new_with_kind(KeyCode::Down, KeyModifiers::NONE, kind);
            a.handle_event(AppEvent::Term(Event::Key(key)));
            assert_eq!(a.home_sel, expected);
        }
    }

    #[test]
    fn theme_preview_cancel_export_and_persist() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        let previous = a.pal.theme.name.clone();
        a.dispatch(Action::ThemePicker);
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        assert_ne!(a.pal.theme.name, previous);
        assert_eq!(a.ws.len(), 1);
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(a.pal.theme.name, previous);
        a.dispatch(Action::ThemePicker);
        press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
        for ch in "#123456".chars() {
            press(&mut a, KeyCode::Char(ch), KeyModifiers::NONE);
        }
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        let paths = a.paths.as_ref().unwrap();
        assert_eq!(Config::load(&paths.config_file()).config.theme, "Custom");
        assert!(
            std::fs::read_to_string(paths.themes_dir().join("custom.toml"))
                .unwrap()
                .contains("#123456")
        );
        assert_eq!(
            a.pal.bg_color(Slot::UiBg),
            ratatui::style::Color::Rgb(18, 52, 86)
        );
    }
    #[test]
    fn telemetry_cycle_persists() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        use lowlvl_core::config::TelemetryStyle::*;
        for expected in [Numbers, Off, Bar] {
            a.dispatch(Action::CycleTelemetry);
            assert_eq!(
                Config::load(&a.paths.as_ref().unwrap().config_file())
                    .config
                    .telemetry_style,
                expected
            );
        }
    }
    #[test]
    fn workspace_and_panel_history() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        assert_eq!(lowlvl_core::config::Config::default().editor.tab_width, 2);
        a.open_window(
            WindowKey::Untitled(1),
            Content::Editor(Box::new(Editor::from_text(None, "int x;"))),
        );
        press(&mut a, KeyCode::Char('6'), KeyModifiers::CONTROL);
        assert_eq!(a.tab_number(), 6);
        press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        a.open_window(
            WindowKey::Plot("test".into()),
            Content::Plot(Box::new(crate::views::serial::PlotView::new("test"))),
        );
        a.ws.focus(2);
        a.overlays.clear();
        a.settings(2);
        press(&mut a, KeyCode::Char('4'), KeyModifiers::CONTROL);
        assert_eq!(a.tab_number(), 4);
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(a.tab_number(), 6);
        assert_eq!(a.desk.prefs.group, 2);
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(a.tab_number(), 2);
    }
    #[test]
    fn settings_section_back_reaches_editor_then_home() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.overlays.clear();
        a.open_window(
            WindowKey::Untitled(1),
            Content::Editor(Box::new(Editor::from_text(None, ""))),
        );
        press(&mut a, KeyCode::Char('6'), KeyModifiers::CONTROL);
        a.screen = Rect::new(0, 0, 152, 42);
        a.settings_click(6, 12);
        assert_eq!(a.desk.prefs.group, 2);
        for n in [6, 2, 1] {
            press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
            assert_eq!(a.tab_number(), n);
        }
    }
    #[test]
    fn back_stack_preserves_views_and_home_focus() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        a.home_sel = 3;
        a.open_window(WindowKey::Doctor, Content::Doctor(Default::default()));
        a.open_window(
            WindowKey::Manager("boards"),
            Content::Manager(Box::new(ManagerView::new(
                crate::views::manager::ManagerKind::Boards,
            ))),
        );
        a.open_window(
            WindowKey::Untitled(1),
            Content::Editor(Box::new(Editor::from_text(None, "int n;"))),
        );
        a.dispatch(Action::ThemePicker);
        for idx in [3, 2, 1, 0, 0] {
            press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
            assert_eq!(a.ws.active_index(), idx);
        }
        assert_eq!(a.home_sel, 3);
        assert_eq!(a.ws.len(), 4);
    }
    #[tokio::test]
    async fn host_plot_follows_stdout_and_back_keeps_running() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        let job = a.start_job("Run", "Run".into()).unwrap();
        for (text, error) in [("x=2 y:3", false), ("oops:4", true)] {
            a.job_message(crate::msg::JobMsg::Line {
                job: job.id,
                text: text.into(),
                error,
            });
        }
        press(&mut a, KeyCode::Char('4'), KeyModifiers::CONTROL);
        let Content::Plot(p) = &a.ws.active().content else {
            panic!("plot expected");
        };
        assert!((33..=41).contains(&a.tick_interval().as_millis()));
        assert_eq!(p.data.latest(), vec![("x", Some(2.)), ("y", Some(3.))]);
        press(&mut a, KeyCode::Char('1'), KeyModifiers::NONE);
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        assert!(a.job.is_some() && matches!(a.ws.active().content, Content::Output(_)));
    }
    #[test]
    fn close_on_home_is_a_strict_no_op() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        open_output(&mut a, "Build");
        a.ws.focus(1);
        press(&mut a, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(a.ws.len(), 2, "Home and Build both still open");
        assert_eq!(a.ws.active_index(), 0);
        assert!(!a.quit);
        assert!(a.overlays.is_empty());
    }

    #[test]
    fn close_on_window_two_returns_to_home() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        open_output(&mut a, "Build");
        open_output(&mut a, "Doctor");
        open_output(&mut a, "Tests");
        a.ws.focus(2);
        press(&mut a, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(a.ws.active_index(), 0, "focus is back on Home");
        assert_eq!(a.ws.len(), 3);
        // the windows after it moved down one number
        assert_eq!(a.ws.windows()[1].content.title(), "Doctor");
        assert_eq!(a.ws.windows()[2].content.title(), "Tests");
        // closing the last window also lands on Home, not on its neighbour
        a.ws.focus(3);
        press(&mut a, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(a.ws.active_index(), 0);
        assert!(!a.quit);
    }

    #[test]
    fn unsaved_editor_asks_before_closing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.cpp");
        std::fs::write(&file, "int x;\n").unwrap();
        let mut a = app(dir.path());
        let mut e = crate::editor::Editor::open(&file).unwrap();
        e.insert_char('y');
        a.open_window(WindowKey::File(file), Content::Editor(Box::new(e)));
        press(&mut a, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(a.ws.len(), 2, "not closed yet");
        assert!(matches!(
            a.overlays.last(),
            Some(Overlay::Confirm {
                kind: ConfirmKind::CloseDirty(_),
                ..
            })
        ));
        press(&mut a, KeyCode::Char('n'), KeyModifiers::NONE);
        assert_eq!(a.ws.len(), 2);
        assert!(
            a.active_editor()
                .unwrap()
                .title()
                .starts_with("Untitled-1.ino")
        );
    }

    #[test]
    fn every_window_renders_at_any_terminal_size() {
        use crate::views::serial::{PlotView, SerialView};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.ino");
        // long lines, tabs, wide and combining characters
        std::fs::write(
            &file,
            format!(
                "void setup() {{\n\tSerial.println(\"漢字 é ✓\");\n}}\n// {}\n",
                "x".repeat(500)
            ),
        )
        .unwrap();
        let mut a = app(dir.path());
        open_output(&mut a, "Build");
        let e = crate::editor::Editor::open(&file).unwrap();
        a.open_window(WindowKey::File(file), Content::Editor(Box::new(e)));
        let mut serial = SerialView::new("p", 115_200, Default::default(), Default::default(), 100);
        serial.feed(b"\xff\xfe not utf-8 \x1b[2J\r\n12 34\n");
        a.open_window(
            WindowKey::Serial("p".into()),
            Content::Serial(Box::new(serial)),
        );
        let mut plot = PlotView::new("p");
        plot.feed(b"a:1 b:2\na:3 b:-4\n");
        a.open_window(WindowKey::Plot("p".into()), Content::Plot(Box::new(plot)));
        for (w, h) in [
            (1, 1),
            (2, 2),
            (8, 3),
            (20, 5),
            (40, 10),
            (80, 24),
            (300, 100),
        ]
        .into_iter()
        .chain(
            (20..64)
                .step_by(4)
                .flat_map(|w| (4..24).step_by(2).map(move |h| (w, h))),
        ) {
            for n in 1..=a.ws.len() {
                a.ws.focus(n);
                let backend = ratatui::backend::TestBackend::new(w, h);
                let mut t = ratatui::Terminal::new(backend).unwrap();
                // Inspect the rendered frame. Backends skip continuation cells of wide glyphs.
                let frame = t.draw(|f| a.render(f)).unwrap();
                let cells = &frame.buffer.content;
                if !cfg!(target_os = "macos") {
                    assert!(
                        !cells
                            .iter()
                            .map(|c| c.symbol())
                            .collect::<String>()
                            .contains("Cmd+")
                    );
                }
                assert!(
                    cells
                        .iter()
                        .all(|c| matches!(c.bg, ratatui::style::Color::Rgb(..))
                            && matches!(c.fg, ratatui::style::Color::Rgb(..)))
                );
            }
        }
    }

    #[test]
    fn panning_a_trace_whose_old_events_were_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        for t in [1000, 1100] {
            assert!(
                a.desk
                    .rtos
                    .timeline
                    .feed(&format!("lowlvl:trace {t} in task{t}"))
            );
        }
        // zoomed while the trace still reached back to 0
        a.desk.rtos.view = Some((0.0, 900.0));
        a.trace_pan(0.25);
        assert_eq!(a.desk.rtos.view, None);
        a.desk.rtos.view = Some((1000.0, 1040.0));
        a.trace_pan(0.25);
        assert_eq!(a.desk.rtos.view, Some((1010.0, 1050.0)));
        for _ in 0..9 {
            a.trace_pan(0.25);
        }
        assert_eq!(a.desk.rtos.view, Some((1060.0, 1100.0)));
    }

    #[test]
    fn an_rtos_project_needs_a_build_before_clangd_can_judge_it() {
        use lowlvl_core::project_mode::RtosKind;
        use lowlvl_core::rtos::Catalog;
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        assert_eq!(a.missing_database(), None);
        let board = Catalog::bundled().get("freertos_posix").unwrap();
        lowlvl_engine::rtos::create_project(dir.path(), "sim", RtosKind::Freertos, board, false)
            .unwrap();
        lowlvl_engine::cpp::create_cmake_project(dir.path(), "hello", "c++20", false).unwrap();
        for (name, before) in [("sim", Some(true)), ("hello", Some(false))] {
            let root = dir.path().join(name);
            let (project, _) = lowlvl_engine::project::Project::detect(&root).unwrap();
            a.env_name = None;
            a.project = Some(project);
            assert_eq!(a.missing_database(), before, "{name}");
            let build = root.join("build/debug");
            std::fs::create_dir_all(&build).unwrap();
            std::fs::write(build.join("compile_commands.json"), "[]").unwrap();
            assert_eq!(a.missing_database(), None, "{name}");
        }
    }

    #[tokio::test]
    async fn guided_learning_opens_a_lesson_as_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.overlays.clear();
        a.dispatch(Action::GuidedLearning);
        let text = screen_text(&mut a, 100, 30);
        assert!(text.contains("0 of 21 completed"), "{text}");
        assert!(text.contains("0.1") && text.contains("Choose Your Lab"));
        a.overlays.clear();
        a.start_lesson_in("1-1-blink", dir.path());
        let root = dir.path().join("lowlvl-learn/1-1-blink");
        assert!(root.join("1-1-blink.ino").is_file());
        assert_eq!(
            a.project.as_ref().unwrap().root.canonicalize().unwrap(),
            root.canonicalize().unwrap()
        );
        assert!(
            a.status
                .as_ref()
                .unwrap()
                .0
                .contains("/wiki/learn/1-1-blink/")
        );
        let file = crate::learn::progress_file(a.paths.as_ref().unwrap());
        let saved = crate::learn::Progress::load(&file).unwrap();
        assert_eq!(saved.active.unwrap().lesson, "1-1-blink");
    }

    #[tokio::test]
    async fn every_tool_and_dialog_renders_at_any_size() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.ino");
        std::fs::write(&file, "void setup() {}\nvoid loop() {}\n").unwrap();
        let mut failed = Vec::new();
        for action in [
            Action::CommandPalette,
            Action::OpenExample,
            Action::NewProject,
            Action::SaveAs,
            Action::Preferences,
            Action::Find,
            Action::Replace,
            Action::GotoLine,
            Action::RtosManager,
            Action::CppToolchain,
            Action::LibraryManager,
            Action::BoardsManager,
            Action::SelectBoardPort,
            Action::MemoryInspector,
            Action::Doctor,
            Action::GuidedLearning,
            Action::ThemePicker,
            Action::ThemeCreator,
            Action::KeyHelp,
            Action::Reference,
            Action::About,
            Action::ProjectMode,
            Action::ToggleDiagnosticsDrawer,
        ] {
            let mut a = app(dir.path());
            a.overlays.clear();
            let e = crate::editor::Editor::open(&file).unwrap();
            a.open_window(WindowKey::File(file.clone()), Content::Editor(Box::new(e)));
            a.dispatch(action);
            for w in (19..64).step_by(8).chain([80, 125]) {
                for h in (3..30).step_by(2).chain([42]) {
                    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        screen_text(&mut a, w, h)
                    }));
                    if ok.is_err() {
                        failed.push((action, w, h));
                    }
                }
            }
        }
        assert!(failed.is_empty(), "{} failed: {failed:?}", failed.len());
    }

    #[test]
    fn cmd_chords_follow_the_platform() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        open_output(&mut a, "Build");
        press(&mut a, KeyCode::Char('w'), KeyModifiers::SUPER);
        if cfg!(target_os = "macos") {
            assert_eq!(a.ws.len(), 1, "Cmd+W closes on macOS");
        } else {
            assert_eq!(a.ws.len(), 2, "Cmd is not bound elsewhere");
        }
    }

    #[test]
    fn update_restart_waits_one_second_and_triggers_once() {
        let start = Instant::now();
        let mut trigger = RestartTrigger::default();
        trigger.schedule(start);

        assert!(trigger.pending());
        assert!(!trigger.advance(start + Duration::from_millis(999)));
        assert!(trigger.advance(start + Duration::from_secs(1)));
        assert!(!trigger.pending());
        assert!(!trigger.advance(start + Duration::from_secs(2)));
    }

    #[test]
    fn cpp_mode_badge_breakpoints_and_mode_override() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        let main =
            lowlvl_engine::cpp::create_cmake_project(d.path(), "demo", "c++20", false).unwrap();
        a.open_path(main.clone());
        let s = screen_text(&mut a, 152, 42);
        assert!(s.contains("[Mode: C++20 · CMake]"), "{s}");
        // C/C++ never needs a board for ▶ Run.
        assert!(a.run_available());
        let main = a.ws.active().content_path().unwrap();
        // F9 toggles a gutter breakpoint on the cursor line.
        press(&mut a, KeyCode::F(9), KeyModifiers::NONE);
        assert_eq!(
            crate::debugger::gutter_lines(&a.desk.breakpoints, Some(&main)),
            [0]
        );
        assert!(screen_text(&mut a, 152, 42).contains("●"));
        press(&mut a, KeyCode::F(9), KeyModifiers::NONE);
        assert!(a.desk.breakpoints.is_empty());
        // A gutter click toggles one too.
        let lines = frame(&mut a);
        let (x, y) = find(&lines, "  1 ");
        left_down(&mut a, x, y);
        assert!(!a.desk.breakpoints.is_empty(), "click at {x},{y}");
        // Stepping without a session only explains itself.
        a.dispatch(Action::DebugStepOver);
        assert!(a.desk.debug.is_none());
        // The badge opens the mode picker; the choice is saved in lowlvl.toml.
        click_text(&mut a, "[Mode: C++20");
        assert!(matches!(
            a.overlays.last(),
            Some(Overlay::Picker {
                kind: crate::overlays::PickerKind::Mode,
                ..
            })
        ));
        for c in "Zephyr".chars() {
            press(&mut a, KeyCode::Char(c), KeyModifiers::NONE);
        }
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        let toml = std::fs::read_to_string(d.path().join("demo/lowlvl.toml")).unwrap();
        assert!(
            toml.contains("mode = \"rtos\"") && toml.contains("rtos = \"zephyr\""),
            "{toml}"
        );
        assert!(screen_text(&mut a, 152, 42).contains("[Mode: Zephyr"));
        // Auto-detect removes the override again.
        a.apply_mode("auto");
        let toml = std::fs::read_to_string(d.path().join("demo/lowlvl.toml")).unwrap();
        assert!(
            !toml.contains("mode =") && !toml.contains("rtos ="),
            "{toml}"
        );
        lowlvl_core::manifest::Manifest::parse(&toml).unwrap();
    }

    #[test]
    fn rtos_manager_panels_kernel_config_and_wizard() {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        let board = lowlvl_core::rtos::Catalog::bundled()
            .get("freertos_posix")
            .unwrap();
        let main = lowlvl_engine::rtos::create_project(
            d.path(),
            "sim",
            lowlvl_core::project_mode::RtosKind::Freertos,
            board,
            false,
        )
        .unwrap();
        a.open_path(main);
        assert!(screen_text(&mut a, 152, 42).contains("[Mode: FreeRTOS"));
        assert!(a.run_available());
        press(&mut a, KeyCode::Char('R'), KeyModifiers::ALT);
        assert!(matches!(a.overlays.last(), Some(Overlay::Rtos)));
        let s = screen_text(&mut a, 152, 42);
        for part in [
            "[3: RTOS]",
            "[Board Catalog]",
            "[Trace Timeline]",
            "XIAO ESP32-C6",
        ] {
            assert!(s.contains(part), "missing {part}\n{s}");
        }
        assert_eq!(a.tab_number(), 5);
        // Panels by click and by key.
        click_text(&mut a, "[Kernel Config]");
        assert_eq!(a.desk.rtos.panel, crate::rtos_ui::Panel::Kernel);
        let s = screen_text(&mut a, 152, 42);
        assert!(
            s.contains("FreeRTOSConfig.h") && s.contains("Tick rate"),
            "{s}"
        );
        // Toggle the first boolean field and see it saved.
        let cfg = d.path().join("sim/include/FreeRTOSConfig.h");
        let before = std::fs::read_to_string(&cfg).unwrap();
        let i = lowlvl_core::rtos::freertos::FIELDS
            .iter()
            .position(|f| f.kind == lowlvl_core::rtos::freertos::FieldKind::Bool)
            .unwrap();
        a.desk.rtos.sel = i;
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert_ne!(std::fs::read_to_string(&cfg).unwrap(), before);
        // Live task data from program output.
        a.rtos_feed_line(
            "lowlvl:task name=sensor state=blocked prio=3 stack=1000 used=950 cpu=4.0",
        );
        press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
        assert_eq!(a.desk.rtos.panel, crate::rtos_ui::Panel::Tasks);
        assert!(screen_text(&mut a, 152, 42).contains("sensor"));
        // Small screens never panic on any panel.
        for _ in 0..7 {
            press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
            for (w, h) in [(40, 12), (60, 20), (200, 60)] {
                screen_text(&mut a, w, h);
            }
        }
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        assert!(a.overlays.is_empty());
        // Wizard: a QNX project on an MCU explains the MMU requirement.
        a.dispatch(Action::NewProject);
        for (text, kind) in [("RTOS", "NewRtos"), ("QNX", "NewBoard")] {
            for c in text.chars() {
                press(&mut a, KeyCode::Char(c), KeyModifiers::NONE);
            }
            press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
            assert!(
                matches!(a.overlays.last(), Some(Overlay::Picker { kind: k, .. }) if format!("{k:?}").starts_with(kind)),
                "expected {kind}"
            );
        }
        for c in "XIAO ESP32-C6".chars() {
            press(&mut a, KeyCode::Char(c), KeyModifiers::NONE);
        }
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert!(
            matches!(a.overlays.last(), Some(Overlay::Info { text, .. }) if text.contains("MMU"))
        );
    }
}

/// `/Users/me/Developer/x` → `~/Developer/x`.
pub fn tilde(p: &std::path::Path) -> String {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    if let Some(home) = home.filter(|h| !h.is_empty())
        && let Ok(rest) = p.strip_prefix(std::path::Path::new(&home))
    {
        return format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display());
    }
    p.display().to_string()
}
