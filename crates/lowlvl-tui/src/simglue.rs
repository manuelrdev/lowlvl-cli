// SPDX-License-Identifier: Apache-2.0
//! lowlvl-sim integration: the simulated board shows up as a port named
//! `sim://127.0.0.1:<port>`; Ctrl+U to it flashes the simulator instead of
//! running arduino-cli upload; themes follow each other both ways.

use crate::app::App;
use crate::msg::AppEvent;
use lowlvl_core::simlink::{CliToSim, FirmwareFormat, is_sim_port};
use lowlvl_engine::serial::PortInfo;
use lowlvl_engine::sim::{Control, Live, SimEvent};
use std::path::{Path, PathBuf};

/// Simulator state kept by the UI thread.
#[derive(Default)]
pub struct SimState {
    pub(crate) control: Option<Control>,
    pub live: Option<Live>,
    /// `[SIM] Arduino UNO R3`, borrowed by [`App::board_name`].
    pub label: String,
}

impl App {
    /// Watch for a running lowlvl-sim (session file in the cache folder).
    pub(crate) fn start_sim_link(&mut self) {
        let Some(cache) = self.paths.as_ref().map(|p| p.cache_dir.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        self.desk.sim.control = Some(Control::spawn(cache, move |e| {
            let _ = tx.send(AppEvent::Sim(e));
        }));
    }

    pub(crate) fn sim_event(&mut self, ev: SimEvent) {
        match ev {
            SimEvent::Connected(live) => {
                self.set_sim(Some(live));
                self.set_status(
                    format!("● Connected to lowlvl-sim — {}", self.desk.sim.label),
                    false,
                );
                // tell the simulator our theme so both windows match
                self.sim_send_theme();
            }
            SimEvent::Board(board) => {
                let live = self.desk.sim.live.clone().map(|mut l| {
                    l.set_board(board);
                    l
                });
                self.set_sim(live);
            }
            SimEvent::Theme(theme) => {
                if theme != self.config.theme && self.registry.resolve(&theme).1.is_none() {
                    self.apply_theme_name(&theme);
                    self.config.theme = theme;
                    self.save_config();
                }
            }
            SimEvent::Flashed { ok, message } => {
                let text = if ok {
                    format!("⚡ lowlvl-sim: {message}")
                } else {
                    format!("✖ lowlvl-sim: {message}")
                };
                self.set_status(text, !ok);
            }
            SimEvent::Disconnected => {
                if self.desk.sim.live.is_some() {
                    self.set_status("lowlvl-sim closed — simulated board disconnected", false);
                }
                self.set_sim(None);
            }
        }
        self.dirty = true;
    }

    /// Update the live simulator and the port list in one step (the
    /// background scan would only notice within two seconds).
    fn set_sim(&mut self, live: Option<Live>) {
        self.desk.sim.label = live
            .as_ref()
            .map(|l| format!("[SIM] {}", l.board_name()))
            .unwrap_or_default();
        self.desk.sim.live = live;
        let mut ports: Vec<PortInfo> = self.ports.iter().filter(|p| !p.is_sim()).cloned().collect();
        if let Some(p) = lowlvl_engine::sim::port_info().filter(|_| self.desk.sim.live.is_some()) {
            ports.insert(0, p);
        }
        if ports != self.ports {
            self.boards.retain_unchanged(&self.ports, &ports);
            self.ports = ports;
            self.ports_changed();
            self.board_ports_changed();
        }
    }

    /// Home → Circuit Simulator: bring up lowlvl-sim (or say it is running).
    pub(crate) fn open_simulator(&mut self) {
        if let Some(l) = &self.desk.sim.live {
            let text = format!(
                "lowlvl-sim is running — {} on {}",
                self.desk.sim.label,
                l.port_name()
            );
            self.set_status(text, false);
            return;
        }
        match lowlvl_engine::sim::launch() {
            Ok(bin) => self.set_status(
                format!(
                    "starting {} — it appears as a sim:// board once open",
                    bin.display()
                ),
                false,
            ),
            Err(e) => self.set_status(e, true),
        }
    }

    /// The simulator behind `port`, if it is a `sim://` port of the live one.
    pub(crate) fn sim_for(&self, port: &str) -> Option<&Live> {
        self.desk
            .sim
            .live
            .as_ref()
            .filter(|l| is_sim_port(port) && l.port_name() == port)
    }

    pub(crate) fn sim_send_theme(&self) {
        if let Some(c) = &self.desk.sim.control {
            c.send(CliToSim::ThemeSync {
                theme: self.config.theme.clone(),
            });
        }
    }

    /// Hand firmware to the simulator (the Ctrl+U path for `sim://` ports).
    pub(crate) fn sim_flash(&mut self, format: FirmwareFormat, path: PathBuf, fqbn: String) {
        let Some(c) = &self.desk.sim.control else {
            return;
        };
        c.send(CliToSim::FlashFirmware {
            format,
            path,
            board_fqbn: fqbn,
            reset: true,
        });
        let what = match format {
            FirmwareFormat::NativeHal => "compiling for the virtual HAL",
            _ => "loading the image",
        };
        self.set_status(
            format!("⚡ Flashing {} — {what}…", self.desk.sim.label),
            false,
        );
    }

    /// Boards that run on the virtual HAL skip arduino-cli entirely: the
    /// simulator compiles the sketch folder with the host C++ compiler.
    pub(crate) fn sim_native_upload(&mut self, port: &str, sketch_dir: &Path) -> bool {
        let Some(live) = self.sim_for(port) else {
            return false;
        };
        if live.engine() == "avr8" {
            return false;
        }
        let fqbn = live.fqbn();
        self.sim_flash(FirmwareFormat::NativeHal, sketch_dir.to_path_buf(), fqbn);
        true
    }
}

/// The application image arduino-cli left in a build folder
/// (`<sketch>.ino.hex`, not the `with_bootloader` variant).
pub fn built_hex(build_dir: &Path) -> Option<PathBuf> {
    let mut hits: Vec<PathBuf> = std::fs::read_dir(build_dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            n.ends_with(".hex") && !n.contains("with_bootloader")
        })
        .collect();
    hits.sort();
    hits.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_application_hex() {
        let d = tempfile::tempdir().unwrap();
        for n in [
            "blink.ino.with_bootloader.hex",
            "blink.ino.hex",
            "blink.ino.elf",
        ] {
            std::fs::write(d.path().join(n), "x").unwrap();
        }
        assert_eq!(
            built_hex(d.path()).unwrap().file_name().unwrap(),
            "blink.ino.hex"
        );
        assert!(built_hex(&d.path().join("missing")).is_none());
    }
}
