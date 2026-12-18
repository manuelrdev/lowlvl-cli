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
        let _ = PORTABLE.set(Portable {
            bin,
            arduino_data,
            sketches,
        });
    }
}

pub fn get() -> Option<&'static Portable> {
    PORTABLE.get()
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
    ]
    .into_iter()
    .filter(|(k, _)| !user_env(k))
    .collect()
}
