// SPDX-License-Identifier: Apache-2.0
//! My Boards: the Boards Manager's default list, the plug-in prompt that
//! installs only the core a newly connected board needs, and removing a
//! board together with a core nothing else uses.

use crate::app::App;
use crate::install::InstallThen;
use crate::overlays::{ConfirmKind, Overlay};
use crate::views::manager::{Item, ItemAction};
use crate::workspace::Content;
use lowlvl_core::my_boards::{MyBoard, esp32_chip, platform_of};
use lowlvl_engine::storage;

impl App {
    fn arduino_data(&self) -> std::path::PathBuf {
        self.package_root().join("arduino-data")
    }

    /// Reload My Boards and connection state into an open Boards Manager.
    pub(crate) fn refresh_my_boards(&mut self) {
        let my = self.my_boards();
        let connected = self.boards.connected();
        let data = self.arduino_data();
        let platforms: Vec<String> = my.platforms().into_iter().collect();
        let Some(m) = self.manager_mut("boards") else {
            return;
        };
        m.my = my;
        m.connected = connected;
        if m.my_view() {
            m.show_installed();
        }
        let missing: Vec<String> = platforms
            .into_iter()
            .filter(|p| !m.footprint.contains_key(p))
            .collect();
        if missing.is_empty() {
            return;
        }
        let tx = self.tx.clone();
        let job = move || {
            crate::storage_ui::StorageMsg::Footprint(
                missing
                    .into_iter()
                    .map(|p| {
                        let b = storage::platform_footprint(&data, &p);
                        (p, b)
                    })
                    .collect(),
            )
        };
        if tokio::runtime::Handle::try_current().is_ok() {
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(crate::msg::AppEvent::Storage(job()));
            });
        } else {
            self.storage_msg(job());
        }
    }

    /// Save a board to My Boards (no-op if it is already there).
    pub(crate) fn pin_board(&mut self, name: &str, fqbn: &str, source: &str, usb: String) {
        let mut my = self.my_boards();
        let added = my.add(MyBoard {
            name: name.into(),
            fqbn: fqbn.into(),
            source: source.into(),
            usb,
        });
        if let Err(e) = my.save(&self.my_boards_path()) {
            self.set_status(format!("Could not save My Boards: {e}"), true);
            return;
        }
        if added {
            self.set_status(format!("Added {name} to My Boards"), false);
        }
        self.refresh_my_boards();
    }

    /// `[D]` on a saved board: forget it, and offer to uninstall its core
    /// when no other board in My Boards needs it.
    pub(crate) fn remove_my_board(&mut self, item: Option<Item>) {
        let Some(item) = item else { return };
        let mut my = self.my_boards();
        if my.remove(&item.detail).is_none() {
            return;
        }
        if let Err(e) = my.save(&self.my_boards_path()) {
            self.set_status(format!("Could not save My Boards: {e}"), true);
            return;
        }
        self.set_status(format!("Removed {} from My Boards", item.label), false);
        let platform = platform_of(&item.detail).unwrap_or_default();
        let size = self
            .manager_mut("boards")
            .and_then(|m| m.footprint.get(&platform).copied())
            .unwrap_or(0);
        self.refresh_my_boards();
        if item.installed.is_some() && !my.platform_still_needed(&platform, &item.detail) {
            self.overlays.push(Overlay::Confirm {
                title: format!("Uninstall {platform}?"),
                body: format!(
                    "No board left in My Boards uses {platform} ({}).\nUninstall it too? Plugging such a board in later offers to reinstall it.",
                    storage::human(size)
                ),
                kind: ConfirmKind::UninstallPlatform(platform),
            });
        }
    }

    /// `[S]` / Enter on a saved board: select it, or install its core first.
    pub(crate) fn select_my_board(&mut self, item: Option<Item>) {
        let Some(item) = item else { return };
        if item.installed.is_none() {
            self.ask_install(item.action);
            return;
        }
        let port = self.manager_mut("boards").and_then(|m| {
            m.connection(&item.detail)
                .map(str::to_owned)
                .or_else(|| m.ports.get(m.port).cloned())
        });
        let env = self.env_name.clone().unwrap_or_else(|| "default".into());
        let result = match self.project.as_mut() {
            Some(p) => p.set_board(&env, &item.detail).map(|_| ()),
            None => Err("Open a sketch first, then select this board".into()),
        };
        let message = match result {
            Ok(()) => {
                self.env_name = Some(env);
                self.selected_port = port.clone();
                if let Some(port) = &port {
                    self.choose_board(port, &item.detail, &item.label);
                }
                format!("Selected {}", item.label)
            }
            Err(e) => e,
        };
        if let Some(m) = self.manager_mut("boards") {
            m.message = message;
        }
    }

    /// A USB board was identified: add it to My Boards and, if its core is
    /// missing (or its chip SDK was pruned), offer to install only that.
    pub(crate) fn board_plugged(&mut self, name: Option<String>, fqbn: &str, port: &str) {
        let Some(platform) = platform_of(fqbn) else {
            return;
        };
        let data = self.arduino_data();
        let installed = storage::platform_installed(&data, &platform);
        let restore = esp32_chip(fqbn)
            .filter(|c| installed && !storage::chip_installed(&data, c))
            .map(|_| {
                storage::pruned(&self.pruned_path())
                    .into_iter()
                    .find(|p| p.starts_with(&format!("{platform}@")))
                    .unwrap_or_else(|| platform.clone())
            });
        let known = self.my_boards().contains(fqbn);
        if known && installed && restore.is_none() {
            self.refresh_my_boards();
            return;
        }
        if self.desk.declined.contains(fqbn) || !self.overlays.is_empty() || self.job.is_some() {
            return;
        }
        let usb = self
            .ports
            .iter()
            .find(|p| p.name == port)
            .and_then(|p| p.usb.as_ref())
            .map(|u| format!("{:04X}:{:04X}", u.vid, u.pid))
            .unwrap_or_default();
        let label = name.unwrap_or_else(|| fqbn.rsplit(':').next().unwrap_or(fqbn).to_string());
        let board = MyBoard {
            name: label.clone(),
            fqbn: fqbn.into(),
            source: "plugged".into(),
            usb,
        };
        let mut body = vec![
            ("Board".to_string(), label.clone()),
            ("FQBN".to_string(), fqbn.to_string()),
            ("Port".to_string(), port.to_string()),
        ];
        let size = || {
            storage::download_size(&data, &platform)
                .map_or("size unknown".into(), |b| format!("~{}", storage::human(b)))
        };
        let (title, install) = if let Some(p) = &restore {
            let chip = esp32_chip(fqbn).unwrap_or("esp32");
            body.push((
                "Runs".into(),
                format!("arduino-cli core uninstall, core install {p}, cache clean"),
            ));
            (
                format!(
                    "Detected {label}. Restore the pruned {chip} SDK ({p}, {})?",
                    size()
                ),
                None,
            )
        } else if !installed {
            if self.offline {
                self.set_status(
                    format!("Detected {label}; offline, so its core is not installed"),
                    false,
                );
                return;
            }
            body.push((
                "Runs".into(),
                format!("arduino-cli core install {platform}, then arduino-cli cache clean"),
            ));
            body.push((
                "Installs".into(),
                format!("only {platform}; nothing for boards you do not own"),
            ));
            (
                format!(
                    "Detected {label}. Install required core ({platform}, {}) and auto-clean installer cache?",
                    size()
                ),
                Some(platform.clone()),
            )
        } else {
            body.push(("Core".into(), format!("{platform} is installed")));
            (format!("Detected {label}. Add it to My Boards?"), None)
        };
        self.overlays.push(Overlay::Install {
            title,
            body,
            then: InstallThen::MyBoard {
                board: Box::new(board),
                install,
                restore,
            },
        });
    }

    pub(crate) fn my_board_confirmed(
        &mut self,
        board: MyBoard,
        install: Option<String>,
        restore: Option<String>,
    ) {
        let (name, fqbn, usb) = (board.name.clone(), board.fqbn.clone(), board.usb.clone());
        self.pin_board(&name, &fqbn, "plugged", usb);
        if let Some(p) = restore {
            self.manager_install(ItemAction::Restore(p));
        } else if let Some(p) = install {
            // Multi-chip cores install every chip's SDK: offer the pruner after.
            self.desk.prune_offer = p == "esp32:esp32";
            self.manager_install(ItemAction::InstallPlatform(p));
        }
    }

    pub(crate) fn my_board_declined(&mut self, fqbn: &str) {
        self.desk.declined.insert(fqbn.to_string());
        self.set_status("Nothing was installed.", false);
    }

    /// `[M]` while browsing all platforms: save the highlighted board.
    pub(crate) fn add_browsed_board(&mut self) {
        let picked = match &self.ws.active().content {
            Content::Manager(m) => m
                .included()
                .get(m.offset)
                .map(|b| (b.name.clone(), b.fqbn.clone())),
            _ => None,
        };
        match picked {
            Some((name, fqbn)) => self.pin_board(&name, &fqbn, "added", String::new()),
            None => {
                if let Some(m) = self.manager_mut("boards") {
                    m.message = "Install the platform, then pick a board on the right".into();
                }
            }
        }
    }
}
