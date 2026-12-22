// SPDX-License-Identifier: Apache-2.0
//! Integrated debugger drawer in Code Studio: gutter breakpoints (F9 or a
//! click), F5 Continue, F10 Step Over, F11 Step Into, Shift+F11 Step Out,
//! Shift+F5 Stop, and Locals / Watch / Call Stack / Registers tabs next to
//! the program's output. The engine side lives in `lowlvl_engine::debug`.

use crate::app::App;
use crate::style::Palette;
use crate::widgets::LineInput;
use lowlvl_core::theme::Slot;
use lowlvl_engine::debug::{Command, DebugEvent, DebugSession, Frame, Var};
use ratatui::Frame as Term;
use ratatui::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

/// Output lines kept in the drawer.
const OUTPUT_MAX: usize = 500;
/// Breakpoints per file (a sane cap, not a feature limit).
const BREAKPOINTS_MAX: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Starting,
    Running,
    Stopped(String),
    Exited(Option<i32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Continue,
    StepOver,
    StepInto,
    StepOut,
    Stop,
    Tab(usize),
    AddWatch,
    Close,
    Row(usize),
}

pub const TABS: [&str; 4] = ["Locals", "Watch", "Call Stack", "Registers"];

pub struct DebugUi {
    pub session: Option<DebugSession>,
    pub backend: String,
    pub program: PathBuf,
    pub state: State,
    pub frames: Vec<Frame>,
    pub frame_sel: usize,
    pub locals: Vec<Var>,
    pub registers: Vec<Var>,
    pub watches: Vec<String>,
    pub watch_values: BTreeMap<String, String>,
    pub output: VecDeque<(String, bool)>,
    pub tab: usize,
    /// Where execution stopped (file, 1-based line).
    pub location: Option<(PathBuf, u32)>,
    pub verified: BTreeMap<(PathBuf, u32), bool>,
    pub hits: Vec<(Rect, Btn)>,
    pub watch_input: Option<LineInput>,
    pub scroll: usize,
}

impl DebugUi {
    pub fn new(program: PathBuf, backend: &str) -> Self {
        Self {
            session: None,
            backend: backend.to_string(),
            program,
            state: State::Starting,
            frames: Vec::new(),
            frame_sel: 0,
            locals: Vec::new(),
            registers: Vec::new(),
            watches: Vec::new(),
            watch_values: BTreeMap::new(),
            output: VecDeque::new(),
            tab: 0,
            location: None,
            verified: BTreeMap::new(),
            hits: Vec::new(),
            watch_input: None,
            scroll: 0,
        }
    }

    pub fn running(&self) -> bool {
        !matches!(self.state, State::Exited(_))
    }

    pub fn stopped(&self) -> bool {
        matches!(self.state, State::Stopped(_))
    }

    fn push_output(&mut self, text: String, err: bool) {
        if self.output.len() >= OUTPUT_MAX {
            self.output.pop_front();
        }
        self.output.push_back((text, err));
    }

    /// Apply an engine event; returns a location to show in the editor.
    pub fn apply(&mut self, ev: DebugEvent) -> Option<(PathBuf, u32)> {
        match ev {
            DebugEvent::Started(b) => {
                self.backend = b;
                self.state = State::Starting;
            }
            DebugEvent::Running => {
                self.state = State::Running;
                self.location = None;
            }
            DebugEvent::Stopped { reason, frame } => {
                if !reason.is_empty() || !self.stopped() {
                    self.state = State::Stopped(if reason.is_empty() {
                        "paused".into()
                    } else {
                        reason.replace('-', " ")
                    });
                }
                if let Some(f) = frame
                    && let (Some(file), Some(line)) = (f.file, f.line)
                {
                    self.location = Some((file.clone(), line));
                    return Some((file, line));
                }
            }
            DebugEvent::Stack(frames) => {
                self.frame_sel = self.frame_sel.min(frames.len().saturating_sub(1));
                self.frames = frames;
            }
            DebugEvent::Locals(v) => self.locals = v,
            DebugEvent::Registers(v) => self.registers = v,
            DebugEvent::Watches(v) => {
                for w in v {
                    self.watch_values.insert(w.name, w.value);
                }
            }
            DebugEvent::Output(text, err) => self.push_output(text, err),
            DebugEvent::Breakpoints(list) => {
                for (f, l, ok) in list {
                    self.verified.insert((f, l), ok);
                }
            }
            DebugEvent::Error(e) => self.push_output(format!("✖ {e}"), true),
            DebugEvent::Exited(code) => {
                self.state = State::Exited(code);
                self.location = None;
                self.session = None;
            }
        }
        None
    }

    fn send(&self, c: Command) {
        if let Some(s) = &self.session {
            s.send(c);
        }
    }

    pub fn status(&self) -> String {
        match &self.state {
            State::Starting => format!("Starting {}…", self.backend),
            State::Running => "Running".into(),
            State::Stopped(r) => match &self.location {
                Some((f, l)) => format!(
                    "Paused ({r}) at {}:{l}",
                    f.file_name().map_or_else(
                        || f.display().to_string(),
                        |n| n.to_string_lossy().into_owned()
                    )
                ),
                None => format!("Paused ({r})"),
            },
            State::Exited(Some(c)) => format!("Exited with code {c}"),
            State::Exited(None) => "Ended".into(),
        }
    }
}

/// Breakpoints of `path` as 0-based lines for the gutter.
pub fn gutter_lines(bps: &BTreeMap<PathBuf, BTreeSet<u32>>, path: Option<&Path>) -> Vec<usize> {
    path.and_then(|p| bps.get(p))
        .map(|s| s.iter().map(|l| (*l as usize).saturating_sub(1)).collect())
        .unwrap_or_default()
}

impl App {
    /// Breakpoint lines of `path` (0-based) when the gutter shows them:
    /// C/C++ and RTOS sources, files with breakpoints, or while debugging.
    pub(crate) fn bp_lines(&self, path: Option<&Path>) -> Option<Vec<usize>> {
        let path = path?;
        let ext = path
            .extension()
            .map(|x| x.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let source = matches!(
            ext.as_str(),
            "c" | "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp" | "hxx" | "ino"
        );
        let show = self.desk.breakpoints.contains_key(path)
            || (source
                && (self.desk.debug.is_some()
                    || self.mode_info().mode != lowlvl_core::project_mode::ProjectMode::Arduino));
        show.then(|| gutter_lines(&self.desk.breakpoints, Some(path)))
    }

    pub(crate) fn debug_active(&self) -> bool {
        self.desk.debug.as_ref().is_some_and(|d| d.running())
    }

    /// Toggle a breakpoint on 1-based `line` of `path`.
    pub(crate) fn toggle_breakpoint(&mut self, path: PathBuf, line: u32) {
        if line == 0 {
            return;
        }
        let set = self.desk.breakpoints.entry(path.clone()).or_default();
        let added = if set.remove(&line) {
            false
        } else if set.len() < BREAKPOINTS_MAX {
            set.insert(line);
            true
        } else {
            self.set_status("too many breakpoints in this file", true);
            return;
        };
        let lines: Vec<u32> = set.iter().copied().collect();
        if lines.is_empty() {
            self.desk.breakpoints.remove(&path);
        }
        if let Some(d) = &mut self.desk.debug {
            if !added {
                d.verified.remove(&(path.clone(), line));
            }
            d.send(Command::SetBreakpoints(path, lines));
        }
        self.set_status(
            if added {
                format!("● breakpoint at line {line}")
            } else {
                format!("breakpoint at line {line} removed")
            },
            false,
        );
        self.dirty = true;
    }

    /// F9 / Alt+F9 on the active editor's cursor line.
    pub(crate) fn toggle_breakpoint_here(&mut self) {
        let Some((path, line)) = (match &self.ws.active().content {
            crate::workspace::Content::Editor(e) => e
                .path
                .clone()
                .map(|p| (p, e.cursor_line_col().0 as u32 + 1)),
            _ => None,
        }) else {
            self.set_status("open a saved source file to set breakpoints", true);
            return;
        };
        self.toggle_breakpoint(path, line);
    }

    /// Start a debug session for a built program.
    pub(crate) fn start_debug(&mut self, program: PathBuf, cwd: PathBuf, args: Vec<String>) {
        let Some(tc) = self.toolchains.clone() else {
            self.set_status("still detecting toolchains…", true);
            return;
        };
        let find = |id: &str| tc.path(id).map(Path::to_path_buf);
        let Some(backend) = lowlvl_engine::debug::pick_backend(
            find("gdb"),
            None,
            find("lldb-dap"),
            cfg!(target_os = "macos"),
        ) else {
            self.set_status(
                "no debugger found: install lldb (lldb-dap) or gdb — Preferences → C/C++ Toolchain",
                true,
            );
            return;
        };
        if let Some(old) = self.desk.debug.take() {
            drop(old);
        }
        let (etx, mut erx) = tokio::sync::mpsc::unbounded_channel();
        let bps: Vec<(PathBuf, Vec<u32>)> = self
            .desk
            .breakpoints
            .iter()
            .map(|(f, l)| (f.clone(), l.iter().copied().collect()))
            .collect();
        let mut ui = DebugUi::new(program.clone(), backend.label());
        ui.watches = self.desk.watches.clone();
        let launch = lowlvl_engine::debug::Launch {
            program: &program,
            cwd: &cwd,
            args: &args,
            breakpoints: &bps,
            watches: ui.watches.clone(),
        };
        match lowlvl_engine::debug::start(&backend, launch, etx) {
            Ok(s) => {
                ui.session = Some(s);
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    while let Some(ev) = erx.recv().await {
                        if tx.send(crate::msg::AppEvent::Debug(ev)).is_err() {
                            break;
                        }
                    }
                });
                if cfg!(target_os = "macos") {
                    tokio::spawn({
                        let tx = self.tx.clone();
                        async move {
                            if !lowlvl_engine::debug::debugging_allowed().await {
                                let _ = tx.send(crate::msg::AppEvent::Debug(DebugEvent::Output(
                                    lowlvl_engine::debug::MACOS_DEBUG_HINT.into(),
                                    true,
                                )));
                            }
                        }
                    });
                }
                self.set_status(
                    format!("debugging {} with {}", program.display(), backend.label()),
                    false,
                );
            }
            Err(e) => {
                ui.state = State::Exited(None);
                ui.push_output(format!("✖ {e}"), true);
                self.set_status(e, true);
            }
        }
        self.desk.debug = Some(Box::new(ui));
        self.dirty = true;
    }

    pub(crate) fn debug_event(&mut self, ev: DebugEvent) {
        let Some(d) = &mut self.desk.debug else {
            return;
        };
        if let Some((file, line)) = d.apply(ev)
            && file.is_file()
        {
            let current = self.ws.active().content_path();
            if current.as_deref() != Some(file.as_path()) {
                self.open_path(file.clone());
            }
            if let Some(e) = self.active_editor()
                && e.path.as_deref() == Some(file.as_path())
            {
                e.goto_line(line as usize);
            }
        }
        self.dirty = true;
    }

    pub(crate) fn debug_command(&mut self, c: Command) {
        let Some(d) = &mut self.desk.debug else {
            self.set_status("no debug session: start one with Debug (Opt/Alt+F5)", true);
            return;
        };
        if !d.running() {
            if c == Command::Stop {
                self.desk.debug = None;
            }
            self.dirty = true;
            return;
        }
        let stepping = matches!(
            c,
            Command::Continue | Command::StepOver | Command::StepInto | Command::StepOut
        );
        if stepping && !d.stopped() {
            self.set_status("the program is running: pause at a breakpoint first", false);
            return;
        }
        if c == Command::Stop {
            d.push_output("stopping…".into(), true);
        }
        d.send(c);
        self.dirty = true;
    }

    /// Debugger keys while a session is open (or F9 in C/C++ / RTOS files).
    /// Returns whether the key was used.
    pub(crate) fn debug_key(&mut self, k: &KeyEvent) -> bool {
        if !matches!(
            self.ws.active().content,
            crate::workspace::Content::Editor(_)
        ) {
            return false;
        }
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        let plain = k.modifiers.difference(KeyModifiers::SHIFT).is_empty();
        if let Some(d) = &mut self.desk.debug
            && let Some(input) = &mut d.watch_input
        {
            match input.handle(k) {
                crate::widgets::InputResult::Submit => {
                    let expr = input.text.trim().to_string();
                    d.watch_input = None;
                    if !expr.is_empty()
                        && !self.desk.watches.contains(&expr)
                        && self.desk.watches.len() < 32
                    {
                        self.desk.watches.push(expr);
                        let w = self.desk.watches.clone();
                        if let Some(d) = &mut self.desk.debug {
                            d.watches = w.clone();
                            d.tab = 1;
                            d.send(Command::SetWatches(w));
                        }
                    }
                }
                crate::widgets::InputResult::Cancel => d.watch_input = None,
                _ => {}
            }
            self.dirty = true;
            return true;
        }
        if !plain {
            return false;
        }
        let session = self.debug_active();
        match (k.code, shift) {
            (K::F(9), false)
                if session
                    || self.mode_info().mode != lowlvl_core::project_mode::ProjectMode::Arduino =>
            {
                self.toggle_breakpoint_here();
                true
            }
            (K::F(5), false) if session => {
                self.debug_command(Command::Continue);
                true
            }
            (K::F(10), false) if session => {
                self.debug_command(Command::StepOver);
                true
            }
            (K::F(11), false) if session => {
                self.debug_command(Command::StepInto);
                true
            }
            (K::F(11), true) if session => {
                self.debug_command(Command::StepOut);
                true
            }
            (K::F(5), true) if self.desk.debug.is_some() => {
                self.debug_command(Command::Stop);
                true
            }
            (K::Esc, _) if self.desk.debug.as_ref().is_some_and(|d| !d.running()) => {
                self.desk.debug = None;
                self.dirty = true;
                true
            }
            _ => false,
        }
    }

    /// A click inside the drawer; returns whether it was used.
    pub(crate) fn debug_click(&mut self, x: u16, y: u16) -> bool {
        let Some(d) = &mut self.desk.debug else {
            return false;
        };
        let Some(&(_, b)) = d.hits.iter().find(|(r, _)| r.contains((x, y).into())) else {
            return false;
        };
        match b {
            Btn::Continue => self.debug_command(Command::Continue),
            Btn::StepOver => self.debug_command(Command::StepOver),
            Btn::StepInto => self.debug_command(Command::StepInto),
            Btn::StepOut => self.debug_command(Command::StepOut),
            Btn::Stop => self.debug_command(Command::Stop),
            Btn::Close => {
                self.desk.debug = None;
            }
            Btn::Tab(t) => d.tab = t,
            Btn::AddWatch => d.watch_input = Some(LineInput::default()),
            Btn::Row(i) => match d.tab {
                2 if i < d.frames.len() => {
                    d.frame_sel = i;
                    let level = d.frames[i].level;
                    let loc = d.frames[i].file.clone().zip(d.frames[i].line);
                    d.send(Command::SelectFrame(level));
                    if let Some((file, line)) = loc
                        && file.is_file()
                    {
                        self.open_path(file);
                        if let Some(e) = self.active_editor() {
                            e.goto_line(line as usize);
                        }
                    }
                }
                1 if i < self.desk.watches.len() => {
                    // click a watch to remove it
                    let gone = self.desk.watches.remove(i);
                    let w = self.desk.watches.clone();
                    if let Some(d) = &mut self.desk.debug {
                        d.watch_values.remove(&gone);
                        d.watches = w.clone();
                        d.send(Command::SetWatches(w));
                    }
                }
                _ => {}
            },
        }
        self.dirty = true;
        true
    }
}

fn button(
    hits: &mut Vec<(Rect, Btn)>,
    spans: &mut Vec<Span<'static>>,
    x: &mut u16,
    area: Rect,
    label: String,
    b: Btn,
    style: ratatui::style::Style,
) {
    let w = crate::editor::view::display_width(&label) as u16;
    if *x + w > area.right() {
        return;
    }
    let r = Rect::new(*x, area.y, w, 1);
    crate::hover::button(r);
    hits.push((r, b));
    spans.push(Span::styled(label, style));
    spans.push(Span::raw(" "));
    *x += w + 1;
}

/// Draw the drawer into `area` (bordered).
pub fn render(d: &mut DebugUi, f: &mut Term, area: Rect, p: &Palette) {
    d.hits.clear();
    if area.height < 4 || area.width < 20 {
        return;
    }
    let title_style = match d.state {
        State::Stopped(_) => p.fg(Slot::DiagWarning),
        State::Exited(Some(0)) => p.fg(Slot::UiOk),
        State::Exited(_) => p.fg(Slot::DiagError),
        _ => p.fg(Slot::UiAccent),
    };
    let block = Block::bordered()
        .title(Span::styled(
            format!(" Debugger · {} · {} ", d.backend, d.status()),
            title_style,
        ))
        .border_style(p.border(true));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let on = p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent));
    let off = p.bg(Slot::UiBgElev).patch(crate::noboard::unavailable(p));
    let paused = d.stopped();
    let live = d.running();
    // controls
    let row = Rect::new(inner.x, inner.y, inner.width, 1);
    let mut spans = Vec::new();
    let mut x = row.x;
    let st = |ok: bool| if ok { on } else { off };
    for (label, b, ok) in [
        ("[F5] Continue", Btn::Continue, paused),
        ("[F10] Step Over", Btn::StepOver, paused),
        ("[F11] Step Into", Btn::StepInto, paused),
        ("[Shift+F11] Step Out", Btn::StepOut, paused),
        ("[Shift+F5] Stop", Btn::Stop, live),
    ] {
        button(
            &mut d.hits,
            &mut spans,
            &mut x,
            row,
            label.into(),
            b,
            st(ok),
        );
    }
    if !live {
        button(
            &mut d.hits,
            &mut spans,
            &mut x,
            row,
            "[Esc] Close".into(),
            Btn::Close,
            on,
        );
    }
    f.render_widget(Paragraph::new(Line::from(spans)), row);
    if inner.height < 3 {
        return;
    }
    // tabs
    let row = Rect::new(inner.x, inner.y + 1, inner.width, 1);
    let mut spans = Vec::new();
    let mut x = row.x;
    for (i, t) in TABS.iter().enumerate() {
        let style = if i == d.tab {
            p.bg(Slot::UiSelectionBg).patch(p.fg(Slot::UiAccent))
        } else {
            p.fg(Slot::UiTabInactiveFg)
        };
        button(
            &mut d.hits,
            &mut spans,
            &mut x,
            row,
            format!("[{t}]"),
            Btn::Tab(i),
            style,
        );
    }
    button(
        &mut d.hits,
        &mut spans,
        &mut x,
        row,
        "[+ Watch]".into(),
        Btn::AddWatch,
        on,
    );
    f.render_widget(Paragraph::new(Line::from(spans)), row);
    let body = Rect::new(inner.x, inner.y + 2, inner.width, inner.height - 2);
    let left_w = if body.width >= 80 {
        body.width * 11 / 20
    } else {
        body.width
    };
    let left = Rect::new(body.x, body.y, left_w, body.height);
    let right = Rect::new(
        body.x + left_w + 1,
        body.y,
        body.width.saturating_sub(left_w + 1),
        body.height,
    );
    // tab body
    let rows: Vec<(String, ratatui::style::Style)> = match d.tab {
        0 => d
            .locals
            .iter()
            .map(|v| {
                (
                    format!("{} {} = {}", v.ty.as_deref().unwrap_or(""), v.name, v.value)
                        .trim()
                        .to_string(),
                    p.base(),
                )
            })
            .collect(),
        1 => d
            .watches
            .iter()
            .map(|w| {
                (
                    format!(
                        "{w} = {}   ✕",
                        d.watch_values.get(w).map_or("…", String::as_str)
                    ),
                    p.base(),
                )
            })
            .collect(),
        2 => d
            .frames
            .iter()
            .enumerate()
            .map(|(i, fr)| {
                let active = i == d.frame_sel;
                let mark = crate::widgets::mark(active);
                (
                    format!("{mark}#{} {}  {}", fr.level, fr.func, fr.location()),
                    p.row(active, p.base()),
                )
            })
            .collect(),
        _ => d
            .registers
            .iter()
            .map(|r| (format!("{:<8} {}", r.name, r.value), p.base()))
            .collect(),
    };
    let mut y = left.y;
    if let Some(input) = &d.watch_input {
        f.render_widget(
            Paragraph::new(format!(
                "watch › {}▏  [Enter] add  [Esc] cancel",
                input.text
            ))
            .style(p.fg(Slot::UiAccent)),
            Rect::new(left.x, y, left.width, 1),
        );
        y += 1;
    }
    if rows.is_empty() {
        let hint = match (d.tab, paused) {
            (1, _) => "No watch expressions: [+ Watch] adds one; click a row to remove it.",
            (_, false) if live => {
                "Values appear when the program pauses at a breakpoint (F9 / click the gutter)."
            }
            _ => "Nothing to show.",
        };
        if y < left.bottom() {
            f.render_widget(
                Paragraph::new(hint).style(crate::noboard::unavailable(p)),
                Rect::new(left.x, y, left.width, 1),
            );
        }
    }
    // keep the selected stack frame in view
    let first = if d.tab == 2 {
        crate::widgets::scroll_to(d.frame_sel, left.bottom().saturating_sub(y) as usize)
    } else {
        0
    };
    for (i, (text, st)) in rows.into_iter().enumerate().skip(first) {
        if y >= left.bottom() {
            break;
        }
        let r = Rect::new(left.x, y, left.width, 1);
        if matches!(d.tab, 1 | 2) {
            crate::hover::item(r);
            d.hits.push((r, Btn::Row(i)));
        }
        f.render_widget(
            Paragraph::new(crate::editor::view::clip(&text, left.width as usize)).style(st),
            r,
        );
        y += 1;
    }
    // program output
    if right.width >= 10 && right.height > 0 {
        let n = right.height as usize;
        let start = d.output.len().saturating_sub(n);
        let lines: Vec<Line> = d
            .output
            .iter()
            .skip(start)
            .map(|(t, err)| {
                Line::styled(
                    crate::editor::view::clip(t, right.width as usize),
                    if *err {
                        p.fg(Slot::UiTabInactiveFg)
                    } else {
                        p.base()
                    },
                )
            })
            .collect();
        f.render_widget(Paragraph::new(lines), right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_update_the_panel() {
        let mut d = DebugUi::new("/x/app".into(), "GDB/MI");
        assert_eq!(d.status(), "Starting GDB/MI…");
        let frame = Frame {
            level: 0,
            func: "main".into(),
            file: Some("/x/main.c".into()),
            line: Some(7),
            addr: None,
        };
        let at = d.apply(DebugEvent::Stopped {
            reason: "breakpoint-hit".into(),
            frame: Some(frame.clone()),
        });
        assert_eq!(at, Some(("/x/main.c".into(), 7)));
        assert!(d.stopped());
        assert_eq!(d.status(), "Paused (breakpoint hit) at main.c:7");
        d.apply(DebugEvent::Stack(vec![frame]));
        d.apply(DebugEvent::Locals(vec![Var {
            name: "x".into(),
            value: "20".into(),
            ty: Some("int".into()),
        }]));
        d.apply(DebugEvent::Watches(vec![Var {
            name: "x+1".into(),
            value: "21".into(),
            ty: None,
        }]));
        assert_eq!(d.watch_values["x+1"], "21");
        for i in 0..(OUTPUT_MAX + 50) {
            d.apply(DebugEvent::Output(format!("line {i}"), false));
        }
        assert_eq!(d.output.len(), OUTPUT_MAX);
        d.apply(DebugEvent::Running);
        assert!(!d.stopped() && d.location.is_none());
        d.apply(DebugEvent::Exited(Some(3)));
        assert!(!d.running());
        assert_eq!(d.status(), "Exited with code 3");
    }

    #[test]
    fn drawer_renders_controls_tabs_and_rows() {
        let reg = lowlvl_core::theme::ThemeRegistry::load(None);
        let pal = Palette::new(reg.resolve("Lowlvl Dark").0);
        let mut d = DebugUi::new("/x/app".into(), "LLDB (DAP)");
        d.apply(DebugEvent::Stopped {
            reason: "breakpoint".into(),
            frame: None,
        });
        d.apply(DebugEvent::Locals(vec![Var {
            name: "count".into(),
            value: "42".into(),
            ty: Some("int".into()),
        }]));
        d.apply(DebugEvent::Output("hello".into(), false));
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 10)).unwrap();
        t.draw(|f| render(&mut d, f, Rect::new(0, 0, 120, 10), &pal))
            .unwrap();
        let text: String = (0..10)
            .map(|y| {
                (0..120)
                    .map(|x| t.backend().buffer()[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        for part in [
            "[F5] Continue",
            "[F10] Step Over",
            "[F11] Step Into",
            "[Shift+F11] Step Out",
            "[Shift+F5] Stop",
            "[Locals]",
            "[Call Stack]",
            "[Registers]",
            "int count = 42",
            "hello",
            "Paused (breakpoint)",
        ] {
            assert!(text.contains(part), "missing {part:?}\n{text}");
        }
        assert!(d.hits.iter().any(|(_, b)| *b == Btn::StepOut));
        // tiny areas never panic
        for (w, h) in [(1, 1), (19, 4), (30, 3), (200, 2)] {
            let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            t.draw(|f| render(&mut d, f, Rect::new(0, 0, w, h), &pal))
                .unwrap();
        }
    }

    #[test]
    fn gutter_lines_are_zero_based() {
        let mut m = BTreeMap::new();
        m.insert(PathBuf::from("/a.c"), BTreeSet::from([1, 9]));
        assert_eq!(gutter_lines(&m, Some(Path::new("/a.c"))), [0, 8]);
        assert!(gutter_lines(&m, Some(Path::new("/b.c"))).is_empty());
        assert!(gutter_lines(&m, None).is_empty());
    }
}
