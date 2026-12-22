// SPDX-License-Identifier: Apache-2.0
//! Background update checks: connected boards (core SDK + module firmware)
//! and the lowlvl-cli release banner. Checks never touch a board; updates
//! only run after the user picks **Update Now**.

use crate::app::App;
use crate::board_diag::{self, Failure, Runner};
use crate::msg::{AppEvent, FollowUp, JobOutcome};
use crate::overlays::Overlay;
use crate::style::Palette;
use crate::widgets::{centered, popup_block};
use lowlvl_core::theme::Slot;
use lowlvl_engine::arduino_cli::ArduinoCli;
use lowlvl_engine::boards::{
    BOARD_STATE_FILE, BoardCheck, BoardState, CheckOptions, PortHint, UpdateKind, board_is_back,
    check_detected, identify_usb, update_command, verify_cores,
};
use lowlvl_engine::proc::ToolCommand;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::views::home::Health;
use lowlvl_engine::serial::PortInfo;
use std::time::Instant;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Ask,
    Running,
    Failed,
    Rosetta,
    Complete,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    Failed,
    Recent,
    Unsupported,
}

#[derive(Debug, Default)]
struct Connected {
    since: Option<Instant>,
    attempted: bool,
    fqbn: Option<String>,
    id: u64,
    name: Option<String>,
    status: Status,
    checked: Option<Instant>,
    manual: bool,
}

#[derive(Debug, Default)]
pub struct BoardWatch {
    devices: std::collections::BTreeMap<String, Connected>,
    pub(crate) inflight: Option<u64>,
    pub retry: bool,
    pub probing: bool,
    pub phase: Phase,
    pub failure: Option<Failure>,
    pub(crate) progress: Option<(u8, String)>,
    pub scroll: usize,
    pub(crate) lines: std::collections::VecDeque<String>,
}

impl BoardWatch {
    /// `(port, fqbn)` of every identified board that is plugged in now.
    pub(crate) fn connected(&self) -> Vec<(String, String)> {
        self.devices
            .iter()
            .filter_map(|(port, d)| Some((port.clone(), d.fqbn.clone()?)))
            .collect()
    }
}

fn useful_name<'a>(name: &'a str, manufacturer: Option<&str>) -> Option<&'a str> {
    let name = name.trim();
    (!name.is_empty()
        && !manufacturer.is_some_and(|m| m.eq_ignore_ascii_case(name))
        && ![
            "Arduino",
            "Arduino LLC",
            "Arduino SA",
            "Seeed",
            "Espressif",
            "STM32",
            "Unknown",
            "USB Serial",
        ]
        .iter()
        .any(|m| m.eq_ignore_ascii_case(name)))
    .then_some(name)
}

impl BoardWatch {
    #[cfg(test)]
    pub fn capture_id(&self) -> u64 {
        self.devices.values().next().unwrap().id
    }
    pub fn retain_unchanged(&mut self, old: &[PortInfo], new: &[PortInfo]) {
        self.devices
            .retain(|port, _| old.iter().any(|p| &p.name == port && new.contains(p)));
    }
}

impl App {
    fn board_state_path(&self) -> Option<PathBuf> {
        self.paths.as_ref().map(|p| {
            p.portable_root
                .as_ref()
                .map(|r| r.join("cache"))
                .unwrap_or_else(|| p.update_state_dir())
                .join(BOARD_STATE_FILE)
        })
    }

    /// Append a line to the log file: background failures go here, not to
    /// the screen (an offline laptop should not nag).
    pub fn log_background(&self, what: &str) {
        let Some(p) = &self.paths else { return };
        let file = p.log_file();
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // keep the log small: start over past 256 KiB
        if std::fs::metadata(&file).is_ok_and(|m| m.len() > 256 * 1024) {
            let _ = std::fs::remove_file(&file);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
        {
            let _ = writeln!(f, "{} {what}", lowlvl_engine::updater::now_secs());
        }
    }

    /// The selected board, else the first USB board, else a simulated one.
    pub fn connected_board(&self) -> Option<&PortInfo> {
        self.ports
            .iter()
            .find(|p| p.is_board() && Some(&p.name) == self.selected_port.as_ref())
            .or_else(|| self.ports.iter().find(|p| p.usb.is_some()))
            .or_else(|| self.ports.iter().find(|p| p.is_sim()))
    }

    /// The port Ctrl+U and the monitor use when none was picked.
    pub(crate) fn default_board_port(&self) -> Option<String> {
        self.ports
            .iter()
            .find(|p| p.usb.is_some())
            .or_else(|| self.ports.iter().find(|p| p.is_sim()))
            .map(|p| p.name.clone())
    }

    pub fn board_name<'a>(&'a self, port: &'a PortInfo) -> &'a str {
        if self.sim_for(&port.name).is_some() {
            return &self.desk.sim.label;
        }
        let Some(usb) = &port.usb else {
            return port.chip.unwrap_or("Serial device");
        };
        let known = identify_usb(usb.vid, usb.pid);
        let product = usb
            .product
            .as_deref()
            .and_then(|v| useful_name(v, usb.manufacturer.as_deref()));
        self.boards
            .devices
            .get(&port.name)
            .and_then(|d| d.name.as_deref())
            .or_else(|| known.filter(|b| b.fqbn.is_some()).map(|b| b.name))
            .or(product)
            .or_else(|| known.map(|b| b.name))
            .or(port.chip)
            .unwrap_or("Serial device")
    }

    pub fn board_status(&self) -> (String, Health) {
        let connected = self.connected_board();
        if connected.is_some_and(PortInfo::is_sim) {
            return ("simulated board (virtual)".into(), Health::Ok);
        }
        let status = connected
            .and_then(|p| self.boards.devices.get(&p.name))
            .map(|d| d.status)
            .unwrap_or_default();
        let (s, h) = match status {
            Status::Checking => ("checking...", Health::Info),
            Status::Current => ("up to date", Health::Ok),
            Status::Available => ("update available", Health::Warn),
            Status::Recent => ("recent core check · retry manually", Health::Info),
            Status::Failed => ("check failed", Health::Warn),
            Status::Unsupported => ("unsupported board", Health::Info),
            Status::Idle if self.offline => ("offline", Health::Info),
            Status::Idle if !self.config.updates.auto_check_board_updates => {
                ("automatic checks off", Health::Info)
            }
            Status::Idle if connected.is_none() => ("no board connected", Health::Info),
            Status::Idle
                if self
                    .toolchains
                    .as_ref()
                    .is_some_and(|tc| tc.path("arduino-cli").is_none()) =>
            {
                ("arduino-cli unavailable", Health::Warn)
            }
            Status::Idle => ("waiting to check", Health::Info),
        };
        (s.into(), h)
    }

    pub fn board_ports_changed(&mut self) {
        self.boards.devices.retain(|port, _| {
            self.ports
                .iter()
                .any(|p| p.name == *port && p.usb.is_some())
        });
        for p in self.ports.iter().filter(|p| p.usb.is_some()) {
            if !self.boards.devices.contains_key(&p.name) {
                self.boards.devices.insert(
                    p.name.clone(),
                    Connected {
                        id: self.ws.fresh_id(),
                        since: p
                            .usb
                            .as_ref()
                            .filter(|u| u.vid == 0x303a)
                            .map(|_| Instant::now()),
                        ..Default::default()
                    },
                );
            }
        }
        self.maybe_check_boards();
    }

    pub fn board_settings_changed(&mut self) {
        for d in self.boards.devices.values_mut() {
            if d.manual {
                continue;
            }
            if !self.config.updates.auto_check_board_updates {
                d.status = Status::Idle;
            } else if d.status == Status::Idle {
                d.checked = None;
            }
        }
        self.maybe_check_boards();
    }

    pub fn check_connected_board(&mut self) {
        let Some(port) = self.connected_board().map(|p| p.name.clone()) else {
            self.set_status("No board connected", true);
            return;
        };
        if self.offline {
            self.set_status("Board checks unavailable in offline mode", true);
            return;
        }
        if self
            .toolchains
            .as_ref()
            .is_some_and(|tc| tc.path("arduino-cli").is_none())
        {
            self.set_status("arduino-cli unavailable", true);
            return;
        }
        if let Some(d) = self.boards.devices.get_mut(&port) {
            if d.status == Status::Checking {
                self.set_status("Board check already in progress", false);
                return;
            }
            d.manual = true;
            d.checked = None;
            self.set_status("Checking board for updates...", false);
            self.maybe_check_boards();
        }
    }

    pub fn maybe_check_boards(&mut self) {
        if !self.started
            || self.desk.dialog.is_some()
            || self.boards.inflight.is_some()
            || self.job.is_some()
            || self.handoff.is_some()
            || self
                .overlays
                .iter()
                .any(|o| matches!(o, Overlay::BoardUpdate { .. }))
        {
            return;
        }
        let Some(tc) = &self.toolchains else { return };
        let Some(cli) = tc.path("arduino-cli") else {
            return;
        };
        let auto = self.config.updates.auto_check_board_updates && !self.offline;
        let hours = self.config.updates.board_update_check_cooldown_hours;
        let interval = u64::from(hours.max(1)) * 3600;
        let root = self.package_root();
        let Some((port, d)) = self
            .boards
            .devices
            .iter_mut()
            .filter(|(_, d)| {
                d.manual
                    || (d.checked.is_none() && stable(d.since))
                    || (auto && d.checked.is_some_and(|t| t.elapsed().as_secs() >= interval))
            })
            .min_by_key(|(_, d)| !d.manual)
        else {
            return;
        };
        let Some(usb) = self
            .ports
            .iter()
            .find(|p| p.name == *port)
            .and_then(|p| p.usb.as_ref())
        else {
            return;
        };
        let manual = std::mem::take(&mut d.manual);
        let fw = tc.path("arduino-fwuploader").map(Path::to_path_buf);
        let cli = cli.to_owned();
        let check = manual || auto;
        let id = d.id;
        if check {
            self.dirty = true;
            d.status = Status::Checking;
        }
        self.boards.inflight = Some(id);
        let uses_port = self.selected_port.as_ref() == Some(port)
            || self.ports.iter().filter(|p| p.usb.is_some()).count() == 1;
        let hint = PortHint {
            port: port.clone(),
            vid: usb.vid,
            pid: usb.pid,
            serial: usb.serial_number.clone(),
            project_fqbn: self
                .project
                .as_ref()
                .and_then(|p| p.env(self.env_name.as_deref()))
                .and_then(|(_, e)| e.fqbn.clone())
                .filter(|_| uses_port),
        };
        let manufacturer = usb.manufacturer.clone();
        let product = usb.product.clone().unwrap_or_default();
        let shared = (usb.vid, usb.pid) == (0x303a, 0x1001);
        let probe = shared
            && (manual || !d.attempted)
            && !self.serial.contains_key(port)
            && !self.desk.bridge.open;
        d.attempted |= probe;
        self.boards.probing = probe;
        let state = self.board_state_path();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let cli = ArduinoCli::new(cli);
            let detected = cli.board_list().await;
            let matched = detected
                .as_ref()
                .ok()
                .and_then(|ds| ds.iter().find(|d| d.address == hint.port))
                .and_then(|d| d.boards.first());
            let name = matched
                .and_then(|b| useful_name(&b.name, manufacturer.as_deref()))
                .map(str::to_owned);
            use crate::identity::{flat, known, remember, resolve};
            let cache = root.join("config/known-boards.toml");
            let serial = hint.serial.as_deref().unwrap_or_default();
            let known =
                known(&cache, serial).filter(|b| !shared || b.fqbn.starts_with("esp32:esp32:"));
            let usb = identify_usb(hint.vid, hint.pid);
            let mut board = known
                .or_else(|| resolve(&product, false).filter(|b| b.name.starts_with("XIAO")))
                .or_else(|| {
                    matched.and_then(|b| {
                        resolve(&b.fqbn, false)
                            .filter(|b| b.name.starts_with("XIAO"))
                            .or_else(|| {
                                resolve(&b.name, false).filter(|b| b.name.starts_with("XIAO"))
                            })
                    })
                });
            if board.is_none()
                && !shared
                && let Some(f) = usb.and_then(|b| b.fqbn)
            {
                board = resolve(f, false)
                    .filter(|b| b.name.starts_with("XIAO") || b.name.starts_with("Arduino UNO R4"));
            }
            if board.is_none() && probe {
                board = crate::identity::probe(
                    &root,
                    &hint.port,
                    flat(&format!("{manufacturer:?}{product}")).contains("seeed")
                        || flat(&product).contains("xiao"),
                )
                .await;
            }
            let board = board.or_else(|| {
                if shared {
                    resolve(&product, false).or_else(|| {
                        matched
                            .filter(|_| {
                                detected.as_ref().is_ok_and(|ds| {
                                    ds.iter()
                                        .any(|d| d.address == hint.port && d.boards.len() == 1)
                                })
                            })
                            .and_then(|b| resolve(&b.name, false))
                    })
                } else {
                    matched.filter(|b| !b.fqbn.is_empty()).cloned().or_else(|| {
                        usb.and_then(|b| {
                            Some(lowlvl_engine::arduino_cli::BoardMatch {
                                name: b.name.into(),
                                fqbn: b.fqbn?.into(),
                            })
                        })
                    })
                }
            });
            let board = board.map(|b| {
                resolve(&b.fqbn, false)
                    .filter(|r| r.fqbn.eq_ignore_ascii_case(&b.fqbn))
                    .unwrap_or(b)
            });
            if let Some(b) = &board
                && !serial.is_empty()
                && !serial.chars().all(|c| c == '0')
            {
                remember(&cache, serial, b)
            }
            let name = board
                .as_ref()
                .filter(|b| useful_name(&b.name, manufacturer.as_deref()).is_some())
                .map(|b| b.name.clone())
                .or(name);
            let _ = tx.send(AppEvent::BoardIdentified {
                id,
                name,
                fqbn: board.map(|b| b.fqbn),
            });
            let result = if !check {
                Ok(None)
            } else if matched.is_none()
                && identify_usb(hint.vid, hint.pid).is_none()
                && hint.project_fqbn.is_none()
            {
                match detected {
                    Err(e) => Err(e.to_string()),
                    Ok(_) => Err("unsupported board".into()),
                }
            } else {
                let opts = CheckOptions {
                    cli: &cli,
                    fwuploader: fw.as_deref(),
                    state_path: state.as_deref(),
                    cooldown_hours: if manual { 0 } else { hours },
                    skipped: &[],
                };
                check_detected(&hint, &opts, &detected.unwrap_or_default()).await
            };
            let _ = tx.send(AppEvent::BoardChecked {
                id,
                manual,
                check,
                result,
            });
        });
    }

    pub fn board_target(&self, port: &str) -> Option<String> {
        if let Some(live) = self.sim_for(port) {
            return Some(live.fqbn()).filter(|f| !f.is_empty());
        }
        self.boards.devices.get(port)?.fqbn.clone()
    }
    pub fn choose_board(&mut self, port: &str, fqbn: &str, label: &str) {
        let b = crate::identity::resolve(fqbn, false)
            .filter(|b| b.fqbn.eq_ignore_ascii_case(fqbn))
            .unwrap_or_else(|| lowlvl_engine::arduino_cli::BoardMatch {
                name: label.into(),
                fqbn: fqbn.into(),
            });
        if let Some(d) = self.boards.devices.get_mut(port) {
            d.fqbn = Some(b.fqbn.clone());
            d.name = Some(b.name.clone());
        }
        if let Some(id) = self
            .ports
            .iter()
            .find(|p| p.name == port)
            .and_then(|p| p.usb.as_ref()?.serial_number.as_deref())
            .filter(|s| !s.chars().all(|c| c == '0'))
        {
            crate::identity::remember(
                &self.package_root().join("config/known-boards.toml"),
                id,
                &b,
            )
        }
    }
    pub fn board_identified(&mut self, id: u64, name: Option<String>, fqbn: Option<String>) {
        self.boards.probing = false;
        let mut plugged = None;
        if let Some((port, d)) = self.boards.devices.iter_mut().find(|(_, d)| d.id == id) {
            if d.fqbn.is_none() || fqbn.is_some() {
                d.name = name;
                d.fqbn = fqbn;
            }
            if let Some(f) = &d.fqbn {
                plugged = Some((port.clone(), d.name.clone(), f.clone()));
            }
            self.dirty = true;
        }
        // Add it to My Boards; install only the core it needs.
        if let Some((port, name, fqbn)) = plugged {
            self.desk.plugged = Some((name, fqbn, port));
        }
    }

    pub fn board_checked(
        &mut self,
        id: u64,
        manual: bool,
        check: bool,
        result: Result<Option<BoardCheck>, String>,
    ) {
        self.boards.inflight = None;
        if let Some((port, d)) = self.boards.devices.iter_mut().find(|(_, d)| d.id == id) {
            d.checked = Some(Instant::now());
            let port = port.clone();
            if check && (manual || self.config.updates.auto_check_board_updates) {
                match result {
                    Ok(Some(mut c)) => {
                        d.status = Status::Available;
                        if let Some(info) = self.ports.iter().find(|p| p.name == port) {
                            c.board = self.board_name(info).to_owned();
                        }
                        self.reset_board_attempt();
                        self.overlays
                            .push(Overlay::BoardUpdate { check: c, sel: 0 });
                    }
                    Ok(None) => {
                        d.status = Status::Current;
                        if manual {
                            self.set_status("Board is up to date", false);
                        }
                    }
                    Err(e) => {
                        d.status = if e.starts_with("recent core check") {
                            Status::Recent
                        } else if e == "unsupported board" {
                            Status::Unsupported
                        } else {
                            Status::Failed
                        };
                        self.log_background(&format!("Board check ({port}): {e}"));
                        if manual {
                            self.set_status(format!("Board check: {e}"), true);
                        }
                    }
                }
            } else if !check && self.config.updates.auto_check_board_updates && !self.offline {
                d.checked = None;
            }
        }
        self.dirty = true;
        self.maybe_check_boards();
    }

    /// Forget everything about the previous attempt: an old error, log path
    /// or progress line must never show up in a fresh one.
    pub fn reset_board_attempt(&mut self) {
        self.boards.phase = Phase::Ask;
        self.boards.failure = None;
        self.boards.lines.clear();
        self.boards.progress = None;
        self.boards.scroll = 0;
    }

    pub fn board_answer(&mut self, check: &BoardCheck, yes: bool) -> bool {
        match self.boards.phase {
            Phase::Running => return true,
            Phase::Complete => return false,
            Phase::Ask | Phase::Rosetta | Phase::Failed => {}
        }
        if !yes {
            self.set_status(format!("{}: update available", check.board), false);
            return false;
        }
        let connected = self
            .ports
            .iter()
            .filter(|p| p.name == check.port)
            .filter_map(|p| p.usb.as_ref())
            .any(|u| {
                lowlvl_engine::boards::board_key(
                    u.vid,
                    u.pid,
                    u.serial_number.as_deref(),
                    &check.port,
                ) == check.key
            });
        if !connected || self.offline {
            self.set_status("Board disconnected or offline. Check again.", true);
            return false;
        }
        self.board_update_start(check.clone());
        true
    }

    pub fn board_line(&mut self, line: String) {
        for part in line
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(p) = progress(part) {
                self.boards.progress = Some(p);
                continue;
            }
            let s: String = part.chars().take(256).collect();
            if self.boards.lines.iter().rev().take(12).any(|l| l == &s) {
                continue;
            }
            if self.boards.lines.len() == 96 {
                self.boards.lines.pop_front();
            }
            self.boards.lines.push_back(s);
        }
    }

    pub fn board_finished(&mut self, ok: bool, summary: String) {
        if ok {
            self.boards.phase = Phase::Complete;
            self.boards.progress = Some((100, "Verified".into()));
            self.board_line(summary);
            if let Some(Overlay::BoardUpdate { check, .. }) = self.overlays.last()
                && let Some(d) = self.boards.devices.get_mut(&check.port)
            {
                d.status = Status::Current;
                d.checked = Some(Instant::now());
            }
        } else {
            self.boards.phase = if self.boards.failure.as_ref().is_some_and(|f| f.retry) {
                Phase::Rosetta
            } else {
                Phase::Failed
            };
            self.board_line(summary);
        }
        self.dirty = true;
    }

    fn board_update_start(&mut self, check: BoardCheck) {
        let Some(tc) = &self.toolchains else { return };
        let Some(cli) = tc.path("arduino-cli").map(ArduinoCli::new) else {
            self.set_status("arduino-cli is not installed", true);
            return;
        };
        let fw = tc.path("arduino-fwuploader").map(Path::to_path_buf);
        let mut cmds = Vec::new();
        for u in &check.updates {
            match update_command(u, &check.port, &cli, fw.as_deref()) {
                Ok(c) => cmds.push((u.clone(), c)),
                Err(e) => {
                    self.set_status(format!("{}: {e}", u.label()), true);
                    return;
                }
            }
        }
        if self.job.is_some() {
            self.set_status("Wait for the current job to finish", true);
            return;
        }
        let jt = self.register_job(crate::workspace::WindowKey::Output("Board update".into()));
        let retrying = self.boards.phase == Phase::Rosetta;
        // A retry resumes at the step that failed; nothing else carries over.
        let start = self.boards.failure.as_ref().map_or(0, |f| f.step);
        self.reset_board_attempt();
        let logs = self
            .paths
            .as_ref()
            .map(|p| p.log_dir())
            .unwrap_or_else(std::env::temp_dir);
        self.boards.phase = Phase::Running;
        // free the port; job completion hands it back to the monitor
        self.release_port(&check.port);
        let state = self.board_state_path();
        let task = tokio::spawn(async move {
            let mut done = Vec::new();
            let fail = |failure: Failure| {
                let summary = failure.reason.clone();
                jt.event(AppEvent::BoardFailure {
                    job: jt.id,
                    failure,
                });
                jt.done(JobOutcome {
                    success: false,
                    summary,
                    diagnostics: None,
                    follow: FollowUp::None,
                });
            };
            let mut runner = Runner {
                jt: &jt,
                check: &check,
                logs: &logs,
                step: start,
                retrying,
            };
            if retrying {
                jt.line("Installing Rosetta 2…", false);
                let install = ToolCommand::new("/usr/sbin/softwareupdate")
                    .args(["--install-rosetta", "--agree-to-license"])
                    .timeout(std::time::Duration::from_secs(900));
                if let Err(f) = runner.run(&install, true, false).await {
                    fail(f);
                    return;
                }
                jt.line("Rosetta verified. Retrying…", false);
            }
            for (step, (u, cmd)) in cmds.into_iter().enumerate().skip(start) {
                runner.step = step;
                let firmware = matches!(u.kind, UpdateKind::Firmware { .. });
                jt.line(
                    format!(
                        "▶ {} {}: {} → {}",
                        u.label(),
                        u.subject(),
                        u.current.as_deref().unwrap_or("not installed"),
                        u.latest
                    ),
                    false,
                );
                if firmware {
                    jt.line("⚠ Do not unplug USB until this finishes.", true);
                }
                let needs_translation = firmware
                    && board_diag::SILICON
                    && !retrying
                    && check.fqbn.as_deref() == Some("arduino:renesas_uno:unor4wifi")
                    && !board_diag::translated().await;
                if let Err(f) = runner.run(&cmd, false, needs_translation).await {
                    fail(f);
                    return;
                }
                if firmware {
                    // The flash tool's exit code 0 is the proof. Record it now so
                    // a slow USB re-enumeration can never re-offer the same flash.
                    if let Some(path) = &state {
                        BoardState::record_firmware(path, &check.key, &u.latest);
                    }
                } else {
                    // Installer archives are never needed again (best effort).
                    let _ = cli.cache_clean_command().run().await;
                }
                done.push(format!("{} {}", u.subject(), u.latest));
            }
            jt.line("100% Verifying board...", false);
            let firmware = check
                .updates
                .iter()
                .any(|u| matches!(u.kind, UpdateKind::Firmware { .. }));
            // Cores live in arduino-cli's data folder: verify them there, never
            // through the USB port (which may be re-enumerating right now).
            if check
                .updates
                .iter()
                .any(|u| matches!(u.kind, UpdateKind::Core { .. }))
            {
                let mut why = String::new();
                let mut verified = false;
                for attempt in 0..3 {
                    if attempt > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                    match cli.core_list().await {
                        Ok(cores) => match verify_cores(&cores, &check.updates) {
                            Ok(()) => {
                                verified = true;
                                break;
                            }
                            Err(e) => why = e,
                        },
                        Err(e) => why = format!("arduino-cli core list failed: {e}"),
                    }
                }
                if !verified {
                    fail(runner.verification_failure(why).await);
                    return;
                }
            }
            // After a flash, USB CDC boards reset and re-enumerate (sometimes on
            // another port). Wait for it, but a slow board is a note, not a failure.
            if firmware {
                let until = std::time::Instant::now() + REENUMERATE;
                let mut back = false;
                while std::time::Instant::now() < until {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    if cli
                        .board_list()
                        .await
                        .is_ok_and(|ports| board_is_back(&ports, &check.port, &check.key))
                    {
                        back = true;
                        break;
                    }
                }
                if !back {
                    jt.line(
                        "⚠ The board has not reappeared on USB yet. Unplug it and plug it back in if it does not show up.",
                        true,
                    );
                }
            }
            if let Some(path) = state {
                let mut saved = BoardState::load(&path);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                saved.checked.insert(check.key.clone(), now);
                for u in &check.updates {
                    match &u.kind {
                        UpdateKind::Firmware { .. } => {
                            saved.firmware.insert(check.key.clone(), u.latest.clone());
                        }
                        UpdateKind::Core { platform, .. } => {
                            saved.checked.insert(format!("current/{platform}"), now);
                        }
                    }
                }
                saved.save(&path);
            }
            jt.done(JobOutcome {
                success: true,
                summary: format!("✔ Updated {}: {}", check.board, done.join(", ")),
                diagnostics: None,
                follow: FollowUp::None,
            });
        });
        self.set_job_task(task.abort_handle());
    }

    // ---- start-up --------------------------------------------------------

    /// Only the persisted board opt-in allows background network checks.
    pub fn after_first_frame(&mut self) {
        self.started = true;
        // The theme picker owns the very first launch; never stack both.
        let existing = self.config.first_run_completed && self.overlays.is_empty();
        self.maybe_show_changelog(existing);
        self.maybe_check_boards();
    }

    // ---- lowlvl-cli release banner ---------------------------------------

    /// The Home banner text while a newer release waits.
    pub fn cli_update_banner(&self) -> Option<String> {
        let rel = self
            .cli_update
            .as_ref()
            .filter(|_| !self.cli_banner_hidden)?;
        Some(format!(
            "⬆ Update available: lowlvl-cli v{} (current v{}) — [U] Update Now  [S] Skip Version  [Esc] Later",
            rel.version,
            env!("CARGO_PKG_VERSION")
        ))
    }

    /// Keys for the banner; `true` when handled.
    pub fn cli_banner_key(&mut self, code: ratatui::crossterm::event::KeyCode) -> bool {
        use ratatui::crossterm::event::KeyCode;
        if self.cli_update_banner().is_none() {
            return false;
        }
        match code {
            KeyCode::Char('u' | 'U') => {
                if let Some(rel) = self.cli_update.clone() {
                    self.cli_banner_hidden = true;
                    self.install_update(rel);
                }
                true
            }
            KeyCode::Char('s' | 'S') => {
                if let Some(rel) = self.cli_update.take() {
                    self.config.updates.skipped_cli_version = rel.version.clone();
                    self.save_config();
                    self.set_status(
                        format!(
                            "skipping lowlvl-cli {} (Help ▸ Check for Updates still offers it)",
                            rel.version
                        ),
                        false,
                    );
                }
                true
            }
            KeyCode::Esc => {
                self.cli_banner_hidden = true;
                true
            }
            _ => false,
        }
    }
}

/// How long to wait for a USB board to come back after a firmware flash.
const REENUMERATE: std::time::Duration = std::time::Duration::from_secs(8);

fn stable(since: Option<Instant>) -> bool {
    since.is_none_or(|i| i.elapsed() >= std::time::Duration::from_millis(1500))
}
#[test]
fn reset_delay() {
    assert!(!stable(Some(Instant::now())));
    assert!(stable(Some(
        Instant::now() - std::time::Duration::from_secs(2)
    )));
}
fn activity(width: usize) -> usize {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        / 120) as usize
        % width
}
fn progress(line: &str) -> Option<(u8, String)> {
    let (before, after) = line.rsplit_once('%')?;
    let (name, number) = before
        .trim_end()
        .rsplit_once(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(("", before.trim()));
    let percent = number.parse::<f32>().ok()?;
    if !(0.0..=100.0).contains(&percent) {
        return None;
    }
    let n = percent.round() as u8;
    (n <= 100).then(|| {
        (
            n,
            if before.contains("MB") || before.contains("MiB") {
                name.trim().chars().take(58).collect()
            } else {
                after.trim().chars().take(30).collect()
            },
        )
    })
}
#[test]
fn overwrite_progress() {
    let samples: Vec<_> = "[===] 30%\r[=====] 82% · Page 10/12"
        .split('\r')
        .filter_map(progress)
        .collect();
    assert_eq!(samples.last(), Some(&(82, "· Page 10/12".to_owned())));
    assert_eq!(progress("failed"), None);
}
pub fn board_area(screen: Rect) -> Rect {
    centered(
        screen,
        92.min(screen.width),
        23.min(screen.height.saturating_sub(2)),
    )
}

pub fn board_click(screen: Rect, x: u16, y: u16) -> Option<bool> {
    let r = board_area(screen);
    if y != r.bottom().saturating_sub(2) || x < r.x {
        return None;
    }
    match x - r.x {
        2..=8 => Some(true),
        11..=16 => Some(false),
        _ => None,
    }
}

pub fn render_board_prompt(
    f: &mut Frame,
    screen: Rect,
    pal: &Palette,
    c: &BoardCheck,
    sel: usize,
    watch: &BoardWatch,
) {
    let mut lines: Vec<Line> = Vec::new();
    let label = |k: &str, v: String| {
        Line::from(vec![
            Span::styled(format!(" {k:<8}"), pal.fg(Slot::UiMuted)),
            Span::styled(v, pal.fg(Slot::UiFg)),
        ])
    };
    lines.push(label("Board", c.board.clone()));
    lines.push(label("Port", c.port.clone()));
    if let Some(f) = &c.fqbn {
        lines.push(label("FQBN", f.clone()));
    }
    lines.push(Line::from(""));
    let mut firmware = false;
    for u in &c.updates {
        firmware |= matches!(u.kind, UpdateKind::Firmware { .. });
        lines.push(Line::from(vec![
            Span::styled(format!(" {:<15}", u.label()), pal.fg(Slot::UiAccent)),
            Span::styled(format!("{}  ", u.subject()), pal.fg(Slot::UiFg)),
            Span::styled(
                u.current.clone().unwrap_or_else(|| {
                    if matches!(u.kind, UpdateKind::Core { .. }) {
                        "not installed".into()
                    } else {
                        "unknown".into()
                    }
                }),
                pal.fg(Slot::UiMuted),
            ),
            Span::styled(" → ", pal.fg(Slot::UiMuted)),
            Span::styled(u.latest.clone(), pal.fg(Slot::DiagInfo)),
        ]));
    }
    lines.push(Line::from(""));
    if firmware {
        lines.push(Line::from(Span::styled(
            " ⚠ Do not unplug USB during the firmware update. The board's sketch is replaced; upload it again afterwards.",
            pal.fg(Slot::DiagWarning),
        )));
        if c.updates
            .iter()
            .any(|u| matches!(u.kind, UpdateKind::Firmware { .. }) && u.current.is_none())
        {
            lines.push(Line::from(Span::styled(
                " The installed firmware version cannot be read without flashing, so it shows as unknown.",
                pal.fg(Slot::UiMuted),
            )));
        }
    } else {
        lines.push(Line::from(Span::styled(
            " Core updates go to arduino-cli's data folder; the board itself is not touched.",
            pal.fg(Slot::UiMuted),
        )));
    }
    lines.push(Line::from(""));
    let area = board_area(screen);
    crate::hover::modal(f, area);
    let block = popup_block("Board Update Available", pal);
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height == 0 {
        return;
    }
    let body = Rect {
        height: inner.height - 1,
        ..inner
    }
    .inner(ratatui::layout::Margin::new(2, 1));
    if let Some(error) = &watch.failure {
        let mut detail = vec![
            label("Board", c.board.clone()),
            Line::from(""),
            Line::styled(error.reason.clone(), pal.fg(Slot::DiagWarning)),
            Line::from(error.fix.clone()),
        ];
        if !error.detail.is_empty() {
            detail.push(Line::from(""));
            detail.push(Line::from(vec![
                Span::styled("Cause: ", pal.fg(Slot::UiMuted)),
                Span::styled(error.detail.clone(), pal.fg(Slot::DiagError)),
            ]));
        }
        if error.retry {
            detail.push(Line::from(
                "R installs Rosetta 2 and accepts Apple's license. Esc cancels.",
            ));
        }
        if let Some(path) = &error.path {
            detail.push(Line::from(""));
            detail.push(Line::from(format!("Log saved: {}", path.display())));
        }
        f.render_widget(
            Paragraph::new(detail)
                .style(pal.base())
                .wrap(Wrap { trim: false }),
            body,
        );
    } else if watch.phase == Phase::Ask {
        f.render_widget(
            Paragraph::new(lines)
                .style(pal.base())
                .wrap(Wrap { trim: false }),
            body,
        );
    } else {
        let mut output = vec![
            label("Board", c.board.clone()),
            label("Port", c.port.clone()),
        ];
        let width = (body.width as usize).saturating_sub(44).clamp(10, 40);
        let (fill, label) = match &watch.progress {
            Some((n, extra)) => (width * usize::from(*n) / 100, format!("{n}% {extra}")),
            None => (crate::boardglue::activity(width), "Working…".to_owned()),
        };
        output.push(Line::from(""));
        output.push(Line::styled(
            format!(
                " [{}{}] {label}",
                "█".repeat(fill),
                "░".repeat(width - fill)
            ),
            pal.fg(Slot::UiAccent),
        ));
        output.push(Line::from(""));
        let end = watch
            .lines
            .len()
            .saturating_sub(watch.scroll.min(watch.lines.len().saturating_sub(1)));
        let start = end.saturating_sub(usize::from(body.height.saturating_sub(5)));
        output.extend(watch.lines.range(start..end).map(|l| {
            Line::from(format!(
                " {}",
                crate::editor::view::clip(l, body.width.saturating_sub(1) as usize)
            ))
        }));
        f.render_widget(
            Paragraph::new(output)
                .style(pal.base())
                .wrap(Wrap { trim: false }),
            body,
        );
    }
    let footer = match watch.phase {
        Phase::Ask => {
            let button = |i, text| {
                Span::styled(
                    text,
                    if sel == i {
                        pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiAccent))
                    } else {
                        pal.fg(Slot::UiFg)
                    },
                )
            };
            Line::from(vec![
                Span::raw(" "),
                button(0, "[Y] Yes"),
                Span::raw("  "),
                button(1, "[N] No"),
                Span::raw("   Update now?"),
            ])
        }
        Phase::Running => Line::styled(
            if c.updates
                .iter()
                .all(|u| matches!(u.kind, UpdateKind::Core { .. }))
            {
                " Updating… [Esc] Cancel download"
            } else {
                " Updating… Do not disconnect the board."
            },
            pal.fg(Slot::UiAccent),
        ),
        Phase::Complete => Line::styled(
            " ✔ Board update complete (up to date) · [Enter / Esc] Close",
            pal.fg(Slot::UiOk),
        ),
        Phase::Rosetta => Line::styled(
            " [R] Install Rosetta 2 & Retry  [Esc] Cancel",
            pal.fg(Slot::UiAccent),
        ),
        Phase::Failed => Line::styled(
            if watch.failure.as_ref().is_some_and(|f| f.path.is_some()) {
                " [Enter] Open Log  [Esc] Close  [R] Retry"
            } else {
                " [Esc] Close  [R] Retry"
            },
            pal.fg(Slot::DiagError),
        ),
    };
    f.render_widget(
        Paragraph::new(footer),
        Rect {
            y: inner.bottom() - 1,
            height: 1,
            ..inner
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use lowlvl_engine::boards::BoardUpdate;

    fn screen(w: u16, h: u16, draw: impl FnOnce(&mut Frame)) -> String {
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        t.draw(draw).unwrap();
        let buf = t.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn board_click_tracks_centered_buttons() {
        for screen in [Rect::new(0, 0, 80, 24), Rect::new(0, 0, 155, 43)] {
            let r = board_area(screen);
            let y = r.bottom() - 2;
            assert_eq!(board_click(screen, r.x + 2, y), Some(true));
            assert_eq!(board_click(screen, r.x + 11, y), Some(false));
            assert_eq!(board_click(screen, r.x + 1, y), None);
        }
        assert_eq!(useful_name("Arduino", None), None);
        assert_eq!(
            useful_name("Arduino UNO R4 WiFi", Some("Arduino")),
            Some("Arduino UNO R4 WiFi")
        );
    }

    #[test]
    fn board_prompt_shows_everything_the_user_decides_on() {
        let reg = lowlvl_core::theme::ThemeRegistry::load(None);
        let pal = Palette::new(reg.resolve("Lowlvl Dark").0);
        let check = BoardCheck {
            port: "/dev/ttyACM0".into(),
            board: "Arduino UNO R4 WiFi".into(),
            fqbn: Some("arduino:renesas_uno:unor4wifi".into()),
            key: "2341:1002:SN1".into(),
            updates: vec![
                BoardUpdate {
                    kind: UpdateKind::Core {
                        platform: "arduino:renesas_uno".into(),
                        installed: true,
                    },
                    current: Some("1.2.0".into()),
                    latest: "1.3.2".into(),
                },
                BoardUpdate {
                    kind: UpdateKind::Firmware {
                        fqbn: "arduino:renesas_uno:unor4wifi".into(),
                        module: "ESP32-S3".into(),
                    },
                    current: None,
                    latest: "0.5.2".into(),
                },
            ],
        };
        for (w, h) in [(100, 30), (80, 24)] {
            let s = screen(w, h, |f| {
                render_board_prompt(f, f.area(), &pal, &check, 0, &BoardWatch::default())
            });
            for want in [
                "Board Update Available",
                "Arduino UNO R4 WiFi",
                "/dev/ttyACM0",
                "Board Core SDK",
                "1.2.0 → 1.3.2",
                "Board Firmware",
                "unknown → 0.5.2",
                "Do not unplug USB",
                "[Y] Yes",
                "[N] No",
            ] {
                assert!(s.contains(want), "{w}x{h}: missing {want:?}\n{s}");
                if std::env::var_os("LOWLVL_SHOW").is_some() {
                    println!("{s}");
                }
            }
        }
    }
}
