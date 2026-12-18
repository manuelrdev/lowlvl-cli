// SPDX-License-Identifier: Apache-2.0
//! Portable (`Developer` folder) installs: tell child tools where to keep
//! their data. Set once at start-up; read by the arduino-cli wrapper and the
//! toolchain search, so everything lands inside `<root>/`.

use lowlvl_core::paths::AppPaths;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portable {
    pub bin: PathBuf,
    /// `<root>/tools/<bundle>/bin` folders, searched after `bin`.
    pub tool_bins: Vec<PathBuf>,
    pub arduino_data: PathBuf,
    pub sketches: PathBuf,
}

static PORTABLE: OnceLock<Portable> = OnceLock::new();

/// Record the portable layout (no-op for standard installs or when called twice).
pub fn init(paths: Option<&AppPaths>) {
    let Some(p) = paths else { return };
    if let (Some(bin), Some(arduino_data), Some(sketches)) = (
        p.portable_bin(),
        p.portable_arduino_data(),
        p.portable_sketches(),
    ) {
        let tool_bins = p
            .portable_tools()
            .map(|t| tool_bins(&t))
            .unwrap_or_default();
        let _ = PORTABLE.set(Portable {
            bin,
            tool_bins,
            arduino_data,
            sketches,
        });
    }
}

pub fn get() -> Option<&'static Portable> {
    PORTABLE.get()
}

/// `tools/*/bin` (and `Scripts`, where a Windows Python venv keeps `pio`),
/// sorted: e.g. `tools/mingw64/bin`, `tools/openocd/bin`.
pub fn tool_bins(tools: &std::path::Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(tools)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|e| [e.path().join("bin"), e.path().join("Scripts")])
        .filter(|b| b.is_dir())
        .collect();
    v.sort();
    v
}

impl Portable {
    /// Folders searched before `PATH`: `bin/`, then the bundles in `tools/`.
    pub fn search_dirs(&self) -> Vec<PathBuf> {
        std::iter::once(self.bin.clone())
            .chain(self.tool_bins.iter().cloned())
            .collect()
    }
}

/// Environment for arduino-cli. Variables the user already set win.
pub fn arduino_env(user_env: &dyn Fn(&str) -> bool) -> Vec<(&'static str, PathBuf)> {
    let Some(p) = get() else { return Vec::new() };
    [
        ("ARDUINO_DIRECTORIES_DATA", p.arduino_data.clone()),
        (
            "ARDUINO_DIRECTORIES_DOWNLOADS",
            p.arduino_data.join("staging"),
        ),
        ("ARDUINO_DIRECTORIES_USER", p.sketches.clone()),
        // written by the installer (`arduino-cli config init`); used if present
        (
            "ARDUINO_CONFIG_FILE",
            p.arduino_data.join("arduino-cli.yaml"),
        ),
    ]
    .into_iter()
    .filter(|(k, v)| *k != "ARDUINO_CONFIG_FILE" || v.is_file())
    .filter(|(k, _)| !user_env(k))
    .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn tool_bins_lists_each_bundle() {
        let t = std::env::temp_dir().join(format!("lowlvl-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        for d in ["openocd/bin", "mingw64/bin", "platformio/Scripts", "empty"] {
            std::fs::create_dir_all(t.join(d)).unwrap();
        }
        let got = super::tool_bins(&t);
        assert_eq!(
            got,
            vec![
                t.join("mingw64/bin"),
                t.join("openocd/bin"),
                t.join("platformio/Scripts")
            ]
        );
        assert!(super::tool_bins(&t.join("missing")).is_empty());
        let _ = std::fs::remove_dir_all(&t);
    }
}
