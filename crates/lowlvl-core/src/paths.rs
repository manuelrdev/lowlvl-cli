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

/// An installed lowlvl program (`lowlvl-sim`, `lowlvl-desktop`, …): beside
/// this executable (also inside a sibling macOS `.app`), in `/Applications` or
/// `~/Applications`, then on `PATH`.
pub fn find_companion(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        candidates.push(dir.join(&file));
        // Foo.app/Contents/MacOS/foo → the folder holding Foo.app
        if let Some(apps) = dir.ancestors().nth(3) {
            candidates.push(apps.join(format!("{name}.app/Contents/MacOS/{name}")));
            candidates.push(apps.join(&file));
        }
    }
    if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from(format!(
            "/Applications/{name}.app/Contents/MacOS/{name}"
        )));
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(
                Path::new(&home).join(format!("Applications/{name}.app/Contents/MacOS/{name}")),
            );
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join(&file)));
    }
    candidates.into_iter().find(|p| p.is_file())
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
