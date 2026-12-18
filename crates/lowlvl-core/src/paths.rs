// SPDX-License-Identifier: Apache-2.0
//! Config / theme / cache locations and filename sanitising.
//!
//! * Windows: `%APPDATA%\lowlvl-cli\`
//! * Linux & macOS: `$XDG_CONFIG_HOME/lowlvl-cli/` or `~/.config/lowlvl-cli/`
//!
//! `LOWLVL_CONFIG_DIR` overrides the config directory (tests, portable installs).

use std::path::PathBuf;

pub const APP_DIR: &str = "lowlvl-cli";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl AppPaths {
    /// Resolve paths from the real environment.
    pub fn detect() -> Option<Self> {
        Self::from_env(|k| std::env::var_os(k).map(PathBuf::from))
    }

    /// Resolve paths with an injectable environment lookup (testable).
    pub fn from_env(env: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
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
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn themes_dir(&self) -> PathBuf {
        self.config_dir.join("themes")
    }

    pub fn log_file(&self) -> PathBuf {
        self.cache_dir.join("lowlvl-cli.log")
    }

    pub fn crash_log(&self) -> PathBuf {
        self.cache_dir.join("crash.log")
    }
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
