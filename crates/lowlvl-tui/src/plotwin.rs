// SPDX-License-Identifier: Apache-2.0
//! Where the Plotter opens (`Opt/Alt+P`): split beside the code, or in its own
//! terminal window (`--standalone-plotter`), which steps off the port while
//! the main window uploads.

use crate::app::App;
use crate::workspace::{Content, WindowKey};
use lowlvl_engine::plotwin::{self, OwnerLock};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(150);
const HEARTBEAT: Duration = Duration::from_secs(1);
const RETRY: Duration = Duration::from_secs(1);

/// State of a `--standalone-plotter` process.
pub struct Standalone {
    lock: OwnerLock,
    baud: u32,
    paused: bool,
    last_poll: Instant,
    last_beat: Instant,
    last_retry: Instant,
}

impl App {
    /// Start as a standalone plotter on `port`.
    pub fn start_standalone(&mut self, port: &str, baud: Option<u32>) {
        let baud = baud.unwrap_or_else(|| self.effective_baud());
        let cache = self
            .paths
            .as_ref()
            .map_or_else(std::env::temp_dir, |p| p.cache_dir.clone());
        match OwnerLock::claim(&cache, port) {
            Ok(lock) => {
                let now = Instant::now();
                self.standalone = Some(Standalone {
                    lock,
                    baud,
                    paused: false,
                    last_poll: now,
                    last_beat: now,
                    last_retry: now,
                });
            }
            Err(e) => self.set_status(format!("serial lock: {e}"), true),
        }
        self.overlays.clear();
        self.open_window(
            WindowKey::Plot(port.into()),
            Content::Plot(Box::new(crate::views::serial::PlotView::new(port))),
        );
        self.connect(port, baud);
        self.set_status(
            format!("standalone plotter on {port} — uploads from the main window pause it"),
            false,
        );
    }

    /// Heartbeat, and give the port up while the main window uploads.
    pub(crate) fn poll_standalone(&mut self) {
        let Some(s) = self.standalone.as_mut() else {
            return;
        };
        let now = Instant::now();
        if now.duration_since(s.last_poll) < POLL {
            return;
        }
        s.last_poll = now;
        if now.duration_since(s.last_beat) >= HEARTBEAT {
            s.lock.heartbeat();
            s.last_beat = now;
        }
        let port = s.lock.port().to_string();
        let (pause, paused, baud) = (s.lock.pause_requested(), s.paused, s.baud);
        if pause && !paused {
            self.disconnect(&port, false, "paused while the main window uploads");
            if let Some(s) = self.standalone.as_mut() {
                s.lock.released();
                s.paused = true;
            }
            self.dirty = true;
        } else if !pause && paused {
            if let Some(s) = self.standalone.as_mut() {
                s.lock.clear_released();
                s.paused = false;
                s.last_retry = now - RETRY;
            }
        } else if !pause
            && !self.serial.contains_key(&port)
            && self
                .ws
                .windows()
                .iter()
                .any(|w| matches!(&w.content, Content::Plot(p) if p.port == port))
            && self
                .standalone
                .as_ref()
                .is_some_and(|s| now.duration_since(s.last_retry) >= RETRY)
        {
            // the board may still be re-enumerating after the upload
            if let Some(s) = self.standalone.as_mut() {
                s.last_retry = now;
            }
            if self.ports.is_empty() || self.ports.iter().any(|p| p.name == port) {
                self.connect(&port, baud);
                self.dirty = true;
            }
        }
    }

    /// `[1] Split Plotter Here` (`split`) or `[2] … New Terminal Window` (`window`).
    pub fn place_plotter(&mut self, how: &str) {
        if how == "split" {
            if self.desk.plot_split {
                self.desk.plot_split = false;
                return;
            }
            let editor = self.ws.active().id;
            self.open_serial(true);
            if let Some(i) = self.ws.windows().iter().position(|w| w.id == editor) {
                self.ws.focus(i + 1);
            }
            self.desk.plot_split = true;
            return;
        }
        let Some(port) = self.monitor_port() else {
            self.set_status(
                "no serial port — connect the board or pick a port first",
                true,
            );
            return;
        };
        let exe = match std::env::current_exe() {
            Ok(p) => lowlvl_core::paths::strip_verbatim(&p),
            Err(e) => {
                self.set_status(format!("cannot find lowlvl-cli: {e}"), true);
                return;
            }
        };
        let baud = self.effective_baud();
        let mut args = vec![
            "--standalone-plotter".to_string(),
            port.clone(),
            "--baud".to_string(),
            baud.to_string(),
        ];
        if self.offline {
            args.push("--offline".into());
        }
        let scripts = self
            .paths
            .as_ref()
            .map_or_else(std::env::temp_dir, |p| p.cache_dir.join("scripts"));
        // Serial ports are exclusive: hand this one over to the new window.
        if self.serial.contains_key(&port) {
            self.disconnect(&port, false, "handed to the standalone plotter window");
        }
        match plotwin::open_in_new_terminal(&exe, &args, &scripts) {
            Ok(()) => self.set_status(
                format!("Plotter opened in a new terminal window on {port} @ {baud}"),
                false,
            ),
            Err(e) => self.set_status(format!("could not open a terminal window: {e}"), true),
        }
    }
}
