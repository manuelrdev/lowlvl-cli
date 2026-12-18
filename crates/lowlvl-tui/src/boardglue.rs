// SPDX-License-Identifier: Apache-2.0
//! Background update checks: connected boards (core SDK + module firmware)
//! and the lowlvl-cli release banner. Checks never touch a board; updates
//! only run after the user picks **Update Now**.

use crate::app::App;
use crate::msg::{AppEvent, FollowUp, JobOutcome};
use crate::overlays::Overlay;
use crate::style::Palette;
use crate::widgets::{centered, popup_block};
use lowlvl_core::theme::Slot;
use lowlvl_engine::arduino_cli::ArduinoCli;
use lowlvl_engine::boards::{
    BOARD_STATE_FILE, BoardCheck, BoardState, CheckOptions, PortHint, UpdateKind, check_board,
    update_command,
};
use lowlvl_engine::proc::ProcEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

/// The three answers of the board update prompt, in button order.
pub const BOARD_CHOICES: [&str; 3] = ["Update Now", "Skip This Version", "Remind Later"];

#[derive(Debug, Default)]
pub struct BoardWatch {
    /// `port|vid:pid` of USB ports present at the last scan.
    seen: std::collections::HashSet<String>,
    /// Ports waiting for a check.
    pending: std::collections::VecDeque<String>,
    inflight: bool,
    /// Board keys answered with **Remind Later** this session.
    later: std::collections::HashSet<String>,
    /// Results waiting for the prompt (one prompt at a time).
    queue: std::collections::VecDeque<BoardCheck>,
}

impl App {
    fn board_state_path(&self) -> Option<PathBuf> {
        self.paths
            .as_ref()
            .map(|p| p.update_state_dir().join(BOARD_STATE_FILE))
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

    /// New USB ports since the last scan are queued for a check.
    pub fn board_ports_changed(&mut self) {
        let now: std::collections::HashSet<String> = self
            .ports
            .iter()
            .filter_map(|p| {
                p.usb
                    .as_ref()
                    .map(|u| format!("{}|{:04x}:{:04x}", p.name, u.vid, u.pid))
            })
            .collect();
        for id in now.difference(&self.boards.seen) {
            if let Some((port, _)) = id.split_once('|')
                && !self.boards.pending.iter().any(|p| p == port)
            {
                self.boards.pending.push_back(port.to_string());
            }
        }
        self.boards.seen = now;
        self.maybe_check_boards();
    }

    fn board_checks_enabled(&self) -> bool {
        self.config.updates.auto_check_board_updates && !self.offline && self.started
    }

    /// Start the next queued check when nothing else uses the boards.
    pub fn maybe_check_boards(&mut self) {
        if !self.board_checks_enabled()
            || self.boards.inflight
            || self.job.is_some()
            || self.handoff.is_some()
        {
            return;
        }
        let Some(tc) = &self.toolchains else { return };
        let Some(cli) = tc.path("arduino-cli").map(Path::to_path_buf) else {
            self.boards.pending.clear();
            return;
        };
        let fw = tc.path("arduino-fwuploader").map(Path::to_path_buf);
        let project_fqbn = self.project.as_ref().and_then(|p| {
            p.env(self.env_name.as_deref())
                .and_then(|(_, e)| e.fqbn.clone())
        });
        while let Some(port) = self.boards.pending.pop_front() {
            let Some(info) = self.ports.iter().find(|p| p.name == port) else {
                continue;
            };
            let Some(usb) = info.usb.clone() else {
                continue;
            };
            // the project FQBN only describes the port the project uses
            let uses_port = self.selected_port.as_deref() == Some(port.as_str())
                || self.ports.iter().filter(|p| p.usb.is_some()).count() == 1;
            let hint = PortHint {
                port,
                vid: usb.vid,
                pid: usb.pid,
                serial: usb.serial_number.clone(),
                project_fqbn: project_fqbn.clone().filter(|_| uses_port),
            };
            let state = self.board_state_path();
            let cooldown = self.config.updates.board_update_check_cooldown_hours;
            let skipped = self.config.updates.skipped_board_updates.clone();
            let (cli, fw) = (cli.clone(), fw.clone());
            let tx = self.tx.clone();
            self.boards.inflight = true;
            tokio::spawn(async move {
                let cli = ArduinoCli::new(cli);
                let opts = CheckOptions {
                    cli: &cli,
                    fwuploader: fw.as_deref(),
                    state_path: state.as_deref(),
                    cooldown_hours: cooldown,
                    skipped: &skipped,
                };
                let r = check_board(&hint, &opts).await;
                let _ = tx.send(AppEvent::BoardChecked {
                    port: hint.port,
                    result: r,
                });
            });
            return;
        }
    }

    pub fn board_checked(&mut self, port: &str, result: Result<Option<BoardCheck>, String>) {
        self.boards.inflight = false;
        match result {
            Ok(Some(c)) if !self.boards.later.contains(&c.key) => {
                self.boards.queue.push_back(c);
                self.show_next_board_prompt();
            }
            Ok(_) => {}
            Err(e) => self.log_background(&format!("board update check ({port}): {e}")),
        }
        self.maybe_check_boards();
    }

    fn show_next_board_prompt(&mut self) {
        if self
            .overlays
            .iter()
            .any(|o| matches!(o, Overlay::BoardUpdate { .. }))
        {
            return;
        }
        // the board may have been unplugged while the prompt waited
        while let Some(c) = self.boards.queue.pop_front() {
            if self.ports.iter().any(|p| p.name == c.port) {
                self.overlays
                    .push(Overlay::BoardUpdate { check: c, sel: 0 });
                self.dirty = true;
                return;
            }
        }
    }

    /// 0 = Update Now, 1 = Skip This Version, 2 = Remind Later.
    pub fn board_prompt_answer(&mut self, check: BoardCheck, choice: usize) {
        match choice {
            0 => self.board_update_start(check),
            1 => {
                for u in &check.updates {
                    let k = u.skip_key();
                    if !self.config.updates.skipped_board_updates.contains(&k) {
                        self.config.updates.skipped_board_updates.push(k);
                    }
                }
                self.save_config();
                self.set_status(format!("skipping these updates for {}", check.board), false);
            }
            _ => {
                self.boards.later.insert(check.key.clone());
                self.set_status(
                    format!(
                        "{}: reminder on the next connection after {} h",
                        check.board, self.config.updates.board_update_check_cooldown_hours
                    ),
                    false,
                );
            }
        }
        self.show_next_board_prompt();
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
        let Some(jt) = self.start_job(
            "Board update",
            format!("Board update · {} on {}", check.board, check.port),
        ) else {
            return;
        };
        // free the port; job completion hands it back to the monitor
        self.release_port(&check.port);
        let state = self.board_state_path();
        let task = tokio::spawn(async move {
            let mut done = Vec::new();
            for (u, cmd) in cmds {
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
                let (tx, mut rx) = mpsc::channel(256);
                let jt2 = jt.clone();
                let fwd = tokio::spawn(async move {
                    while let Some(ev) = rx.recv().await {
                        match ev {
                            ProcEvent::Stdout(l) => jt2.line(l, false),
                            ProcEvent::Stderr(l) => jt2.line(l, true),
                            ProcEvent::Exited(_) => {}
                        }
                    }
                });
                let res = cmd.stream(tx).await;
                let _ = fwd.await;
                if !matches!(res, Ok(Some(0))) {
                    let why = match res {
                        Err(e) => e.to_string(),
                        Ok(c) => format!("exit code {c:?}"),
                    };
                    jt.done(JobOutcome {
                        success: false,
                        summary: format!(
                            "✖ {} update failed ({why}). Nothing else was changed; unplug and re-plug the board if it does not respond.",
                            u.label()
                        ),
                        diagnostics: None,
                        follow: FollowUp::None,
                    });
                    return;
                }
                if let (UpdateKind::Firmware { .. }, Some(state)) = (&u.kind, &state) {
                    BoardState::record_firmware(state, &check.key, &u.latest);
                }
                done.push(format!("{} {}", u.subject(), u.latest));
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

    /// Called once, right after the first frame: start the background checks
    /// so they never delay start-up.
    pub fn after_first_frame(&mut self) {
        self.started = true;
        if self.config.updates.auto_check_updates && !self.offline && !self.update_checked {
            self.update_checked = true;
            self.check_updates(true);
        }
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

pub fn render_board_prompt(f: &mut Frame, screen: Rect, pal: &Palette, c: &BoardCheck, sel: usize) {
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
    let mut buttons = vec![Span::raw(" ")];
    for (i, b) in BOARD_CHOICES.iter().enumerate() {
        let st = if i == sel {
            pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiAccent))
        } else {
            pal.fg(Slot::UiFg)
        };
        buttons.push(Span::styled(format!("[ {b} ]"), st));
        buttons.push(Span::raw("  "));
    }
    lines.push(Line::from(buttons));

    let width = 76.min(screen.width);
    let inner_w = usize::from(width.saturating_sub(2)).max(1);
    let rows: usize = lines
        .iter()
        .map(|l| l.width().div_ceil(inner_w).max(1))
        .sum();
    let area = centered(screen, width, (rows as u16 + 2).min(screen.height));
    f.render_widget(Clear, area);
    let block = popup_block("Board update available", pal).title_bottom(Span::styled(
        " ←/→ choose · Enter · u update · s skip · l/Esc later ",
        pal.fg(Slot::UiMuted),
    ));
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(
        Paragraph::new(lines)
            .style(pal.base())
            .wrap(Wrap { trim: false }),
        inner,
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
            let s = screen(w, h, |f| render_board_prompt(f, f.area(), &pal, &check, 0));
            for want in [
                "Board update available",
                "Arduino UNO R4 WiFi",
                "/dev/ttyACM0",
                "Board Core SDK",
                "1.2.0 → 1.3.2",
                "Board Firmware",
                "unknown → 0.5.2",
                "Do not unplug USB",
                "[ Update Now ]",
                "[ Skip This Version ]",
                "[ Remind Later ]",
            ] {
                assert!(s.contains(want), "{w}x{h}: missing {want:?}\n{s}");
                if std::env::var_os("LOWLVL_SHOW").is_some() {
                    println!("{s}");
                }
            }
        }
    }
}
