// SPDX-License-Identifier: Apache-2.0
//! `config.toml` model. Loading never fails hard: a missing file yields
//! defaults, a broken file yields defaults plus a warning (and is left
//! untouched on disk so the user can fix it).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

pub const CONFIG_SCHEMA_VERSION: u32 = 1;
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticStyle {
    Banner,
    Inline,
    Toast,
    Drawer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LspMode {
    #[default]
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LineEnding {
    None,
    #[default]
    Nl,
    Cr,
    Nlcr,
}

impl LineEnding {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            LineEnding::None => b"",
            LineEnding::Nl => b"\n",
            LineEnding::Cr => b"\r",
            LineEnding::Nlcr => b"\r\n",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EditorConfig {
    pub tab_width: u8,
    pub insert_spaces: bool,
    /// Empty → `$VISUAL` / `$EDITOR`.
    pub external_editor: String,
    pub format_on_save: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            tab_width: 2,
            insert_spaces: true,
            external_editor: String::new(),
            format_on_save: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiagnosticsConfig {
    pub styles: Vec<DiagnosticStyle>,
    pub toast_timeout_ms: u32,
    pub lsp: LspMode,
}

impl Default for DiagnosticsConfig {
    fn default() -> Self {
        Self {
            styles: vec![DiagnosticStyle::Banner, DiagnosticStyle::Inline],
            toast_timeout_ms: 4000,
            lsp: LspMode::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SerialConfig {
    pub default_baud: u32,
    pub line_ending: LineEnding,
    pub ring_lines: u32,
    pub filters: Vec<String>,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            default_baud: 115_200,
            line_ending: LineEnding::Nl,
            ring_lines: 10_000,
            filters: vec!["time".into(), "colorize".into()],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct UpdatesConfig {
    /// Opt-in: no network access without consent.
    pub check_on_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ToolsConfig {
    /// Absolute paths overriding toolchain detection (empty = auto).
    pub arduino_cli: String,
    pub clangd: String,
    pub clang_format: String,
    pub pio: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    pub first_run_completed: bool,
    pub theme: String,
    pub recent_projects: Vec<String>,
    pub editor: EditorConfig,
    pub diagnostics: DiagnosticsConfig,
    pub serial: SerialConfig,
    pub updates: UpdatesConfig,
    pub tools: ToolsConfig,
    /// Keymap overrides: action id → chords.
    pub keys: BTreeMap<String, Vec<String>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            first_run_completed: false,
            theme: crate::theme::NATIVE_THEME.to_string(),
            recent_projects: Vec::new(),
            editor: EditorConfig::default(),
            diagnostics: DiagnosticsConfig::default(),
            serial: SerialConfig::default(),
            updates: UpdatesConfig::default(),
            tools: ToolsConfig::default(),
            keys: BTreeMap::new(),
        }
    }
}

/// Result of loading: always a usable config, plus anything worth telling the user.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub config: Config,
    pub warnings: Vec<String>,
    /// `false` when the file did not exist yet.
    pub existed: bool,
}

impl Config {
    pub fn load(path: &Path) -> Loaded {
        let mut warnings = Vec::new();
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Loaded {
                    config: Config::default(),
                    warnings,
                    existed: false,
                };
            }
            Err(e) => {
                warnings.push(format!("{}: {e}; using defaults", path.display()));
                return Loaded {
                    config: Config::default(),
                    warnings,
                    existed: true,
                };
            }
        };
        if meta.len() > MAX_CONFIG_BYTES {
            warnings.push(format!(
                "{} is larger than 1 MiB; using defaults",
                path.display()
            ));
            return Loaded {
                config: Config::default(),
                warnings,
                existed: true,
            };
        }
        let config = match std::fs::read_to_string(path) {
            Ok(src) => match Self::parse(&src) {
                Ok(mut c) => {
                    c.normalize(&mut warnings);
                    c
                }
                Err(e) => {
                    warnings.push(format!("{}: {e}; using defaults", path.display()));
                    Config::default()
                }
            },
            Err(e) => {
                warnings.push(format!("{}: {e}; using defaults", path.display()));
                Config::default()
            }
        };
        Loaded {
            config,
            warnings,
            existed: true,
        }
    }

    pub fn parse(src: &str) -> Result<Self, String> {
        toml::from_str(src).map_err(|e: toml::de::Error| e.message().to_string())
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Clamp out-of-range values instead of rejecting the whole file.
    fn normalize(&mut self, warnings: &mut Vec<String>) {
        if self.schema_version > CONFIG_SCHEMA_VERSION {
            warnings.push(format!(
                "config schema_version {} is newer than this build supports ({CONFIG_SCHEMA_VERSION}); unknown settings may be ignored",
                self.schema_version
            ));
        }
        if !(1..=16).contains(&self.editor.tab_width) {
            warnings.push(format!(
                "editor.tab_width {} out of range; using 2",
                self.editor.tab_width
            ));
            self.editor.tab_width = 2;
        }
        if !(300..=5_000_000).contains(&self.serial.default_baud) {
            warnings.push(format!(
                "serial.default_baud {} out of range; using 115200",
                self.serial.default_baud
            ));
            self.serial.default_baud = 115_200;
        }
        self.serial.ring_lines = self.serial.ring_lines.clamp(100, 1_000_000);
        self.diagnostics.styles.dedup();
        self.recent_projects.truncate(20);
    }

    /// Write atomically: temp file in the same directory, then rename.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = self
            .to_toml()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(".config.toml.tmp");
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)
    }

    /// Record a project at the top of the recent list.
    pub fn push_recent(&mut self, project: &str) {
        self.recent_projects.retain(|p| p != project);
        self.recent_projects.insert(0, project.to_string());
        self.recent_projects.truncate(20);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let c = Config::default();
        let back = Config::parse(&c.to_toml().unwrap()).unwrap();
        assert_eq!(c, back);
        assert!(!c.updates.check_on_start, "network must be opt-in");
        assert_eq!(c.theme, "Terminal Native");
    }

    #[test]
    fn partial_file_fills_defaults() {
        let c =
            Config::parse("theme = \"Nord\"\n[diagnostics]\nstyles = [\"toast\", \"drawer\"]\n")
                .unwrap();
        assert_eq!(c.theme, "Nord");
        assert_eq!(
            c.diagnostics.styles,
            vec![DiagnosticStyle::Toast, DiagnosticStyle::Drawer]
        );
        assert_eq!(c.serial.default_baud, 115_200);
    }

    #[test]
    fn typos_are_reported() {
        assert!(Config::parse("[editor]\ntab_widht = 4\n").is_err());
        assert!(Config::parse("[diagnostics]\nstyles = [\"popup\"]\n").is_err());
    }

    #[test]
    fn load_missing_broken_and_clamped() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        let l = Config::load(&p);
        assert!(!l.existed && l.warnings.is_empty());

        std::fs::write(&p, "theme = ").unwrap();
        let l = Config::load(&p);
        assert!(l.existed);
        assert_eq!(l.warnings.len(), 1);
        assert_eq!(l.config, Config::default());

        std::fs::write(&p, "[editor]\ntab_width = 0\n[serial]\ndefault_baud = 7\n").unwrap();
        let l = Config::load(&p);
        assert_eq!(l.warnings.len(), 2);
        assert_eq!(l.config.editor.tab_width, 2);
    }

    #[test]
    fn save_is_atomic_and_loadable() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("nested").join("config.toml");
        let mut c = Config {
            first_run_completed: true,
            ..Default::default()
        };
        c.push_recent("/a");
        c.push_recent("/b");
        c.push_recent("/a");
        c.save(&p).unwrap();
        let l = Config::load(&p);
        assert!(l.warnings.is_empty());
        assert_eq!(l.config.recent_projects, vec!["/a", "/b"]);
        assert!(!dir.path().join("nested").join(".config.toml.tmp").exists());
    }
}
