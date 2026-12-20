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
        let _ = configure_indexes(&arduino_data, None);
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
pub fn arduino_env(user_env: &dyn Fn(&str) -> bool, refresh: bool) -> Vec<(&'static str, PathBuf)> {
    let Some(p) = get() else { return Vec::new() };
    let mut config = p.arduino_data.join("arduino-cli.yaml");
    if !refresh
        && config.is_file()
        && !user_env("ARDUINO_CONFIG_FILE")
        && !user_env("ARDUINO_DIRECTORIES_DATA")
        && let Some(root) = p.arduino_data.parent()
    {
        let local = root.join("cache/arduino-local.yaml");
        if write_indexes(&p.arduino_data, None, Some(&local)).is_ok() {
            config = local;
        }
    }
    [
        ("ARDUINO_DIRECTORIES_DATA", p.arduino_data.clone()),
        (
            "ARDUINO_DIRECTORIES_DOWNLOADS",
            p.arduino_data.join("staging"),
        ),
        ("ARDUINO_DIRECTORIES_USER", p.sketches.clone()),
        ("ARDUINO_CONFIG_FILE", config),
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

pub const INDEXES: [&str; 4] = [
    "https://files.seeedstudio.com/arduino/package_seeeduino_boards_index.json",
    "https://github.com/earlephilhower/arduino-pico/releases/download/global/package_rp2040_index.json",
    "https://espressif.github.io/arduino-esp32/package_esp32_index.json",
    "https://raw.githubusercontent.com/espressif/arduino-esp32/gh-pages/package_esp32_dev_index.json",
];
/// Edit only the additional_urls sequence. Refuse unfamiliar YAML rather than reserialize unrelated settings.
pub fn configure_indexes(
    dir: &std::path::Path,
    toggle: Option<&str>,
) -> Result<Vec<String>, String> {
    write_indexes(dir, toggle, None)
}

/// Arduino CLI tries to download every absent index even for board list and
/// compile. Routine invocations use a filtered copy of our portable config.
/// Re-evaluate file presence so a newly installed core works without restart.
fn write_indexes(
    dir: &std::path::Path,
    toggle: Option<&str>,
    local: Option<&std::path::Path>,
) -> Result<Vec<String>, String> {
    use std::{fs, io::Write};
    let path = dir.join("arduino-cli.yaml");
    let old = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let mut lines: Vec<_> = old.lines().map(String::from).collect();
    let mut urls: Vec<String> = INDEXES[..3].iter().map(|s| s.to_string()).collect();
    if !lines.iter().any(|s| s.starts_with("board_manager:")) {
        lines.push("board_manager:".into());
    }
    let i = lines
        .iter()
        .position(|s| s.starts_with("board_manager:"))
        .unwrap();
    if lines[i].trim() == "board_manager: {}" {
        lines[i] = "board_manager:".into();
    }
    if lines[i].trim() != "board_manager:" {
        return Err("Unsupported inline board_manager".into());
    }
    let end = (i + 1..lines.len())
        .find(|&j| !lines[j].starts_with(' ') && !lines[j].trim().is_empty())
        .unwrap_or(lines.len());
    let a = (i + 1..end).find(|&j| lines[j].trim_start().starts_with("additional_urls:"));
    let start = a.unwrap_or(end);
    let mut stop = start;
    let mut indent = "  ".to_string();
    if let Some(j) = a {
        indent = " ".repeat(lines[j].len() - lines[j].trim_start().len());
        let suffix = lines[j]
            .trim_start()
            .trim_start_matches("additional_urls:")
            .trim();
        if !suffix.is_empty() && suffix != "[]" {
            return Err("Expected a YAML block list of board URLs".into());
        }
        stop += 1;
        while stop < end && lines[stop].trim_start().starts_with("- ") {
            let u = lines[stop].trim_start()[2..]
                .trim()
                .trim_matches(['\'', '"'])
                .to_string();
            if !u.starts_with("https://") && !u.starts_with("http://") {
                return Err("Invalid existing board URL".into());
            }
            if !urls.contains(&u) {
                urls.push(u)
            }
            stop += 1;
        }
        if lines[stop..end]
            .iter()
            .any(|l| l.trim_start().starts_with("- "))
        {
            return Err("Unsupported URL sequence".into());
        }
    }
    if let Some(u) = toggle {
        if !u.starts_with("https://")
            || !u.ends_with(".json")
            || u.contains(['#', '\'', '"', '\\'])
            || u.chars().any(char::is_whitespace)
        {
            return Err("Enter an HTTPS .json URL".into());
        }
        if !INDEXES[..3].contains(&u) {
            if urls.iter().any(|v| v == u) {
                urls.retain(|v| v != u)
            } else {
                urls.push(u.into())
            }
        }
    }
    if local.is_some() {
        urls.retain(|url| {
            url.rsplit_once('/').is_some_and(|(_, name)| {
                name.ends_with(".json")
                    && !name.contains(char::from(92))
                    && dir.join(name).is_file()
            })
        });
    }
    let empty = if urls.is_empty() { " []" } else { "" };
    lines.splice(
        start..stop,
        std::iter::once(format!("{indent}additional_urls:{empty}"))
            .chain(urls.iter().map(|u| format!("{indent}  - {u}"))),
    );
    let new = lines.join("\n") + "\n";
    let dest = local.unwrap_or(&path);
    if fs::read_to_string(dest).ok().as_ref() != Some(&new) {
        let parent = dest.parent().ok_or("missing config directory")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        tmp.write_all(new.as_bytes()).map_err(|e| e.to_string())?;
        tmp.persist(dest).map_err(|e| e.to_string())?;
    }
    Ok(urls)
}
#[test]
fn xiao_indexes() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    for _ in 0..2 {
        assert_eq!(configure_indexes(p, None).unwrap(), INDEXES[..3]);
    }
    assert_eq!(configure_indexes(p, Some(INDEXES[3])).unwrap(), INDEXES);
    assert_eq!(configure_indexes(p, Some(INDEXES[3])).unwrap().len(), 3);
}

#[test]
fn local_commands_do_not_fetch_missing_indexes() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let full = dir.join("arduino-cli.yaml");
    let local = dir.join("cache/arduino-local.yaml");
    std::fs::write(&full, "logging:\n  level: warn\n").unwrap();
    configure_indexes(dir, None).unwrap();
    let original = std::fs::read(&full).unwrap();
    assert!(write_indexes(dir, None, Some(&local)).unwrap().is_empty());
    assert!(
        std::fs::read_to_string(&local)
            .unwrap()
            .contains("additional_urls: []")
    );
    for (n, idx) in [2, 0, 1].into_iter().enumerate() {
        let name = INDEXES[idx].rsplit('/').next().unwrap();
        std::fs::write(dir.join(name), "{}").unwrap();
        let active = write_indexes(dir, None, Some(&local)).unwrap();
        assert_eq!(active.len(), n + 1);
        assert!(active.iter().any(|s| s == INDEXES[idx]));
    }
    assert_eq!(std::fs::read(&full).unwrap(), original);
    assert!(
        std::fs::read_to_string(local)
            .unwrap()
            .contains("level: warn")
    );
}
