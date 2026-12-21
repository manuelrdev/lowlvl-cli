// SPDX-License-Identifier: Apache-2.0
//! `config.toml` model. Loading never fails hard: a missing file yields
//! defaults, a broken file yields defaults plus a warning (and is left
//! untouched on disk so the user can fix it).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TelemetryStyle {
    #[default]
    Bar,
    Numbers,
    Off,
}
impl TelemetryStyle {
    pub fn cycle(self, reverse: bool) -> Self {
        match (self, reverse) {
            (Self::Bar, false) | (Self::Off, true) => Self::Numbers,
            (Self::Numbers, false) | (Self::Bar, true) => Self::Off,
            _ => Self::Bar,
        }
    }
}
/// v2: configs written before v0.4 saved `mouse_enabled = false` (the old
/// default) and nothing ever turned it back on, so clicks fell through to
/// the terminal as text selection. Loading a v1 file enables the mouse once.
pub const CONFIG_SCHEMA_VERSION: u32 = 2;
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
            ring_lines: 2_000,
            filters: vec!["time".into(), "colorize".into()],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpdatesConfig {
    /// Check GitHub for a newer lowlvl-cli in the background after start-up
    /// (at most once per `check_cooldown_hours`; `--offline` skips it).
    #[serde(alias = "check_on_start")]
    pub auto_check_updates: bool,
    /// Minimum hours between two lowlvl-cli release checks.
    pub check_cooldown_hours: u32,
    /// A lowlvl-cli version the user chose to skip (`[S] Skip Version`).
    pub skipped_cli_version: String,
    /// Check a newly connected board's core (and connectivity firmware) for updates.
    pub auto_check_board_updates: bool,
    /// Minimum hours between two update checks for the same board.
    pub board_update_check_cooldown_hours: u32,
    /// Board updates the user skipped, as `core:<platform>@<version>` or
    /// `fw:<fqbn>@<version>`.
    pub skipped_board_updates: Vec<String>,
    /// Show a one-time "What's New" summary after lowlvl-cli is updated.
    pub show_update_changelog: bool,
    /// The release whose "What's New" summary was last shown (or skipped).
    pub last_seen_changelog_version: String,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            auto_check_updates: false,
            check_cooldown_hours: 6,
            skipped_cli_version: String::new(),
            auto_check_board_updates: false,
            board_update_check_cooldown_hours: 12,
            skipped_board_updates: Vec::new(),
            show_update_changelog: true,
            last_seen_changelog_version: String::new(),
        }
    }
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PlotMode {
    #[default]
    Minimal,
    Advanced,
}

/// How the Serial Monitor and Plotter pick their baud rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BaudMatch {
    /// Follow the sketch's `Serial.begin(<baud>)`, else the project / default rate.
    #[default]
    Auto,
    /// Always use `plotter.baud_rate`.
    Manual,
}

impl BaudMatch {
    pub fn toggled(self) -> Self {
        match self {
            Self::Auto => Self::Manual,
            Self::Manual => Self::Auto,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Manual => "Manual",
        }
    }
}

/// `[plotter]` in config.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlotterConfig {
    pub baud_match: BaudMatch,
    pub baud_rate: u32,
}

impl Default for PlotterConfig {
    fn default() -> Self {
        Self {
            baud_match: BaudMatch::Auto,
            baud_rate: crate::serial::baud::FALLBACK_BAUD,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioConfig {
    pub syntax: bool,
    pub split: bool,
    pub axes: bool,
    pub grid: bool,
    pub cursors: bool,
    pub wheel: bool,
    pub units: String,
    pub scale_mv: u32,
    pub current_units: String,
    pub current_scale: u32,
    pub sample_us: u32,
    pub samples: usize,
    pub trigger: String,
    pub source: String,
    pub detect: bool,
    pub backend: String,
    pub interface: String,
    pub clock_khz: u32,
    pub rtt: bool,
    pub swo: bool,
    pub svd: String,
    pub optimization: String,
}
impl Default for StudioConfig {
    fn default() -> Self {
        Self {
            syntax: true,
            split: false,
            axes: true,
            grid: true,
            cursors: true,
            wheel: true,
            units: "V".into(),
            scale_mv: 1000,
            current_units: "mA".into(),
            current_scale: 1000,
            sample_us: 1000,
            samples: 4096,
            trigger: "Rising".into(),
            source: "Serial".into(),
            detect: true,
            backend: "probe-rs".into(),
            interface: "SWD".into(),
            clock_khz: 1000,
            rtt: false,
            swo: false,
            svd: String::new(),
            optimization: "-O0".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    pub first_run_completed: bool,
    pub theme: String,
    pub telemetry_style: TelemetryStyle,
    pub mouse_enabled: bool,
    /// macOS: treat Option symbols (`¡`, `™`, `∑`...) from terminals that do
    /// not send Option as Alt as `Opt+key` shortcuts.
    pub macos_option_symbols: bool,
    pub plotter_mode: PlotMode,
    pub plotter: PlotterConfig,
    pub studio: StudioConfig,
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
            telemetry_style: Default::default(),
            mouse_enabled: true,
            macos_option_symbols: true,
            plotter_mode: PlotMode::Minimal,
            plotter: PlotterConfig::default(),
            studio: StudioConfig::default(),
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
        if self.schema_version < 2 {
            self.mouse_enabled = true;
            self.schema_version = CONFIG_SCHEMA_VERSION;
        }
        if self.schema_version > CONFIG_SCHEMA_VERSION {
            warnings.push(format!(
                "config schema_version {} is newer than this build supports ({CONFIG_SCHEMA_VERSION}); unknown settings may be ignored",
                self.schema_version
            ));
        }
        if !(2..=16).contains(&self.editor.tab_width) {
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
        if !(300..=5_000_000).contains(&self.plotter.baud_rate) {
            warnings.push(format!(
                "plotter.baud_rate {} out of range; using 115200",
                self.plotter.baud_rate
            ));
            self.plotter.baud_rate = crate::serial::baud::FALLBACK_BAUD;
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
        assert!(!c.updates.auto_check_updates);
        assert_eq!(c.updates.check_cooldown_hours, 6);
        assert_eq!(c.updates.board_update_check_cooldown_hours, 12);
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
    fn schema_one_turns_the_old_mouse_default_back_on() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        std::fs::write(&p, "schema_version = 1\nmouse_enabled = false\n").unwrap();
        let l = Config::load(&p);
        assert!(l.config.mouse_enabled && l.warnings.is_empty());
        assert_eq!(l.config.schema_version, CONFIG_SCHEMA_VERSION);
        // A choice saved by this version is kept.
        let mut off = Config {
            mouse_enabled: false,
            ..Config::default()
        };
        std::fs::write(&p, off.to_toml().unwrap()).unwrap();
        off = Config::load(&p).config;
        assert!(!off.mouse_enabled);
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

    #[test]
    fn plotter_baud_settings_round_trip() {
        let c = Config::default();
        assert_eq!(c.plotter.baud_match, BaudMatch::Auto);
        assert_eq!(c.plotter.baud_rate, 115_200);
        // older files without [plotter] still load with the defaults
        let old = Config::parse("plotter_mode = \"advanced\"\n").unwrap();
        assert_eq!(old.plotter, PlotterConfig::default());
        assert_eq!(old.plotter_mode, PlotMode::Advanced);

        let mut c = Config::default();
        c.plotter.baud_match = BaudMatch::Manual;
        c.plotter.baud_rate = 921_600;
        let text = c.to_toml().unwrap();
        assert!(text.contains("[plotter]"));
        assert!(text.contains("baud_match = \"manual\""));
        assert!(text.contains("baud_rate = 921600"));
        assert_eq!(Config::parse(&text).unwrap(), c);
        assert_eq!(
            Config::parse("[plotter]\nbaud_match = \"auto\"\n")
                .unwrap()
                .plotter
                .baud_match,
            BaudMatch::Auto
        );
        assert!(Config::parse("[plotter]\nbaud_match = \"sometimes\"\n").is_err());
        assert_eq!(BaudMatch::Auto.toggled(), BaudMatch::Manual);

        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        std::fs::write(&p, "[plotter]\nbaud_rate = 3\n").unwrap();
        let l = Config::load(&p);
        assert_eq!(l.warnings.len(), 1);
        assert_eq!(l.config.plotter.baud_rate, 115_200);
    }

    #[test]
    fn legacy_update_key_still_loads() {
        let c: Config = toml::from_str("[updates]\ncheck_on_start = false\n").unwrap();
        assert!(!c.updates.auto_check_updates);
        assert!(!c.updates.auto_check_board_updates);
    }
}
