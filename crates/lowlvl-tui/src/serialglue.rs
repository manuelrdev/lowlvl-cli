// SPDX-License-Identifier: Apache-2.0
//! Serial sessions ↔ Monitor/Plotter windows, automatic port hand-off around
//! uploads (incl. USB re-enumeration), ESP crash decoding, the Memory
//! Inspector and the self-updater.

use crate::app::App;
use crate::input::{has_control, has_shift};
use crate::msg::{AppEvent, UpdateMsg};
use crate::overlays::{ConfirmKind, Overlay, PickerKind};
use crate::views::memory::{Limits, MemoryView};
use crate::views::serial::{Link, PlotView, SerialView, next_line_ending};
use crate::widgets::{InputResult, LineInput};
use crate::workspace::{Content, WindowKey};
use lowlvl_core::manifest::EnvKind;
use lowlvl_core::serial::Filters;
use lowlvl_core::serial::esp_trace::Trace;
use lowlvl_engine::serial::{
    BAUD_RATES, PortInfo, SerialEvent, SerialSession, UsbInfo, wait_for_port,
};
use lowlvl_engine::updater::{self, Release};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::PathBuf;
use std::time::Duration;

pub struct SerialConn {
    pub session: SerialSession,
    noise: lowlvl_core::serial::NoiseWindow,
}

/// A port released so an upload can use it.
pub struct Handoff {
    pub port: String,
    pub usb: Option<UsbInfo>,
}

const HANDOFF_TIMEOUT: Duration = Duration::from_secs(12);

impl App {
    pub(crate) fn monitor_port(&self) -> Option<String> {
        if let Some(p) = &self.selected_port {
            return Some(p.clone());
        }
        if let Some((_, env)) = self
            .project
            .as_ref()
            .and_then(|p| p.env(self.env_name.as_deref()))
            && let Some(p) = env.upload_port.filter(|p| p != "auto")
        {
            return Some(p);
        }
        self.ports
            .iter()
            .find(|p| p.usb.is_some())
            .map(|p| p.name.clone())
    }

    pub(crate) fn sync_sketch(&mut self) {
        let Content::Editor(ed) = &self.ws.active().content else {
            return;
        };
        let rate = lowlvl_core::serial::sketch_baud(ed.rope().chars());
        self.desk.sketch_baud = rate;
        if let Some(port) = self.monitor_port() {
            let baud = rate.unwrap_or_else(|| self.monitor_settings().0);
            self.change_baud(&port, baud, false);
        }
    }
    pub(crate) fn baud_shortcut(&mut self, port: &str, baud: u32, suggested: Option<u32>) {
        let next = suggested.unwrap_or_else(|| {
            BAUD_RATES
                .iter()
                .copied()
                .find(|b| *b > baud)
                .unwrap_or(9600)
        });
        self.change_baud(port, next, true);
    }
    pub(crate) fn change_baud(&mut self, port: &str, baud: u32, force: bool) {
        if !(300..=5_000_000).contains(&baud) {
            return;
        }
        let connected = self.serial.get(port).map(|c| c.session.baud);
        let reconnect = connected.is_some_and(|old| old != baud || force);
        if reconnect {
            self.disconnect(port, false, "");
        }
        for v in self.serial_views(port) {
            if v.baud != baud || force {
                v.baud = baud;
                v.reset_clock();
                v.warning = None;
            }
        }
        for v in self.plot_views(port) {
            if v.baud != baud || force {
                v.reset_baud(baud);
            }
        }
        if self.desk.standalone.is_some()
            || self
                .desk
                .detached_port
                .as_ref()
                .is_some_and(|(p, _)| p == port)
        {
            crate::detach::publish_rate(&self.package_root(), port, baud);
        }
        if let Some(w) = &mut self.desk.standalone {
            w.baud = baud;
            w.last_rate = Some(baud.to_string());
        }
        if reconnect {
            self.connect(port, baud);
        }
    }
    pub(crate) fn monitor_settings(&self) -> (u32, Filters) {
        let env = self
            .project
            .as_ref()
            .and_then(|p| p.env(self.env_name.as_deref()))
            .map(|(_, e)| e);
        let baud = self
            .desk
            .sketch_baud
            .or_else(|| env.as_ref().and_then(|e| e.monitor_baud))
            .unwrap_or({
                if self.config.serial.default_baud == 921600
                    && !self
                        .monitor_port()
                        .and_then(|p| self.board_target(&p))
                        .is_some_and(|b| b.starts_with("esp32:"))
                {
                    115200
                } else {
                    self.config.serial.default_baud
                }
            });
        let names = env
            .as_ref()
            .map(|e| e.monitor_filters.clone())
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| self.config.serial.filters.clone());
        let (mut filters, _) = Filters::from_names(&names);
        // ESP boards get the decoder automatically.
        if env
            .as_ref()
            .and_then(|e| e.fqbn.as_deref())
            .is_some_and(|f| f.starts_with("esp32:") || f.starts_with("esp8266:"))
        {
            filters.esp_decoder = true;
        }
        (baud, filters)
    }

    /// Open (or focus) the Serial Monitor or Plotter and connect.
    pub fn open_serial(&mut self, plot: bool) {
        if plot && self.config.studio.source == "RTT" {
            if let Some(i) = self.ws.index_of(&WindowKey::Plot("RTT".into())) {
                self.ws.focus(i + 1);
            } else {
                self.show_packages();
                self.set_status("Probe pack → rtt CHIP ELF", false);
            }
            return;
        }
        let host = crate::views::serial::HOST;
        let key = WindowKey::Plot(host.into());
        let running = self
            .job
            .as_ref()
            .is_some_and(|j| j.window == WindowKey::Output("Run".into()));
        let run_view = matches!(&self.ws.active().key,WindowKey::Output(name) if name=="Run");
        if plot
            && (self.config.studio.source == "Host stdout"
                || running
                || run_view
                || self.monitor_port().is_none()
                    && (self.host_plot.is_some() || self.ws.index_of(&key).is_some()))
        {
            if let Some(i) = self.ws.index_of(&key) {
                self.ws.focus(i + 1);
            } else {
                let view = self
                    .host_plot
                    .take()
                    .unwrap_or_else(|| Box::new(PlotView::new(host)));
                self.open_window(key, Content::Plot(view));
            }
            return;
        }
        let Some(port) = self.monitor_port() else {
            if self.ports.is_empty() {
                self.set_status("no serial ports found — connect the board (see Environment Doctor if it does not show up)", true);
                return;
            }
            self.pending_serial = Some(plot);
            self.open_port_picker();
            return;
        };
        self.open_serial_on(&port, plot);
    }

    pub fn open_serial_on(&mut self, port: &str, plot: bool) {
        if matches!(self.ws.active().content, Content::Editor(_)) {
            self.sync_sketch();
        }
        let (default, filters) = self.monitor_settings();
        let baud = self.serial.get(port).map_or(default, |c| c.session.baud);
        let key = if plot {
            WindowKey::Plot(port.into())
        } else {
            WindowKey::Serial(port.into())
        };
        if self.ws.index_of(&key).is_some() {
            self.open_window(key, Content::Home);
        } else {
            let content = if plot {
                let mut view = PlotView::new(port);
                view.baud = baud;
                Content::Plot(Box::new(view))
            } else {
                let mut v = SerialView::new(
                    port,
                    baud,
                    filters,
                    self.config.serial.line_ending,
                    self.config.serial.ring_lines as usize,
                );
                if let Some(c) = self.serial.get(port) {
                    v.baud = c.session.baud;
                    v.link = Link::Connected;
                }
                Content::Serial(Box::new(v))
            };
            if self.open_window(key, content).is_none() {
                return;
            }
        }
        if !self.serial.contains_key(port) {
            self.connect(port, baud);
        }
    }

    fn serial_views<'a>(
        &'a mut self,
        port: &'a str,
    ) -> impl Iterator<Item = &'a mut SerialView> + 'a {
        self.ws
            .windows_mut()
            .iter_mut()
            .filter_map(move |w| match &mut w.content {
                Content::Serial(v) if v.port == port => Some(v.as_mut()),
                _ => None,
            })
    }

    fn plot_views<'a>(&'a mut self, port: &'a str) -> impl Iterator<Item = &'a mut PlotView> + 'a {
        self.ws
            .windows_mut()
            .iter_mut()
            .filter_map(move |w| match &mut w.content {
                Content::Plot(v) if v.port == port => Some(v.as_mut()),
                _ => None,
            })
    }

    fn log_path(&self, port: &str) -> PathBuf {
        let base = self
            .project
            .as_ref()
            .map(|p| p.root.join(".lowlvl").join("logs"))
            .or_else(|| {
                self.paths
                    .as_ref()
                    .map(lowlvl_core::paths::AppPaths::serial_log_dir)
            })
            .unwrap_or_else(std::env::temp_dir);
        let short: String = port
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("port")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
            .collect();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        base.join(format!("serial-{short}-{secs}.log"))
    }

    pub fn connect(&mut self, port: &str, baud: u32) -> bool {
        if self.boards.probing {
            self.set_status("Identifying USB device. Try again shortly.", false);
            return false;
        }
        if self.handoff.as_ref().is_some_and(|h| h.port == port) {
            return false; // an upload owns the port right now
        }
        let id = self.next_session;
        self.next_session += 1;
        match SerialSession::open(id, port, baud, self.serial_tx.clone()) {
            Ok(session) => {
                self.serial.insert(
                    port.to_string(),
                    SerialConn {
                        session,
                        noise: Default::default(),
                    },
                );
                let log = self.log_path(port);
                let mut log_err = None;
                let suffix = if self.desk.sketch_baud == Some(baud) {
                    " (matched Serial.begin)"
                } else {
                    ""
                };
                for v in self.plot_views(port) {
                    v.reset_baud(baud);
                }
                for v in self.serial_views(port) {
                    v.link = Link::Connected;
                    v.baud = baud;
                    v.reset_clock();
                    v.warning = None;
                    v.note(
                        format!("— connected to {port} at {baud} baud{suffix} —"),
                        false,
                    );
                    if v.filters.log2file
                        && v.log_path().is_none()
                        && let Err(e) = v.set_log(Some(log.clone()))
                    {
                        log_err = Some(e);
                    }
                }
                if let Some(e) = log_err {
                    self.set_status(format!("log2file: {e}"), true);
                }
                true
            }
            Err(e) => {
                for v in self.serial_views(port) {
                    v.link = Link::Disconnected { auto: false };
                    v.note(e.clone(), true);
                }
                self.set_status(e, true);
                false
            }
        }
    }

    pub fn disconnect(&mut self, port: &str, auto: bool, why: &str) {
        if let Some(c) = self.serial.remove(port) {
            c.session.close();
        }
        for v in self.serial_views(port) {
            v.link = Link::Disconnected { auto };
            if !why.is_empty() {
                v.note(format!("── {why} ──"), false);
            }
            v.flush_log();
        }
    }

    /// Close sessions no window uses any more.
    pub fn release_unused_ports(&mut self) {
        let used: Vec<String> = self
            .ws
            .windows()
            .iter()
            .filter_map(|w| match &w.content {
                Content::Serial(v) => Some(v.port.clone()),
                Content::Plot(p) => Some(p.port.clone()),
                _ => None,
            })
            .collect();
        let unused: Vec<String> = self
            .serial
            .keys()
            .filter(|p| !used.contains(p))
            .cloned()
            .collect();
        for p in unused {
            self.disconnect(&p, false, "");
        }
    }

    pub fn serial_event(&mut self, ev: SerialEvent) {
        if self.desk.bridge.event(&ev) {
            return;
        }
        let session_port = |app: &App, id: u64| {
            app.serial
                .iter()
                .find(|(_, c)| c.session.id == id)
                .map(|(p, _)| p.clone())
        };
        match ev {
            SerialEvent::Data { session, bytes } => {
                let Some(port) = session_port(self, session) else {
                    return;
                };
                let suggested = self.desk.sketch_baud.unwrap_or(115200);
                let garbled = self.serial.get_mut(&port).unwrap().noise.feed(&bytes);
                let mut traces: Vec<Trace> = Vec::new();
                let mut hex = false;
                for v in self.serial_views(&port) {
                    hex = v.filters.hexlify;
                    v.warning = (garbled && !hex).then_some(suggested);
                    if v.warning.is_some() {
                        v.clear_partial();
                        v.rx_bytes += bytes.len() as u64;
                        continue;
                    }
                    traces.extend(v.feed(&bytes));
                }
                for p in self.plot_views(&port) {
                    p.warning = (garbled && !hex).then_some(suggested);
                    if garbled {
                        p.clear_partial();
                        continue;
                    }
                    p.feed(&bytes);
                }
                if !traces.is_empty() {
                    self.decode_traces(&port, traces);
                }
            }
            SerialEvent::Dropped { session, bytes } => {
                let Some(port) = session_port(self, session) else {
                    return;
                };
                for v in self.serial_views(&port) {
                    v.dropped += bytes;
                }
            }
            SerialEvent::Closed { session, reason } => {
                let Some(port) = session_port(self, session) else {
                    return;
                };
                self.serial.remove(&port);
                let why = reason.unwrap_or_else(|| "port closed".into());
                for v in self.serial_views(&port) {
                    v.link = Link::Disconnected { auto: true };
                    v.note(
                        format!(
                            "── disconnected: {why} — will reconnect when the board is back ──"
                        ),
                        true,
                    );
                }
            }
        }
    }

    /// Reconnect monitors that lost their port once it reappears.
    pub fn ports_changed(&mut self) {
        let waiting: Vec<(String, u32)> = self
            .ws
            .windows()
            .iter()
            .filter_map(|w| match &w.content {
                Content::Serial(v) if v.link == (Link::Disconnected { auto: true }) => {
                    Some((v.port.clone(), v.baud))
                }
                _ => None,
            })
            .collect();
        for (port, baud) in waiting {
            if self.ports.iter().any(|p| p.name == port) && !self.serial.contains_key(&port) {
                self.connect(&port, baud);
            }
        }
    }

    fn decode_traces(&mut self, port: &str, traces: Vec<Trace>) {
        let elf = self.project.as_ref().and_then(|p| {
            let (name, _) = p.env(self.env_name.as_deref())?;
            lowlvl_engine::memory::find_elf(&p.build_dir(&name))
        });
        let (Some(elf), Some(tc)) = (elf, self.toolchains.clone()) else {
            for v in self.serial_views(port) {
                v.note("crash detected — Verify the sketch once so its firmware (.elf) can be used to decode it", true);
            }
            return;
        };
        for v in self.serial_views(port) {
            v.note("decoding crash backtrace…", false);
        }
        let tx = self.tx.clone();
        let port = port.to_string();
        let addrs: Vec<u64> = traces
            .into_iter()
            .flat_map(|t| t.addresses)
            .take(64)
            .collect();
        tokio::spawn(async move {
            let lines = lowlvl_engine::memory::decode_addresses(&tc, &elf, &addrs)
                .await
                .map(|frames| {
                    frames
                        .into_iter()
                        .map(|f| format!("  {}: {} at {}", f.address, f.function, f.location))
                        .collect()
                });
            let _ = tx.send(AppEvent::Decoded { port, lines });
        });
    }

    pub fn decoded(&mut self, port: &str, lines: Result<Vec<String>, String>) {
        match lines {
            Ok(l) => {
                for v in self.serial_views(port) {
                    v.note("decoded backtrace:", false);
                    for line in &l {
                        v.note(line.clone(), true);
                    }
                }
            }
            Err(e) => {
                for v in self.serial_views(port) {
                    v.note(format!("could not decode backtrace: {e}"), true);
                }
            }
        }
    }

    // ---- upload hand-off -----------------------------------------------

    /// Free `port` for an upload; it is reopened by [`Self::restore_handoff`].
    pub fn release_port(&mut self, port: &str) {
        self.desk.bridge.release(port);
        if !self.serial.contains_key(port) {
            return;
        }
        let usb = self
            .ports
            .iter()
            .find(|p| p.name == port)
            .and_then(|p| p.usb.clone());
        self.disconnect(port, false, "paused for upload");
        self.handoff = Some(Handoff {
            port: port.to_string(),
            usb,
        });
    }

    pub fn restore_handoff(&mut self) {
        let Some(h) = self.handoff.take() else { return };
        // Keep the port reserved while we wait for it.
        self.handoff = Some(Handoff {
            port: h.port.clone(),
            usb: h.usb.clone(),
        });
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let new = wait_for_port(&h.port, h.usb.as_ref(), HANDOFF_TIMEOUT).await;
            let _ = tx.send(AppEvent::PortBack { old: h.port, new });
        });
    }

    pub fn port_back(&mut self, old: &str, new: Option<PortInfo>) {
        self.handoff = None;
        let Some(new) = new else {
            for v in self.serial_views(old) {
                v.link = Link::Disconnected { auto: true };
                v.note(crate::platform_hint("── the board did not come back within 12 s; will reconnect when it does (Primary+K to retry) ──").into_owned(), true);
            }
            return;
        };
        if new.name != old {
            // Re-enumerated under a new name: move the windows over.
            for w in self.ws.windows_mut() {
                match (&w.key, &mut w.content) {
                    (WindowKey::Serial(p), Content::Serial(v)) if p == old => {
                        w.key = WindowKey::Serial(new.name.clone());
                        v.port.clone_from(&new.name);
                        v.note(format!("── board re-enumerated as {} ──", new.name), false);
                    }
                    (WindowKey::Plot(p), Content::Plot(v)) if p == old => {
                        w.key = WindowKey::Plot(new.name.clone());
                        v.port.clone_from(&new.name);
                    }
                    _ => {}
                }
            }
            if self.desk.inline.as_deref() == Some(old) {
                self.desk.inline = Some(new.name.clone());
            }
            if self.selected_port.as_deref() == Some(old) {
                self.selected_port = Some(new.name.clone());
            }
        }
        let baud = self.serial_views(&new.name).next().map(|v| v.baud);
        let has_plot = self.plot_views(&new.name).next().is_some();
        let default = self.monitor_settings().0;
        let target = self.desk.upload_baud.take();
        if let Some(b) = baud.or(has_plot.then_some(default)) {
            let b = target.unwrap_or(b);
            self.connect(&new.name, b);
        }
    }

    // ---- keys ---------------------------------------------------------------

    pub fn serial_key(&mut self, k: &KeyEvent) {
        let ctrl = has_control(k);
        let idx = self.ws.active_index();
        let Content::Serial(v) = &mut self.ws.windows_mut()[idx].content else {
            return;
        };
        let port = v.port.clone();
        match k.code {
            KeyCode::PageUp => v.scroll(v.page() as isize),
            KeyCode::PageDown => v.scroll(-(v.page() as isize)),
            KeyCode::Up if has_shift(k) => v.scroll(1),
            KeyCode::Down if has_shift(k) => v.scroll(-1),
            KeyCode::Up => {
                if !v.history_prev() {
                    v.scroll(1);
                }
            }
            KeyCode::Down => {
                if !v.history_next() {
                    v.scroll(-1);
                }
            }
            KeyCode::End if v.input.text.is_empty() => v.scroll_back = 0,
            KeyCode::F(3) => self.open_baud_picker(&port),
            KeyCode::F(4) => {
                v.line_ending = next_line_ending(v.line_ending);
                self.config.serial.line_ending = v.line_ending;
                self.save_config();
            }
            KeyCode::Char('l') if ctrl => v.clear(),
            KeyCode::Char('e') if ctrl => v.filters.time = !v.filters.time,
            KeyCode::Char('x') if ctrl => v.filters.hexlify = !v.filters.hexlify,
            KeyCode::Char('d') if ctrl => {
                let res = if v.log_path().is_some() {
                    v.set_log(None).map(|()| "logging stopped".to_string())
                } else {
                    let p = self.log_path(&port);
                    let Content::Serial(v) = &mut self.ws.windows_mut()[idx].content else {
                        return;
                    };
                    v.set_log(Some(p.clone()))
                        .map(|()| format!("logging to {}", p.display()))
                };
                match res {
                    Ok(m) => self.set_status(m, false),
                    Err(e) => self.set_status(e, true),
                }
            }
            KeyCode::Char('k') if ctrl => self.toggle_connection(&port),
            _ => {
                if v.input.handle(k) == InputResult::Submit {
                    let text = std::mem::take(&mut v.input.text);
                    v.input.set("");
                    let mut bytes = text.clone().into_bytes();
                    bytes.extend_from_slice(v.line_ending.bytes());
                    v.echo(&text);
                    v.remember(&text);
                    v.scroll_back = 0;
                    match self.serial.get(&port) {
                        Some(c) => c.session.write(bytes),
                        None => self.set_status(
                            crate::platform_hint("not connected — Primary+K to connect")
                                .into_owned(),
                            true,
                        ),
                    }
                }
            }
        }
    }

    pub fn plot_key(&mut self, k: &KeyEvent) {
        let ctrl = has_control(k);
        let idx = self.ws.active_index();
        let Content::Plot(p) = &mut self.ws.windows_mut()[idx].content else {
            return;
        };
        let port = p.port.clone();
        if self.config.plotter_mode == lowlvl_core::config::PlotMode::Advanced
            && !ctrl
            && k.code != KeyCode::F(3)
        {
            p.scope_key(k.code, &self.config.studio);
            return;
        }
        match k.code {
            KeyCode::Char(n @ '1'..='9') if !ctrl => p.hidden ^= 1 << (n as u8 - b'1'),
            KeyCode::Char(' ') => p.paused = !p.paused,
            KeyCode::Char('+' | '=') => p.data.set_capacity(p.data.capacity / 2),
            KeyCode::Char('-' | '_') => p.data.set_capacity((p.data.capacity * 2).min(2048)),
            KeyCode::Char('l') if ctrl => {
                p.data.clear();
                p.hidden = 0;
            }
            _ if port == crate::views::serial::HOST => {}
            KeyCode::Char('k') if ctrl => self.toggle_connection(&port),
            KeyCode::F(3) => self.open_baud_picker(&port),
            _ => {}
        }
    }

    fn toggle_connection(&mut self, port: &str) {
        if self.serial.contains_key(port) {
            self.disconnect(port, false, "disconnected");
        } else {
            let default = self.monitor_settings().0;
            let baud = self.serial_views(port).next().map_or(default, |v| v.baud);
            self.connect(port, baud);
        }
    }

    fn open_baud_picker(&mut self, port: &str) {
        let current = self
            .serial
            .get(port)
            .map_or(self.config.serial.default_baud, |c| c.session.baud);
        let items: Vec<(String, String, String)> = BAUD_RATES
            .iter()
            .rev()
            .map(|b| {
                (
                    b.to_string(),
                    if *b == current {
                        "current".into()
                    } else {
                        String::new()
                    },
                    b.to_string(),
                )
            })
            .collect();
        let sel = BAUD_RATES
            .iter()
            .rev()
            .position(|b| *b == current)
            .unwrap_or(0);
        self.overlays.push(Overlay::Picker {
            title: format!("Baud rate · {port}"),
            input: LineInput::default(),
            items,
            sel,
            kind: PickerKind::Baud(port.to_string()),
        });
    }

    pub fn set_baud(&mut self, port: &str, value: &str) {
        let Ok(baud) = value.parse::<u32>() else {
            return;
        };
        self.change_baud(port, baud, true);
    }

    // ---- memory inspector ---------------------------------------------------

    pub fn memory_inspector(&mut self) {
        let Some(project) = self.project.clone() else {
            self.set_status("open a project and Verify it first", true);
            return;
        };
        let Some((name, env)) = project.env(self.env_name.as_deref()) else {
            self.set_status("this project has no build environment", true);
            return;
        };
        let dir = project.build_dir(&name);
        let elf = lowlvl_engine::memory::find_elf(&dir).or_else(|| {
            (env.kind == EnvKind::Host)
                .then(|| dir.join(format!("{}{}", project.name, std::env::consts::EXE_SUFFIX)))
                .filter(|p| p.is_file())
        });
        let Some(elf) = elf else {
            let msg = if env.kind == EnvKind::Host && !cfg!(target_os = "linux") {
                "the Memory Inspector analyses firmware (ELF) builds — host programs on this OS are not ELF"
            } else {
                "no firmware found — Verify (F5) the project first"
            };
            self.set_status(msg, true);
            return;
        };
        let Some(tc) = self.toolchains.clone() else {
            self.set_status("still detecting toolchains…", true);
            return;
        };
        self.set_status(format!("analysing {}…", elf.display()), false);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let r = lowlvl_engine::memory::inspect(&elf, &tc)
                .await
                .map(Box::new);
            let _ = tx.send(AppEvent::Memory(r));
        });
    }

    pub fn memory_ready(&mut self, r: Result<Box<lowlvl_engine::memory::MemoryReport>, String>) {
        match r {
            Ok(report) => {
                let get = |n: &str| {
                    self.build_sizes
                        .iter()
                        .find(|(name, _, _)| name == n)
                        .map(|(_, u, m)| (*u, *m))
                };
                let mut limits = Limits::default();
                if let Some((u, m)) = get("text") {
                    limits.flash_used = Some(u);
                    limits.flash_max = (m > 0).then_some(m);
                }
                if let Some((u, m)) = get("data") {
                    limits.ram_used = Some(u);
                    limits.ram_max = (m > 0).then_some(m);
                }
                let view = Content::Memory(Box::new(MemoryView::new(*report, limits)));
                if let Some(i) = self.ws.index_of(&WindowKey::Memory) {
                    self.ws.windows_mut()[i].content = view;
                    self.ws.focus(i + 1);
                } else {
                    self.open_window(WindowKey::Memory, view);
                }
                self.status = None;
            }
            Err(e) => self.set_status(e, true),
        }
    }

    pub fn memory_key(&mut self, k: &KeyEvent) {
        let Content::Memory(m) = &mut self.ws.active_mut().content else {
            return;
        };
        match k.code {
            KeyCode::Left | KeyCode::Right if m.filter.text.is_empty() => {
                m.show_sections = k.code == KeyCode::Right;
                m.sel = 0;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                m.show_sections = !m.show_sections;
                m.sel = 0;
            }
            KeyCode::Up => m.sel = m.sel.saturating_sub(1),
            KeyCode::Down => m.sel = m.sel.saturating_add(1),
            KeyCode::PageUp => m.sel = m.sel.saturating_sub(15),
            KeyCode::PageDown => m.sel = m.sel.saturating_add(15),
            KeyCode::Esc => {
                m.filter.set("");
                m.sel = 0;
            }
            _ => {
                if m.filter.handle(k) == InputResult::Changed {
                    m.sel = 0;
                }
            }
        }
        if m.show_sections {
            m.sel = m.sel.min(
                m.report
                    .sections
                    .iter()
                    .filter(|s| s.size > 0)
                    .count()
                    .saturating_sub(1),
            );
        }
    }

    // ---- updater ------------------------------------------------------------

    pub fn check_updates(&mut self, quiet: bool) {
        if self.offline {
            self.set_status("Offline · update checks disabled", true);
            return;
        }
        if !quiet {
            self.set_status("checking for updates…", false);
        }
        let tx = self.tx.clone();
        let cache = self
            .paths
            .as_ref()
            .map(|p| p.update_state_dir().join(updater::CHECK_CACHE_FILE));
        let cooldown = self.config.updates.check_cooldown_hours;
        tokio::spawn(async move {
            // background: cooldown + ETag + 4 s timeout; manual: always ask GitHub
            let (timeout, force) = if quiet {
                (std::time::Duration::from_secs(4), false)
            } else {
                (std::time::Duration::from_secs(30), true)
            };
            let result =
                updater::latest_release_cached(cache.as_deref(), cooldown, timeout, force).await;
            let _ = tx.send(AppEvent::Update(UpdateMsg::Checked { result, quiet }));
        });
    }

    pub fn update_message(&mut self, msg: UpdateMsg) {
        let current = env!("CARGO_PKG_VERSION");
        match msg {
            UpdateMsg::Checked {
                result: Ok(rel),
                quiet,
            } => {
                if updater::is_newer(current, &rel.version) {
                    let skipped = self.config.updates.skipped_cli_version == rel.version;
                    if quiet {
                        if !skipped {
                            self.set_status(
                                format!(
                                    "lowlvl-cli {} is available — see the Home window",
                                    rel.version
                                ),
                                false,
                            );
                            self.cli_banner_hidden = false;
                            self.cli_update = Some(rel);
                        }
                    } else {
                        self.cli_update = Some(rel.clone());
                        let notes: String =
                            rel.notes.lines().take(8).collect::<Vec<_>>().join("\n");
                        self.overlays.push(Overlay::Confirm {
                            title: format!("Update to {}?", rel.version),
                            body: format!("You have {current}. The download is verified (signature + SHA-256) before anything changes.\n{notes}"),
                            kind: ConfirmKind::InstallUpdate(Box::new(rel)),
                        });
                    }
                } else if !quiet {
                    self.set_status(format!("lowlvl-cli {current} is up to date"), false);
                }
            }
            UpdateMsg::Checked {
                result: Err(e),
                quiet,
            } => {
                if quiet {
                    self.log_background(&format!("lowlvl-cli update check: {e}"));
                } else {
                    self.set_status(format!("update check: {e}"), true);
                }
            }
            UpdateMsg::Installed(r) => match r {
                Ok(version) => {
                    self.cli_update = None;
                    self.set_status(
                        format!("✔ Updated to v{version} — Restarting lowlvl-cli..."),
                        false,
                    );
                    self.request_restart();
                }
                Err(e) => self.set_status(format!("update failed: {e}"), true),
            },
        }
    }

    pub fn install_update(&mut self, rel: Release) {
        let exe = match std::env::current_exe().and_then(|p| p.canonicalize()) {
            Ok(p) => p,
            Err(e) => {
                self.set_status(format!("cannot locate the running executable: {e}"), true);
                return;
            }
        };
        let Some(job) = self.start_job(
            "Update",
            format!(
                "lowlvl-cli  v{} → v{}",
                env!("CARGO_PKG_VERSION"),
                rel.version
            ),
        ) else {
            return;
        };
        let target = self.target.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let r =
                updater::install_with_progress(&rel, &target, &exe, |s| job.line(s, false)).await;
            job.done(crate::msg::JobOutcome {
                success: r.is_ok(),
                summary: match &r {
                    Ok(v) => format!("Installed v{v}"),
                    Err(e) => e.clone(),
                },
                diagnostics: None,
                follow: crate::msg::FollowUp::None,
            });
            let _ = tx.send(AppEvent::Update(UpdateMsg::Installed(r)));
        });
    }
}

/// Every way a Monitor or Plotter stops using a port must really close it:
/// ports open in exclusive mode, so a leaked session would keep an upload (or
/// the Arduino IDE) from opening the board.
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod release_tests {
    use super::*;
    use crate::app::LaunchOptions;
    use lowlvl_core::paths::AppPaths;
    use ratatui::crossterm::event::{Event, KeyModifiers};
    use serialport::{SerialPort as _, TTYPort};

    fn app(dir: &std::path::Path) -> (App, tokio::sync::mpsc::Receiver<SerialEvent>) {
        let paths = AppPaths::resolve(
            |k: &str| (k == "LOWLVL_CONFIG_DIR").then(|| dir.to_path_buf()),
            None,
        );
        let (tx, _rx) = App::channel();
        let (serial_tx, serial_rx) = tokio::sync::mpsc::channel(64);
        let app = App::new(
            LaunchOptions {
                theme: Some("Lowlvl Dark".into()),
                paths,
                offline: true,
                ..LaunchOptions::default()
            },
            tx,
            serial_tx,
            true,
        );
        (app, serial_rx)
    }

    /// A pseudo-terminal pair: the test plays the board on `master`.
    fn board() -> (TTYPort, String) {
        let (master, slave) = TTYPort::pair().expect("pty pair");
        let path = slave.name().expect("pty path");
        drop(slave);
        (master, path)
    }

    /// True when nobody holds `path` (sessions open it exclusively).
    fn port_is_free(path: &str) -> bool {
        let (tx, _rx) = tokio::sync::mpsc::channel(1);
        SerialSession::open(9_999, path, 115_200, tx)
            .map(SerialSession::close)
            .is_ok()
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    fn close_window(a: &mut App, key: &WindowKey) {
        let n = a.ws.index_of(key).expect("window is open") + 1;
        a.ws.focus(n);
        a.handle_event(AppEvent::Term(Event::Key(KeyEvent::new(
            KeyCode::Char('w'),
            KeyModifiers::CONTROL,
        ))));
        assert!(a.ws.index_of(key).is_none(), "window closed");
    }

    #[test]
    fn closing_the_last_window_on_a_port_releases_it() {
        let dir = tempfile::tempdir().unwrap();
        let (_master, path) = board();
        runtime().block_on(async {
            let (mut a, _rx) = app(dir.path());
            a.open_serial_on(&path, false);
            a.open_serial_on(&path, true);
            assert_eq!(
                a.serial.len(),
                1,
                "Monitor and Plotter share one session: {:?}",
                a.status
            );
            assert!(!port_is_free(&path), "the session holds the port");

            close_window(&mut a, &WindowKey::Serial(path.clone()));
            assert_eq!(a.serial.len(), 1, "the Plotter still uses the port");
            assert!(!port_is_free(&path));

            close_window(&mut a, &WindowKey::Plot(path.clone()));
            assert!(a.serial.is_empty());
            assert!(
                port_is_free(&path),
                "port released after the last window closed"
            );
        });
    }

    #[test]
    fn sketch_sync_and_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let (_master, path) = board();
        runtime().block_on(async {
            let (mut a, _rx) = app(dir.path());
            a.selected_port = Some(path.clone());
            a.config.serial.default_baud = 921600;
            a.open_serial_on(&path, false);
            assert_eq!(a.serial[&path].session.baud, 115200);
            a.open_serial_on(&path, true);
            a.untitled("// Serial.begin(300);\nvoid setup(){Serial.begin(9600);}");
            a.sync_sketch();
            let id = a.serial[&path].session.id;
            assert_eq!(a.serial[&path].session.baud, 9600);
            a.serial_event(SerialEvent::Data {
                session: id,
                bytes: vec![0xff; 1024],
            });
            assert_eq!(a.serial_views(&path).next().unwrap().warning, Some(9600));
            assert_eq!(a.plot_views(&path).next().unwrap().warning, Some(9600));
            a.handle_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::CONTROL));
            a.handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT));
            assert!(a.plot_views(&path).next().unwrap().warning.is_none());
            assert_ne!(id, a.serial[&path].session.id);
            a.set_baud(&path, "115200");
            let next = a.serial[&path].session.id;
            assert_ne!(id, next);
            a.serial_event(SerialEvent::Data {
                session: id,
                bytes: b"stale:5\n".to_vec(),
            });
            a.serial_event(SerialEvent::Data {
                session: next,
                bytes: b"sin:0.482 cos:0.876\r\n".to_vec(),
            });
            let p = a.plot_views(&path).next().unwrap();
            assert_eq!(p.baud, 115200);
            assert!(p.warning.is_none());
            assert_eq!(p.data.series[0].name, "sin");
            assert_eq!(p.data.series[1].name, "cos");
            a.serial_views(&path).next().unwrap().filters.hexlify = true;
            a.serial_event(SerialEvent::Data {
                session: next,
                bytes: vec![0xff; 1024],
            });
            assert!(a.serial_views(&path).next().unwrap().warning.is_none());
            assert!(a.plot_views(&path).next().unwrap().warning.is_none());
        });
    }
    #[test]
    fn an_upload_handoff_releases_the_port() {
        let dir = tempfile::tempdir().unwrap();
        let (_master, path) = board();
        runtime().block_on(async {
            let (mut a, _rx) = app(dir.path());
            a.open_serial_on(&path, false);
            assert!(!port_is_free(&path));
            a.release_port(&path);
            assert!(a.serial.is_empty());
            assert!(a.handoff.as_ref().is_some_and(|h| h.port == path));
            assert!(port_is_free(&path), "the uploader can open the port");
            // While the upload owns it, the Monitor doesn't grab it back.
            assert!(!a.connect(&path, 115_200));
            assert!(port_is_free(&path));
        });
    }

    #[test]
    fn an_unplugged_board_drops_its_session() {
        let dir = tempfile::tempdir().unwrap();
        let (master, path) = board();
        runtime().block_on(async {
            let (mut a, mut rx) = app(dir.path());
            a.open_serial_on(&path, false);
            assert_eq!(a.serial.len(), 1);
            drop(master); // the "board" goes away
            let closed = tokio::time::timeout(Duration::from_secs(5), async {
                while let Some(ev) = rx.recv().await {
                    if let SerialEvent::Closed { .. } = ev {
                        return Some(ev);
                    }
                }
                None
            })
            .await
            .ok()
            .flatten()
            .expect("the reader reports the port closed");
            a.serial_event(closed);
            assert!(a.serial.is_empty(), "the failed session is dropped");
            let idx = a.ws.index_of(&WindowKey::Serial(path.clone())).unwrap();
            let Content::Serial(v) = &a.ws.windows()[idx].content else {
                panic!("not a serial view");
            };
            assert!(matches!(v.link, Link::Disconnected { auto: true }));
        });
    }

    #[test]
    fn quitting_closes_every_session() {
        let dir = tempfile::tempdir().unwrap();
        let (_m1, p1) = board();
        let (_m2, p2) = board();
        runtime().block_on(async {
            let (mut a, _rx) = app(dir.path());
            a.open_serial_on(&p1, false);
            a.open_serial_on(&p2, true);
            assert_eq!(a.serial.len(), 2);
            // what `run` does on the way out
            a.serial.clear();
            assert!(port_is_free(&p1) && port_is_free(&p2));
        });
    }
}
