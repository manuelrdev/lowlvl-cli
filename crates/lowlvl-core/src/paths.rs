// SPDX-License-Identifier: Apache-2.0
//! Config / theme / cache locations and filename sanitising.
//!
//! * Windows: `%APPDATA%\lowlvl-cli\`
//! * Linux & macOS: `$XDG_CONFIG_HOME/lowlvl-cli/` or `~/.config/lowlvl-cli/`
//!
//! `LOWLVL_CONFIG_DIR` overrides the config directory (tests).
//!
//! **Portable layout.** When the executable lives in `<root>/bin/` and
//! `<root>/config/` exists (what the installers create under a `Developer`
//! folder), or `LOWLVL_HOME` names such a root, everything stays inside it:
//!
//! ```text
//! <root>/bin/           lowlvl-cli, arduino-cli, arduino-fwuploader
//! <root>/config/        config.toml (and a small cache/ of update-check state)
//! <root>/themes/        custom and downloaded themes
//! <root>/arduino-data/  arduino-cli cores, packages, downloads, staging
//! <root>/sketches/      default sketchbook and C/C++ projects
//! <root>/logs/          crash and serial logs
//! ```

use std::path::{Path, PathBuf};

pub const APP_DIR: &str = "lowlvl-cli";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    /// Set for a portable (`Developer` folder) install.
    pub portable_root: Option<PathBuf>,
}

/// Windows `canonicalize` returns `\\?\C:\…` (and `\\?\UNC\server\…`).
/// Turn those back into ordinary paths: they are shown to users and passed
/// to tools that may not accept the verbatim form.
pub fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\")
        && rest.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(rest);
    }
    p.to_path_buf()
}

/// `<root>` when `exe` is `<root>/bin/lowlvl-cli[.exe]` and `<root>/config/` exists.
pub fn portable_root_for_exe(exe: &Path) -> Option<PathBuf> {
    let bin = exe.parent()?;
    if bin.file_name()? != "bin" {
        return None;
    }
    let root = bin.parent()?;
    root.join("config").is_dir().then(|| root.to_path_buf())
}

impl AppPaths {
    /// Resolve paths from the real environment.
    pub fn detect() -> Option<Self> {
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let exe_root = std::env::current_exe()
            .ok()
            .and_then(|e| e.canonicalize().ok())
            .map(|e| strip_verbatim(&e))
            .and_then(|e| portable_root_for_exe(&e));
        Self::resolve(env, exe_root)
    }

    /// Resolve paths with an injectable environment lookup (testable).
    pub fn from_env(env: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
        Self::resolve(env, None)
    }

    /// `exe_root` is the portable root found next to the executable, if any.
    /// `LOWLVL_CONFIG_DIR` wins over it, and `LOWLVL_HOME` over both.
    pub fn resolve(
        env: impl Fn(&str) -> Option<PathBuf>,
        exe_root: Option<PathBuf>,
    ) -> Option<Self> {
        let home = env("LOWLVL_HOME").filter(|p| p.is_absolute());
        let override_dir = env("LOWLVL_CONFIG_DIR").filter(|p| p.is_absolute());
        if let Some(root) = home.or(if override_dir.is_none() {
            exe_root
        } else {
            None
        }) {
            return Some(Self {
                config_dir: root.join("config"),
                cache_dir: root.join("config").join("cache"),
                portable_root: Some(root),
            });
        }
        Self::standard(env)
    }

    fn standard(env: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
        let base = directories::BaseDirs::new();
        let config_dir = if let Some(dir) = env("LOWLVL_CONFIG_DIR").filter(|p| p.is_absolute()) {
            dir
        } else if cfg!(windows) {
            base.as_ref()?.config_dir().join(APP_DIR)
        } else {
            let xdg = env("XDG_CONFIG_HOME").filter(|p| p.is_absolute());
            match xdg {
                Some(x) => x.join(APP_DIR),
                None => env("HOME")
                    .filter(|p| p.is_absolute())
                    .or_else(|| base.as_ref().map(|b| b.home_dir().to_path_buf()))?
                    .join(".config")
                    .join(APP_DIR),
            }
        };
        let cache_dir = match env("LOWLVL_CONFIG_DIR").filter(|p| p.is_absolute()) {
            Some(dir) => dir.join("cache"),
            None => base
                .as_ref()
                .map(|b| b.cache_dir().join(APP_DIR))
                .unwrap_or_else(|| config_dir.join("cache")),
        };
        Some(Self {
            config_dir,
            cache_dir,
            portable_root: None,
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn themes_dir(&self) -> PathBuf {
        match &self.portable_root {
            Some(r) => r.join("themes"),
            None => self.config_dir.join("themes"),
        }
    }

    /// Crash, diagnostic and (outside a project) serial logs.
    pub fn log_dir(&self) -> PathBuf {
        match &self.portable_root {
            Some(r) => r.join("logs"),
            None => self.cache_dir.clone(),
        }
    }

    pub fn log_file(&self) -> PathBuf {
        self.log_dir().join("lowlvl-cli.log")
    }

    pub fn crash_log(&self) -> PathBuf {
        self.log_dir().join("crash.log")
    }

    /// Serial logs for ports opened outside a project.
    pub fn serial_log_dir(&self) -> PathBuf {
        match &self.portable_root {
            Some(r) => r.join("logs").join("serial"),
            None => self.cache_dir.join("logs"),
        }
    }

    /// Where the background update checks keep their small state files.
    pub fn update_state_dir(&self) -> PathBuf {
        self.cache_dir.clone()
    }

    /// Parts imported into lowlvl-sim: `<root>/sim-parts/<part-id>/`.
    pub fn sim_parts_dir(&self) -> PathBuf {
        match &self.portable_root {
            Some(root) => root.join("sim-parts"),
            None => self.config_dir.join("sim-parts"),
        }
    }

    /// lowlvl-sim's own settings (theme, performance mode, view toggles).
    pub fn sim_settings_file(&self) -> PathBuf {
        self.config_dir.join("sim.toml")
    }

    /// Portable installs only: `bin/`, `arduino-data/`, `sketches/`.
    pub fn portable_bin(&self) -> Option<PathBuf> {
        self.portable_root.as_ref().map(|r| r.join("bin"))
    }

    pub fn portable_arduino_data(&self) -> Option<PathBuf> {
        self.portable_root.as_ref().map(|r| r.join("arduino-data"))
    }

    pub fn portable_sketches(&self) -> Option<PathBuf> {
        self.portable_root.as_ref().map(|r| r.join("sketches"))
    }

    /// `<root>/tools`: bundles the installer unpacks (WinLibs, OpenOCD, …),
    /// each with its own `bin/`.
    pub fn portable_tools(&self) -> Option<PathBuf> {
        self.portable_root.as_ref().map(|r| r.join("tools"))
    }

    /// Where a standard (non-portable) install keeps its settings, ignoring
    /// any portable root or override. Used to migrate on first run.
    pub fn standard_location() -> Option<Self> {
        let env = |k: &str| {
            (k != "LOWLVL_CONFIG_DIR")
                .then(|| std::env::var_os(k).map(PathBuf::from))
                .flatten()
        };
        Self::standard(env)
    }

    /// First run of a portable install: copy `config.toml` and user themes
    /// from `old` (the standard location) when this install has none yet.
    /// Copies, never moves; returns what was copied.
    pub fn migrate_from(&self, old: &AppPaths) -> Vec<PathBuf> {
        let mut copied = Vec::new();
        if self.portable_root.is_none() || old.config_dir == self.config_dir {
            return copied;
        }
        let (src, dst) = (old.config_file(), self.config_file());
        if !dst.exists()
            && src.is_file()
            && std::fs::create_dir_all(&self.config_dir).is_ok()
            && std::fs::copy(&src, &dst).is_ok()
        {
            copied.push(dst);
        }
        let (src, dst) = (old.themes_dir(), self.themes_dir());
        let dst_empty = std::fs::read_dir(&dst).map_or(true, |mut d| d.next().is_none());
        if dst_empty && let Ok(entries) = std::fs::read_dir(&src) {
            for e in entries.flatten() {
                let p = e.path();
                let name = e.file_name();
                let ok_name = name.to_str().is_some_and(is_safe_filename);
                if ok_name
                    && p.extension().is_some_and(|x| x == "toml")
                    && p.is_file()
                    && std::fs::create_dir_all(&dst).is_ok()
                    && std::fs::copy(&p, dst.join(&name)).is_ok()
                {
                    copied.push(dst.join(name));
                }
            }
        }
        copied
    }
}

/// The operating systems whose install locations differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

/// Where to look for an installed lowlvl program; filled from the
/// environment by [`Places::here`].
#[derive(Debug, Clone)]
pub struct Places {
    pub os: Os,
    /// Folder of the running executable.
    pub exe_dir: Option<PathBuf>,
    pub home: Option<PathBuf>,
    /// `%LOCALAPPDATA%` and `%PROGRAMFILES%`.
    pub local_app_data: Option<PathBuf>,
    pub program_files: Option<PathBuf>,
    pub path: Vec<PathBuf>,
}

impl Places {
    pub fn here() -> Places {
        let var = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let os = if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        };
        Places {
            os,
            exe_dir: std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(Path::to_path_buf)),
            home: var(if os == Os::Windows {
                "USERPROFILE"
            } else {
                "HOME"
            }),
            local_app_data: var("LOCALAPPDATA"),
            program_files: var("PROGRAMFILES"),
            path: std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
        }
    }

    /// Every place `name` may be installed in, best first.
    pub fn candidates(&self, name: &str) -> Vec<PathBuf> {
        let file = match self.os {
            Os::Windows => format!("{name}.exe"),
            _ => name.to_string(),
        };
        let mut out = Vec::new();
        // a folder may hold the program itself or its .app
        let mut folder = |dir: PathBuf| {
            if self.os == Os::Mac {
                out.push(bundle_binary(&dir.join(format!("{name}.app")), name));
            }
            out.push(dir.join(&file));
        };
        if let Some(dir) = &self.exe_dir {
            folder(dir.clone());
            // Foo.app/Contents/MacOS/foo → the folder holding Foo.app
            if self.os == Os::Mac
                && dir.ends_with("Contents/MacOS")
                && let Some(apps) = dir.ancestors().nth(3)
            {
                folder(apps.to_path_buf());
                folder(apps.join("bin"));
            }
        }
        let home = |p: &str| self.home.as_ref().map(|h| h.join(p));
        let dirs: Vec<Option<PathBuf>> = match self.os {
            Os::Mac => vec![
                Some("/Applications".into()),
                home("Applications"),
                home("Developer/lowlvl-cli/bin"),
                Some("/opt/homebrew/bin".into()),
                Some("/usr/local/bin".into()),
                home(".local/bin"),
                home(".cargo/bin"),
            ],
            Os::Windows => vec![
                self.local_app_data
                    .as_ref()
                    .map(|d| d.join("lowlvl-cli").join("bin")),
                self.program_files.as_ref().map(|d| d.join("lowlvl-cli")),
                home(".cargo/bin"),
                home("Developer/lowlvl-cli/bin"),
            ],
            Os::Linux => vec![
                home(".local/bin"),
                Some("/usr/local/bin".into()),
                Some("/usr/bin".into()),
                home(".cargo/bin"),
                home("Developer/lowlvl-cli/bin"),
            ],
        };
        dirs.into_iter().flatten().for_each(&mut folder);
        out.extend(self.path.iter().map(|d| d.join(&file)));
        out
    }

    /// Release archives unpacked in `~/Downloads`, the newest first. Kept
    /// apart because macOS asks the user before a program may look there.
    pub fn unpacked(&self, name: &str) -> Vec<PathBuf> {
        let Some(home) = self.home.as_ref().filter(|_| self.os == Os::Mac) else {
            return Vec::new();
        };
        let mut found: Vec<_> = std::fs::read_dir(home.join("Downloads"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("lowlvl-"))
            .filter(|e| e.path().is_dir())
            .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path()))
            .collect();
        found.sort_by(|a, b| b.cmp(a));
        found
            .into_iter()
            .flat_map(|(_, dir)| {
                [
                    bundle_binary(&dir.join(format!("{name}.app")), name),
                    dir.join(name),
                ]
            })
            .collect()
    }
}

/// `lowlvl-cli.app` → the program inside it.
pub fn bundle_binary(app: &Path, name: &str) -> PathBuf {
    app.join("Contents").join("MacOS").join(name)
}

/// An installed lowlvl program (`lowlvl-cli`, `lowlvl-desktop`, …): the one
/// the user chose, beside this executable, in the usual install folders, or
/// on `PATH`. Only looks at known paths, so it returns at once.
pub fn find_known_companion(name: &str, chosen: Option<&Path>) -> Option<PathBuf> {
    let chosen = chosen.map(|p| {
        if p.is_dir() {
            bundle_binary(p, name)
        } else {
            p.to_path_buf()
        }
    });
    chosen
        .into_iter()
        .chain(Places::here().candidates(name))
        .find(|p| p.is_file())
}

/// Like [`find_known_companion`], then on the login shell's `PATH`, which a
/// program started from the Finder or a desktop menu does not get, and last
/// among unpacked downloads. May take seconds, or wait for the user to
/// answer macOS's question about the Downloads folder.
pub fn find_companion_binary(name: &str, chosen: Option<&Path>) -> Option<PathBuf> {
    find_known_companion(name, chosen)
        .or_else(|| {
            login_shell_path()
                .into_iter()
                .map(|d| d.join(name))
                .find(|p| p.is_file())
        })
        .or_else(|| {
            Places::here()
                .unpacked(name)
                .into_iter()
                .find(|p| p.is_file())
        })
}

/// The `PATH` of the user's login shell; empty where there is none.
#[cfg(unix)]
fn login_shell_path() -> Vec<PathBuf> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let child = Command::new(shell)
        // `env` prints it the same way for every shell, fish included
        .args(["-l", "-c", "/usr/bin/env"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Vec::new();
    };
    let Some(mut out) = child.stdout.take() else {
        return Vec::new();
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = out.read_to_end(&mut text);
        let _ = tx.send(text);
    });
    // a profile that hangs must not take the window with it
    let text = rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap_or_default();
    let _ = child.kill();
    let _ = child.wait();
    String::from_utf8_lossy(&text)
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("PATH="))
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default()
}

#[cfg(not(unix))]
fn login_shell_path() -> Vec<PathBuf> {
    Vec::new()
}

/// Accept only `[A-Za-z0-9._-]{1,64}` with no leading dot and no `..`.
pub fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// A safe `*.toml` theme filename.
pub fn is_safe_theme_filename(name: &str) -> bool {
    is_safe_filename(name) && name.ends_with(".toml") && name.len() > ".toml".len()
}

/// Turn a free-form theme name into a safe filename stem: `"My Theme!"` → `my-theme`.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_end_matches('-');
    let mut s: String = trimmed.chars().take(58).collect();
    if s.is_empty() {
        s.push_str("theme");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(os: Os, root: &Path) -> Places {
        Places {
            os,
            exe_dir: None,
            home: Some(root.join("home")),
            local_app_data: Some(root.join("local")),
            program_files: Some(root.join("programs")),
            path: vec![root.join("on-path")],
        }
    }

    fn put(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
    }

    /// Each listed place is found, and an earlier one wins over the later.
    #[test]
    fn companions_are_found_in_every_install_folder() {
        for (os, list) in [
            (
                Os::Mac,
                vec![
                    "on-path/lowlvl-cli",
                    "home/.cargo/bin/lowlvl-cli",
                    "home/.local/bin/lowlvl-cli",
                    "home/Developer/lowlvl-cli/bin/lowlvl-cli",
                    "home/Applications/lowlvl-cli.app/Contents/MacOS/lowlvl-cli",
                ],
            ),
            (
                Os::Windows,
                vec![
                    "on-path/lowlvl-cli.exe",
                    "home/Developer/lowlvl-cli/bin/lowlvl-cli.exe",
                    "home/.cargo/bin/lowlvl-cli.exe",
                    "programs/lowlvl-cli/lowlvl-cli.exe",
                    "local/lowlvl-cli/bin/lowlvl-cli.exe",
                ],
            ),
            (
                Os::Linux,
                vec![
                    "on-path/lowlvl-cli",
                    "home/Developer/lowlvl-cli/bin/lowlvl-cli",
                    "home/.cargo/bin/lowlvl-cli",
                    "home/.local/bin/lowlvl-cli",
                ],
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let p = places(os, dir.path());
            for file in list {
                let file = dir.path().join(file);
                put(&file);
                let found = p
                    .candidates("lowlvl-cli")
                    .into_iter()
                    .filter(|c| c.starts_with(dir.path()))
                    .find(|c| c.is_file());
                assert_eq!(found.as_ref(), Some(&file), "{os:?}");
            }
        }
    }

    #[test]
    fn unpacked_downloads_are_searched_on_macos_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir
            .path()
            .join("home/Downloads/lowlvl-cli-1.4.2-aarch64-apple-darwin/lowlvl-cli");
        put(&file);
        let mac = places(Os::Mac, dir.path());
        assert!(mac.unpacked("lowlvl-cli").contains(&file));
        // never among the places looked at without asking
        let known = mac.candidates("lowlvl-cli");
        assert!(
            known
                .iter()
                .all(|c| !c.to_string_lossy().contains("Downloads"))
        );
        assert!(
            places(Os::Linux, dir.path())
                .unpacked("lowlvl-cli")
                .is_empty()
        );
    }

    #[test]
    fn a_sibling_app_is_found_from_inside_a_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = places(Os::Mac, dir.path());
        p.exe_dir = Some(dir.path().join("lowlvl-sim.app/Contents/MacOS"));
        let desktop = dir
            .path()
            .join("lowlvl-desktop.app/Contents/MacOS/lowlvl-desktop");
        put(&desktop);
        put(&dir.path().join("lowlvl-cli"));
        let find = |n: &str| p.candidates(n).into_iter().find(|c| c.is_file());
        assert_eq!(find("lowlvl-desktop"), Some(desktop));
        assert_eq!(find("lowlvl-cli"), Some(dir.path().join("lowlvl-cli")));
        // and the program right beside a plain executable
        p.exe_dir = Some(dir.path().to_path_buf());
        let find = |n: &str| p.candidates(n).into_iter().find(|c| c.is_file());
        assert_eq!(find("lowlvl-cli"), Some(dir.path().join("lowlvl-cli")));
    }

    #[test]
    fn the_chosen_program_wins_and_a_missing_one_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Mine.app");
        let bin = bundle_binary(&app, "lowlvl-none");
        put(&bin);
        let find = |p: &Path| find_companion_binary("lowlvl-none", Some(p));
        assert_eq!(find(&bin), Some(bin.clone()));
        assert_eq!(find(&app), Some(bin.clone()));
        assert_eq!(find(&dir.path().join("gone")), None);
    }

    #[test]
    fn override_and_xdg() {
        let p = AppPaths::from_env(|k| match k {
            "LOWLVL_CONFIG_DIR" => Some(PathBuf::from(if cfg!(windows) {
                r"C:\cfg"
            } else {
                "/cfg"
            })),
            _ => None,
        })
        .unwrap();
        assert!(p.config_file().ends_with("config.toml"));
        assert!(p.cache_dir.ends_with("cache"));

        if !cfg!(windows) {
            let p = AppPaths::from_env(|k| match k {
                "XDG_CONFIG_HOME" => Some(PathBuf::from("/x")),
                _ => None,
            })
            .unwrap();
            assert_eq!(p.config_dir, PathBuf::from("/x/lowlvl-cli"));
            let p = AppPaths::from_env(|k| match k {
                "HOME" => Some(PathBuf::from("/home/u")),
                "XDG_CONFIG_HOME" => Some(PathBuf::from("relative")),
                _ => None,
            })
            .unwrap();
            assert_eq!(p.config_dir, PathBuf::from("/home/u/.config/lowlvl-cli"));
        }
    }

    #[test]
    fn verbatim_prefix_removed() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\Developer\lowlvl-cli\bin\x.exe")),
            PathBuf::from(r"C:\Developer\lowlvl-cli\bin\x.exe")
        );
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\UNC\srv\share\x")),
            PathBuf::from(r"\\srv\share\x")
        );
        assert_eq!(
            strip_verbatim(Path::new("/usr/bin/x")),
            PathBuf::from("/usr/bin/x")
        );
    }

    #[test]
    fn first_run_copies_old_settings_once() {
        let t = std::env::temp_dir().join(format!("lowlvl-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let old = AppPaths {
            config_dir: t.join("old"),
            cache_dir: t.join("old-cache"),
            portable_root: None,
        };
        std::fs::create_dir_all(old.themes_dir()).unwrap();
        std::fs::write(old.config_file(), "theme = \"Nord\"\n").unwrap();
        std::fs::write(old.themes_dir().join("mine.toml"), "name = \"Mine\"\n").unwrap();
        std::fs::write(old.themes_dir().join("notes.txt"), "x").unwrap();
        let new = AppPaths::resolve(|_| None, Some(t.join("dev"))).unwrap();
        let copied = new.migrate_from(&old);
        assert_eq!(copied.len(), 2, "{copied:?}");
        assert!(
            std::fs::read_to_string(new.config_file())
                .unwrap()
                .contains("Nord")
        );
        assert!(new.themes_dir().join("mine.toml").is_file());
        assert!(!new.themes_dir().join("notes.txt").exists());
        // second run: the portable settings are left alone
        std::fs::write(new.config_file(), "theme = \"Lowlvl Dark\"\n").unwrap();
        assert!(new.migrate_from(&old).is_empty());
        assert!(
            std::fs::read_to_string(new.config_file())
                .unwrap()
                .contains("Lowlvl")
        );
        // a standard install never migrates
        assert!(old.migrate_from(&old).is_empty());
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn portable_layout() {
        let root = std::env::temp_dir().join(format!("lowlvl-portable-{}", std::process::id()));
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let exe = root.join("bin").join("lowlvl-cli");
        assert_eq!(portable_root_for_exe(&exe), Some(root.clone()));
        assert_eq!(portable_root_for_exe(&root.join("lowlvl-cli")), None);

        let p = AppPaths::resolve(|_| None, Some(root.clone())).unwrap();
        assert_eq!(p.config_file(), root.join("config").join("config.toml"));
        assert_eq!(p.themes_dir(), root.join("themes"));
        assert_eq!(p.crash_log(), root.join("logs").join("crash.log"));
        assert_eq!(p.portable_arduino_data(), Some(root.join("arduino-data")));
        assert_eq!(p.portable_sketches(), Some(root.join("sketches")));

        // LOWLVL_CONFIG_DIR (tests, CI) beats the folder next to the exe…
        let cfg = root.join("elsewhere");
        let p = AppPaths::resolve(
            |k| (k == "LOWLVL_CONFIG_DIR").then(|| cfg.clone()),
            Some(root.clone()),
        )
        .unwrap();
        assert_eq!(p.portable_root, None);
        // …and LOWLVL_HOME beats both.
        let p = AppPaths::resolve(
            |k| match k {
                "LOWLVL_HOME" => Some(root.clone()),
                "LOWLVL_CONFIG_DIR" => Some(cfg.clone()),
                _ => None,
            },
            None,
        )
        .unwrap();
        assert_eq!(p.portable_root, Some(root.clone()));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn filenames() {
        assert!(is_safe_theme_filename("nord.toml"));
        assert!(is_safe_theme_filename("my-theme_2.toml"));
        for bad in [
            "",
            ".toml",
            "../x.toml",
            "a/b.toml",
            r"a\b.toml",
            ".hidden.toml",
            "x.txt",
            "con:.toml",
            "é.toml",
        ] {
            assert!(!is_safe_theme_filename(bad), "{bad}");
        }
        assert!(!is_safe_filename(&"a".repeat(65)));
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("My Theme!"), "my-theme");
        assert_eq!(slugify("  ##  "), "theme");
        assert!(is_safe_theme_filename(&format!(
            "{}.toml",
            slugify(&"x".repeat(200))
        )));
    }
}
