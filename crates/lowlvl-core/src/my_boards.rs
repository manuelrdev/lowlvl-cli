// SPDX-License-Identifier: Apache-2.0
//! "My Boards": the boards this person actually owns, persisted in
//! `<LOWLVL_HOME>/config/my-boards.toml`. Boards Manager opens on this list,
//! and the storage pruner keeps only the cores, chip SDKs and toolchains these
//! boards need.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// Keeps the file small even if something adds boards in a loop.
pub const MAX_BOARDS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MyBoard {
    pub name: String,
    pub fqbn: String,
    /// `plugged` (seen over USB), `pinned` (chosen in Boards Manager) or `added`.
    pub source: String,
    /// USB `VID:PID` in hex, when it was plugged in.
    pub usb: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MyBoards {
    #[serde(rename = "board")]
    pub boards: Vec<MyBoard>,
}

/// `vendor:arch` of an FQBN such as `esp32:esp32:XIAO_ESP32S3`.
pub fn platform_of(fqbn: &str) -> Option<String> {
    let mut it = fqbn.split(':');
    let (v, a) = (it.next()?, it.next()?);
    (!v.is_empty() && !a.is_empty() && it.next().is_some_and(|b| !b.is_empty()))
        .then(|| format!("{v}:{a}"))
}

/// ESP-IDF chip target an `esp32:esp32` board compiles for.
pub fn esp32_chip(fqbn: &str) -> Option<&'static str> {
    let board = fqbn.strip_prefix("esp32:esp32:")?.to_ascii_lowercase();
    // Longest names first so "esp32p4" never matches "esp32".
    const CHIPS: [&str; 9] = [
        "esp32s3", "esp32s2", "esp32c6", "esp32c5", "esp32c3", "esp32c2", "esp32h2", "esp32p4",
        "esp32",
    ];
    let flat: String = board.chars().filter(char::is_ascii_alphanumeric).collect();
    for chip in CHIPS {
        let tail = &chip[5..];
        if flat.contains(chip) || (!tail.is_empty() && flat.ends_with(tail)) {
            return Some(chip);
        }
    }
    // Plain ESP32 boards (DevKit, WROOM, Feather ESP32…) use the original chip.
    Some("esp32")
}

/// CPU architecture of an ESP32 chip: its compilers live in different tools.
pub fn esp32_arch(chip: &str) -> &'static str {
    match chip {
        "esp32" | "esp32s2" | "esp32s3" => "xtensa",
        _ => "riscv",
    }
}

impl MyBoards {
    pub fn load(path: &Path) -> Self {
        std::fs::metadata(path)
            .ok()
            .filter(|m| m.len() < 256 * 1024)
            .and_then(|_| std::fs::read_to_string(path).ok())
            .and_then(|s| toml::from_str::<Self>(&s).ok())
            .map(|mut b| {
                b.boards.retain(|x| platform_of(&x.fqbn).is_some());
                b.boards.truncate(MAX_BOARDS);
                b
            })
            .unwrap_or_default()
    }

    /// Load, or seed a first list from boards lowlvl-cli has identified before
    /// (`known-boards.toml` maps a USB serial number to `[name, fqbn]`).
    pub fn load_or_seed(path: &Path, known: &Path) -> Self {
        if path.exists() {
            return Self::load(path);
        }
        let mut me = Self::default();
        if let Ok(s) = std::fs::read_to_string(known)
            && let Ok(map) =
                toml::from_str::<std::collections::BTreeMap<String, (String, String)>>(&s)
        {
            for (name, fqbn) in map.into_values() {
                me.add(MyBoard {
                    name,
                    fqbn,
                    source: "plugged".into(),
                    usb: String::new(),
                });
            }
        }
        me
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let body = toml::to_string(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(
            &tmp,
            format!("# Boards shown first in Boards Manager.\n{body}"),
        )?;
        std::fs::rename(tmp, path)
    }

    pub fn contains(&self, fqbn: &str) -> bool {
        self.boards
            .iter()
            .any(|b| b.fqbn.eq_ignore_ascii_case(fqbn))
    }

    /// Add a board once per FQBN. A specific name replaces a generic one
    /// (for example `XIAO-ESP32-S3` over `ESP32-S3` for the same FQBN).
    pub fn add(&mut self, board: MyBoard) -> bool {
        if platform_of(&board.fqbn).is_none() {
            return false;
        }
        if let Some(b) = self
            .boards
            .iter_mut()
            .find(|b| b.fqbn.eq_ignore_ascii_case(&board.fqbn))
        {
            if board.name.len() > b.name.len() {
                b.name = board.name;
            }
            if b.usb.is_empty() {
                b.usb = board.usb;
            }
            return false;
        }
        if self.boards.len() >= MAX_BOARDS {
            return false;
        }
        self.boards.push(board);
        true
    }

    pub fn remove(&mut self, fqbn: &str) -> Option<MyBoard> {
        let i = self
            .boards
            .iter()
            .position(|b| b.fqbn.eq_ignore_ascii_case(fqbn))?;
        Some(self.boards.remove(i))
    }

    /// Platforms (`vendor:arch`) these boards need.
    pub fn platforms(&self) -> BTreeSet<String> {
        self.boards
            .iter()
            .filter_map(|b| platform_of(&b.fqbn))
            .collect()
    }

    /// ESP32 chip targets these boards need, e.g. `{esp32c6, esp32s3}`.
    pub fn chips(&self) -> BTreeSet<&'static str> {
        self.boards
            .iter()
            .filter_map(|b| esp32_chip(&b.fqbn))
            .collect()
    }

    /// Whether another saved board still needs `platform` after removing `fqbn`.
    pub fn platform_still_needed(&self, platform: &str, without: &str) -> bool {
        self.boards.iter().any(|b| {
            !b.fqbn.eq_ignore_ascii_case(without)
                && platform_of(&b.fqbn).as_deref() == Some(platform)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(name: &str, fqbn: &str) -> MyBoard {
        MyBoard {
            name: name.into(),
            fqbn: fqbn.into(),
            source: "added".into(),
            usb: String::new(),
        }
    }

    #[test]
    fn chips_follow_the_board_id() {
        for (fqbn, chip) in [
            ("esp32:esp32:XIAO_ESP32S3", "esp32s3"),
            ("esp32:esp32:XIAO_ESP32C6", "esp32c6"),
            ("esp32:esp32:esp32c3", "esp32c3"),
            ("esp32:esp32:esp32p4", "esp32p4"),
            ("esp32:esp32:esp32", "esp32"),
            ("esp32:esp32:featheresp32", "esp32"),
            ("esp32:esp32:nano_nora", "esp32"),
        ] {
            assert_eq!(esp32_chip(fqbn), Some(chip), "{fqbn}");
        }
        assert_eq!(esp32_chip("arduino:avr:uno"), None);
        assert_eq!(esp32_arch("esp32s3"), "xtensa");
        assert_eq!(esp32_arch("esp32c6"), "riscv");
    }

    #[test]
    fn add_remove_save_and_seed() {
        let d = tempfile::tempdir().unwrap();
        let known = d.path().join("known-boards.toml");
        std::fs::write(
            &known,
            "\"58:E6\" = [\"ESP32-C6\", \"esp32:esp32:esp32c6\"]\nX = [\"Arduino UNO R4 WiFi\", \"arduino:renesas_uno:unor4wifi\"]\n",
        )
        .unwrap();
        let path = d.path().join("my-boards.toml");
        let mut b = MyBoards::load_or_seed(&path, &known);
        assert_eq!(b.boards.len(), 2);
        assert!(!b.add(board("ESP32-C6", "esp32:esp32:esp32c6")));
        assert!(b.add(board("XIAO-ESP32-S3", "esp32:esp32:XIAO_ESP32S3")));
        assert!(b.add(board("Arduino UNO R3", "arduino:avr:uno")));
        assert!(!b.add(board("bad", "nope")));
        assert_eq!(
            b.platforms().into_iter().collect::<Vec<_>>(),
            ["arduino:avr", "arduino:renesas_uno", "esp32:esp32"]
        );
        assert_eq!(
            b.chips().into_iter().collect::<Vec<_>>(),
            ["esp32c6", "esp32s3"]
        );
        assert!(b.platform_still_needed("esp32:esp32", "esp32:esp32:esp32c6"));
        assert!(!b.platform_still_needed("arduino:avr", "arduino:avr:uno"));
        b.save(&path).unwrap();
        let again = MyBoards::load_or_seed(&path, &known);
        assert_eq!(again, b);
        let mut again = again;
        assert!(again.remove("ARDUINO:AVR:UNO").is_some());
        assert!(!again.contains("arduino:avr:uno"));
    }

    #[test]
    fn hostile_files_are_ignored() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("my-boards.toml");
        std::fs::write(
            &path,
            "[[board]]\nfqbn = \"../../etc\"\n[[board]]\nname = 1\n",
        )
        .unwrap();
        assert!(MyBoards::load(&path).boards.is_empty());
        std::fs::write(&path, "[[board]]\nfqbn = \"a:b\"\n").unwrap();
        assert!(MyBoards::load(&path).boards.is_empty());
    }
}
