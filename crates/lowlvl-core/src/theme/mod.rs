// SPDX-License-Identifier: Apache-2.0
//! Theme schema, validation, built-ins and registry.
//!
//! A theme is a TOML file with `[ui]`, `[diagnostics]`, `[syntax]` and
//! `[plotter]` sections. Every key holds either a color (`"reset"`, an ANSI
//! name, `0-255`, `"#RRGGBB"`) or a table `{ color, bg, bold, italic,
//! underline, reverse }`. Missing keys inherit from `Terminal Native`.
//! See `docs/THEMES.md`.

mod color;

pub use color::{Color, ColorDepth};

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use thiserror::Error;

/// Hard cap on theme source size (themes are data, never large).
pub const MAX_THEME_BYTES: usize = 64 * 1024;
pub const NATIVE_THEME: &str = "Terminal Native";

macro_rules! slots {
    ($($variant:ident => $key:literal),* $(,)?) => {
        /// Every styleable element of the UI.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Slot { $($variant),* }

        impl Slot {
            pub const ALL: &'static [Slot] = &[$(Slot::$variant),*];

            /// `section.key` as written in theme files.
            pub fn key(self) -> &'static str {
                match self { $(Slot::$variant => $key),* }
            }

            pub fn from_key(key: &str) -> Option<Slot> {
                match key { $($key => Some(Slot::$variant),)* _ => None }
            }
        }
    };
}

slots! {
    UiBg => "ui.bg",
    UiBgAlt => "ui.bg_alt",
    UiBgElev => "ui.bg_elev",
    UiAccent2 => "ui.accent2",
    UiOk => "ui.ok",
    UiFg => "ui.fg",
    UiBorder => "ui.border",
    UiBorderFocused => "ui.border_focused",
    UiAccent => "ui.accent",
    UiMuted => "ui.muted",
    UiTabActiveBg => "ui.tab_active_bg",
    UiTabActiveFg => "ui.tab_active_fg",
    UiTabInactiveFg => "ui.tab_inactive_fg",
    UiStatusBg => "ui.status_bg",
    UiStatusFg => "ui.status_fg",
    UiSelectionBg => "ui.selection_bg",
    UiCursorLineBg => "ui.cursor_line_bg",
    UiLineNumber => "ui.line_number",
    UiLineNumberActive => "ui.line_number_active",
    DiagError => "diagnostics.error",
    DiagWarning => "diagnostics.warning",
    DiagInfo => "diagnostics.info",
    DiagBannerErrorBg => "diagnostics.banner_error_bg",
    DiagBannerErrorFg => "diagnostics.banner_error_fg",
    DiagBannerWarningBg => "diagnostics.banner_warning_bg",
    DiagBannerWarningFg => "diagnostics.banner_warning_fg",
    DiagInlineText => "diagnostics.inline_text",
    SynKeyword => "syntax.keyword",
    SynType => "syntax.type",
    SynFunction => "syntax.function",
    SynString => "syntax.string",
    SynNumber => "syntax.number",
    SynComment => "syntax.comment",
    SynPreprocessor => "syntax.preprocessor",
    SynArduinoBuiltin => "syntax.arduino_builtin",
    SynOperator => "syntax.operator",
    SynPunctuation => "syntax.punctuation",
    SynIdentifier => "syntax.identifier",
    PlotAxis => "plotter.axis",
    PlotLabel => "plotter.label",
}

/// Style for one slot. `color` is the slot's primary color (foreground for
/// text slots, background for `*_bg` slots); `bg` is an optional extra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotStyle {
    pub color: Option<Color>,
    pub bg: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub reverse: bool,
}

impl SlotStyle {
    pub const fn color(c: Color) -> Self {
        Self {
            color: Some(c),
            bg: None,
            bold: false,
            italic: false,
            underline: false,
            reverse: false,
        }
    }

    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    fn has_modifiers(&self) -> bool {
        self.bg.is_some() || self.bold || self.italic || self.underline || self.reverse
    }

    fn downsample(self, depth: ColorDepth) -> Self {
        Self {
            color: self.color.map(|c| c.downsample(depth)),
            bg: self.bg.map(|c| c.downsample(depth)),
            ..self
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ThemeError {
    #[error("theme file is larger than {MAX_THEME_BYTES} bytes")]
    TooLarge,
    #[error("theme is not valid TOML: {0}")]
    Toml(String),
    #[error("theme is missing a `name`")]
    MissingName,
    #[error("invalid theme name: {0}")]
    BadName(String),
    #[error("unsupported schema_version {0} (expected 1)")]
    Schema(i64),
    #[error("`{key}`: {reason}")]
    InvalidValue { key: String, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub min_colors: ColorDepth,
    styles: BTreeMap<Slot, SlotStyle>,
    series: Vec<Color>,
}

use Color::Ansi;
const fn ansi(i: u8) -> SlotStyle {
    SlotStyle::color(Ansi(i))
}

/// `Terminal Native` defaults: inherit the terminal's background and use only
/// the 16 ANSI colors so the UI matches whatever palette the user configured.
pub fn native_style(slot: Slot) -> SlotStyle {
    use Slot::*;
    match slot {
        UiOk => ansi(10),
        UiAccent2 => ansi(11),
        UiBgAlt | UiBgElev | UiBg | UiFg | UiStatusBg | UiCursorLineBg | SynIdentifier
        | SynOperator | SynPunctuation => SlotStyle::color(Color::Reset),
        UiBorder | UiMuted | UiLineNumber | PlotAxis => ansi(8),
        UiBorderFocused | UiAccent | SynArduinoBuiltin => ansi(6),
        UiTabActiveBg => ansi(4),
        UiTabActiveFg => ansi(15).bold(),
        UiTabInactiveFg | PlotLabel => ansi(7),
        UiStatusFg => ansi(7),
        UiSelectionBg => ansi(8),
        UiLineNumberActive => ansi(15),
        DiagError => ansi(9).bold(),
        DiagWarning => ansi(11),
        DiagInfo => ansi(12),
        DiagBannerErrorBg => ansi(1),
        DiagBannerErrorFg | DiagBannerWarningFg => ansi(15).bold(),
        DiagBannerWarningBg => ansi(3),
        DiagInlineText => ansi(8).italic(),
        SynKeyword => ansi(5).bold(),
        SynType => ansi(3),
        SynFunction => ansi(4),
        SynString => ansi(2),
        SynNumber => ansi(13),
        SynComment => ansi(8).italic(),
        SynPreprocessor => ansi(6),
    }
}

const NATIVE_SERIES: [Color; 6] = [Ansi(9), Ansi(10), Ansi(12), Ansi(11), Ansi(13), Ansi(14)];

impl Theme {
    pub fn terminal_native() -> Self {
        Self {
            name: NATIVE_THEME.to_string(),
            min_colors: ColorDepth::Ansi16,
            styles: BTreeMap::new(),
            series: Vec::new(),
        }
    }

    /// Resolved style for a slot (own value or the Terminal Native default).
    pub fn style(&self, slot: Slot) -> SlotStyle {
        self.styles
            .get(&slot)
            .copied()
            .unwrap_or_else(|| native_style(slot))
    }

    /// Value explicitly set by this theme, if any.
    pub fn own_style(&self, slot: Slot) -> Option<SlotStyle> {
        self.styles.get(&slot).copied()
    }

    pub fn set_style(&mut self, slot: Slot, style: SlotStyle) {
        self.styles.insert(slot, style);
    }

    pub fn series(&self) -> &[Color] {
        if self.series.is_empty() {
            &NATIVE_SERIES
        } else {
            &self.series
        }
    }

    /// Copy of this theme adapted to the terminal's color depth.
    pub fn for_depth(&self, depth: ColorDepth) -> Theme {
        Theme {
            name: self.name.clone(),
            min_colors: self.min_colors.min(depth),
            styles: self
                .styles
                .iter()
                .map(|(k, v)| (*k, v.downsample(depth)))
                .collect(),
            series: self.series.iter().map(|c| c.downsample(depth)).collect(),
        }
    }

    /// Parse and validate theme TOML. Returns the theme plus non-fatal warnings
    /// (unknown keys). Any invalid value is a hard error so callers can fall
    /// back to `Terminal Native`.
    pub fn from_toml(src: &str) -> Result<(Theme, Vec<String>), ThemeError> {
        if src.len() > MAX_THEME_BYTES {
            return Err(ThemeError::TooLarge);
        }
        let table: toml::Table = src
            .parse()
            .map_err(|e: toml::de::Error| ThemeError::Toml(e.message().to_string()))?;
        let mut warnings = Vec::new();

        let name = match table.get("name") {
            Some(toml::Value::String(s)) => s.trim().to_string(),
            Some(_) => return Err(ThemeError::BadName("must be a string".into())),
            None => return Err(ThemeError::MissingName),
        };
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(ThemeError::BadName(
                "must be 1-64 printable characters".into(),
            ));
        }
        if let Some(v) = table.get("schema_version") {
            match v.as_integer() {
                Some(1) => {}
                Some(n) => return Err(ThemeError::Schema(n)),
                None => {
                    return Err(ThemeError::InvalidValue {
                        key: "schema_version".into(),
                        reason: "must be an integer".into(),
                    });
                }
            }
        }
        let min_colors = match table.get("min_colors") {
            None => ColorDepth::TrueColor,
            Some(v) => {
                let s = match v {
                    toml::Value::Integer(i) => i.to_string(),
                    toml::Value::String(s) => s.clone(),
                    _ => String::new(),
                };
                ColorDepth::parse(&s).ok_or_else(|| ThemeError::InvalidValue {
                    key: "min_colors".into(),
                    reason: "expected 16, 256 or \"truecolor\"".into(),
                })?
            }
        };

        let mut theme = Theme {
            name,
            min_colors,
            styles: BTreeMap::new(),
            series: Vec::new(),
        };
        for (section, value) in &table {
            match section.as_str() {
                "name" | "schema_version" | "min_colors" | "author" | "description" => continue,
                "ui" | "diagnostics" | "syntax" | "plotter" => {}
                other => {
                    warnings.push(format!("unknown top-level key `{other}` ignored"));
                    continue;
                }
            }
            let Some(entries) = value.as_table() else {
                return Err(ThemeError::InvalidValue {
                    key: section.clone(),
                    reason: "must be a table".into(),
                });
            };
            for (k, v) in entries {
                let full = format!("{section}.{k}");
                if full == "plotter.series" {
                    theme.series = parse_series(v).map_err(|reason| ThemeError::InvalidValue {
                        key: full.clone(),
                        reason,
                    })?;
                    continue;
                }
                let Some(slot) = Slot::from_key(&full) else {
                    warnings.push(format!("unknown key `{full}` ignored"));
                    continue;
                };
                let style = parse_style(v, &full, &mut warnings)
                    .map_err(|reason| ThemeError::InvalidValue { key: full, reason })?;
                theme.styles.insert(slot, style);
            }
        }
        Ok((theme, warnings))
    }

    /// Serialise to theme TOML (used by the Theme Creator / Duplicator).
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "name = {}", toml_string(&self.name));
        let _ = writeln!(out, "schema_version = 1");
        let _ = writeln!(out, "min_colors = \"{}\"", self.min_colors.label());
        for section in ["ui", "diagnostics", "syntax", "plotter"] {
            let _ = writeln!(out, "\n[{section}]");
            for slot in Slot::ALL {
                let Some((sec, key)) = slot.key().split_once('.') else {
                    continue;
                };
                if sec != section {
                    continue;
                }
                if let Some(style) = self.styles.get(slot) {
                    let _ = writeln!(out, "{key} = {}", style_literal(style));
                }
            }
            if section == "plotter" && !self.series.is_empty() {
                let list: Vec<String> = self.series.iter().map(Color::to_string).collect();
                let _ = writeln!(out, "series = [{}]", list.join(", "));
            }
        }
        out
    }
}

fn toml_string(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

fn style_literal(s: &SlotStyle) -> String {
    let color = s.color.map(|c| c.to_string());
    if !s.has_modifiers() {
        return color.unwrap_or_else(|| "\"reset\"".to_string());
    }
    let mut parts = Vec::new();
    if let Some(c) = color {
        parts.push(format!("color = {c}"));
    }
    if let Some(bg) = s.bg {
        parts.push(format!("bg = {bg}"));
    }
    for (flag, name) in [
        (s.bold, "bold"),
        (s.italic, "italic"),
        (s.underline, "underline"),
        (s.reverse, "reverse"),
    ] {
        if flag {
            parts.push(format!("{name} = true"));
        }
    }
    format!("{{ {} }}", parts.join(", "))
}

fn parse_color(v: &toml::Value) -> Result<Color, String> {
    match v {
        toml::Value::String(s) => Color::parse_str(s),
        toml::Value::Integer(i) => Color::from_index(*i),
        _ => Err("expected a color string or 0-255".into()),
    }
}

fn parse_series(v: &toml::Value) -> Result<Vec<Color>, String> {
    let arr = v.as_array().ok_or("expected an array of colors")?;
    if arr.is_empty() || arr.len() > 16 {
        return Err("expected 1-16 colors".into());
    }
    arr.iter().map(parse_color).collect()
}

fn parse_style(
    v: &toml::Value,
    key: &str,
    warnings: &mut Vec<String>,
) -> Result<SlotStyle, String> {
    if let Some(t) = v.as_table() {
        let mut s = SlotStyle::default();
        for (k, val) in t {
            match k.as_str() {
                "color" | "fg" => s.color = Some(parse_color(val)?),
                "bg" => s.bg = Some(parse_color(val)?),
                "bold" | "italic" | "underline" | "reverse" => {
                    let b = val
                        .as_bool()
                        .ok_or_else(|| format!("`{k}` must be true/false"))?;
                    match k.as_str() {
                        "bold" => s.bold = b,
                        "italic" => s.italic = b,
                        "underline" => s.underline = b,
                        _ => s.reverse = b,
                    }
                }
                other => warnings.push(format!("unknown attribute `{other}` in `{key}` ignored")),
            }
        }
        Ok(s)
    } else {
        Ok(SlotStyle::color(parse_color(v)?))
    }
}

/// Built-in theme sources, compiled into the binary.
pub const BUILTIN_SOURCES: &[&str] = &[
    include_str!("../../themes/terminal-native.toml"),
    include_str!("../../themes/lowlvl-dark.toml"),
    include_str!("../../themes/arduino-classic-dark.toml"),
    include_str!("../../themes/gruvbox-dark.toml"),
    include_str!("../../themes/catppuccin-mocha.toml"),
    include_str!("../../themes/dracula.toml"),
    include_str!("../../themes/nord.toml"),
    include_str!("../../themes/solarized-light.toml"),
    include_str!("../../themes/high-contrast-mono.toml"),
    include_str!("../../themes/cyberpunk-neon.toml"),
    include_str!("../../themes/ocean-waves.toml"),
    include_str!("../../themes/crimson-ember.toml"),
    include_str!("../../themes/emerald-matrix.toml"),
    include_str!("../../themes/sunset-vapor.toml"),
];

/// All available themes: built-ins first, then user themes (which may
/// override a built-in of the same name).
#[derive(Debug, Clone)]
pub struct ThemeRegistry {
    themes: Vec<Theme>,
    pub warnings: Vec<String>,
}

impl ThemeRegistry {
    pub fn builtin() -> Self {
        let mut themes = Vec::new();
        let mut warnings = Vec::new();
        for src in BUILTIN_SOURCES {
            match Theme::from_toml(src) {
                Ok((t, _)) => themes.push(t),
                Err(e) => warnings.push(format!("built-in theme failed to load: {e}")),
            }
        }
        if !themes.iter().any(|t| t.name == NATIVE_THEME) {
            themes.insert(0, Theme::terminal_native());
        }
        Self { themes, warnings }
    }

    /// Built-ins plus every valid `*.toml` in `dir`. Invalid files are skipped
    /// with a warning naming the file and the problem.
    pub fn load(dir: Option<&Path>) -> Self {
        let mut reg = Self::builtin();
        let Some(dir) = dir else { return reg };
        let Ok(entries) = std::fs::read_dir(dir) else {
            return reg;
        };
        let mut files: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let fname = path.file_name().and_then(|f| f.to_str()).unwrap_or("");
            if fname.starts_with('.')
                || fname.eq_ignore_ascii_case("index.toml")
                || fname.eq_ignore_ascii_case("index.json")
                || !fname.ends_with(".toml")
            {
                continue;
            }
            if !crate::paths::is_safe_theme_filename(fname) {
                reg.warnings
                    .push(format!("{fname}: unsafe theme filename, skipped"));
                continue;
            }
            match std::fs::metadata(&path) {
                Ok(m) if m.len() > MAX_THEME_BYTES as u64 => {
                    reg.warnings
                        .push(format!("{fname}: {}", ThemeError::TooLarge));
                    continue;
                }
                Err(e) => {
                    reg.warnings.push(format!("{fname}: {e}"));
                    continue;
                }
                Ok(_) => {}
            }
            let src = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(e) => {
                    reg.warnings.push(format!("{fname}: {e}"));
                    continue;
                }
            };
            match Theme::from_toml(&src) {
                Ok((theme, warns)) => {
                    reg.warnings
                        .extend(warns.into_iter().map(|w| format!("{fname}: {w}")));
                    reg.themes
                        .retain(|t| !t.name.eq_ignore_ascii_case(&theme.name));
                    reg.themes.push(theme);
                }
                Err(e) => reg.warnings.push(format!("{fname}: {e}")),
            }
        }
        reg
    }

    pub fn themes(&self) -> &[Theme] {
        &self.themes
    }

    pub fn names(&self) -> Vec<&str> {
        self.themes.iter().map(|t| t.name.as_str()).collect()
    }

    pub fn find(&self, name: &str) -> Option<&Theme> {
        let n = name.trim();
        self.themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(n))
            .or_else(|| {
                // also accept slugs such as `gruvbox-dark`
                self.themes
                    .iter()
                    .find(|t| crate::paths::slugify(&t.name) == crate::paths::slugify(n))
            })
    }

    /// Theme by name, or `Terminal Native` plus a warning if missing.
    pub fn resolve(&self, name: &str) -> (Theme, Option<String>) {
        match self.find(name) {
            Some(t) => (t.clone(), None),
            None => (
                self.find(NATIVE_THEME)
                    .cloned()
                    .unwrap_or_else(Theme::terminal_native),
                Some(format!("theme '{name}' not found; using {NATIVE_THEME}")),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtins_valid_without_warnings() {
        let names = [
            "Terminal Native",
            "Lowlvl Dark",
            "Arduino Classic Dark",
            "Gruvbox Dark",
            "Catppuccin Mocha",
            "Dracula",
            "Nord",
            "Solarized Light",
            "High Contrast Mono",
            "Cyberpunk Neon",
            "Ocean Waves",
            "Crimson Ember",
            "Emerald Matrix",
            "Sunset Vapor",
        ];
        assert_eq!(BUILTIN_SOURCES.len(), names.len());
        for (src, name) in BUILTIN_SOURCES.iter().zip(names) {
            let (t, warnings) = Theme::from_toml(src).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(t.name, name);
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
        }
        let reg = ThemeRegistry::builtin();
        assert!(reg.warnings.is_empty());
        assert_eq!(reg.themes().len(), 14);
    }

    #[test]
    fn native_uses_reset_and_ansi_only() {
        let t = ThemeRegistry::builtin()
            .find("terminal native")
            .cloned()
            .unwrap();
        for slot in Slot::ALL {
            let s = t.style(*slot);
            for c in [s.color, s.bg].into_iter().flatten() {
                assert!(matches!(c, Color::Reset | Color::Ansi(_)), "{}", slot.key());
            }
        }
        assert_eq!(t.style(Slot::UiBg).color, Some(Color::Reset));
    }

    #[test]
    fn full_themes_define_every_slot() {
        for t in ThemeRegistry::builtin().themes() {
            if t.name == NATIVE_THEME {
                continue;
            }
            for slot in Slot::ALL {
                assert!(
                    t.own_style(*slot).is_some(),
                    "{} lacks {}",
                    t.name,
                    slot.key()
                );
            }
        }
    }

    #[test]
    fn parsing_and_errors() {
        let (t, w) = Theme::from_toml(
            "name = \"T\"\n[ui]\nbg = \"#101010\"\nwat = 1\n[syntax]\ncomment = { color = 244, italic = true }\n[plotter]\nseries = [\"red\", 46]\n",
        )
        .unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(t.style(Slot::UiBg).color, Some(Color::Rgb(16, 16, 16)));
        assert!(t.style(Slot::SynComment).italic);
        assert_eq!(t.series(), &[Color::Ansi(1), Color::Indexed(46)]);
        // inherited from native
        assert_eq!(t.style(Slot::DiagError), native_style(Slot::DiagError));

        assert_eq!(
            Theme::from_toml("[ui]\n").unwrap_err(),
            ThemeError::MissingName
        );
        assert!(matches!(
            Theme::from_toml("name = \"x\"\n[ui]\nbg = \"#zz\"").unwrap_err(),
            ThemeError::InvalidValue { .. }
        ));
        assert!(matches!(
            Theme::from_toml("name = ").unwrap_err(),
            ThemeError::Toml(_)
        ));
        assert_eq!(
            Theme::from_toml("name = \"x\"\nschema_version = 2").unwrap_err(),
            ThemeError::Schema(2)
        );
        let big = format!("name = \"x\"\n#{}", "a".repeat(MAX_THEME_BYTES));
        assert_eq!(Theme::from_toml(&big).unwrap_err(), ThemeError::TooLarge);
    }

    #[test]
    fn to_toml_round_trips() {
        for t in ThemeRegistry::builtin().themes() {
            let (back, w) = Theme::from_toml(&t.to_toml()).unwrap();
            assert!(w.is_empty());
            assert_eq!(&back.name, &t.name);
            assert_eq!(back.styles, t.styles, "{}", t.name);
            assert_eq!(back.series, t.series);
        }
    }

    #[test]
    fn downsampled_theme_respects_depth() {
        let t = ThemeRegistry::builtin().find("Dracula").cloned().unwrap();
        let d = t.for_depth(ColorDepth::Ansi16);
        for slot in Slot::ALL {
            if let Some(c) = d.style(*slot).color {
                assert!(matches!(c, Color::Ansi(_) | Color::Reset));
            }
        }
    }

    #[test]
    fn registry_user_dir_overrides_and_skips_bad() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("nord.toml"),
            "name = \"Nord\"\n[ui]\nbg = \"black\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("broken.toml"),
            "name = \"B\"\n[ui]\nbg = \"#nope\"\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("notes.txt"), "ignored").unwrap();
        let reg = ThemeRegistry::load(Some(dir.path()));
        assert_eq!(
            reg.find("nord").unwrap().style(Slot::UiBg).color,
            Some(Color::Ansi(0))
        );
        assert_eq!(reg.warnings.len(), 1);
        assert!(reg.warnings[0].starts_with("broken.toml"));
        let (t, warn) = reg.resolve("does-not-exist");
        assert_eq!(t.name, NATIVE_THEME);
        assert!(warn.is_some());
        assert_eq!(reg.find("gruvbox-dark").unwrap().name, "Gruvbox Dark");
    }

    #[test]
    fn registry_ignores_manifest_and_dotfiles() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.toml"), "version = 1\n").unwrap();
        std::fs::write(dir.path().join("index.json"), r#"{"themes":[]}"#).unwrap();
        std::fs::write(dir.path().join(".private.toml"), "not = valid [toml").unwrap();

        let reg = ThemeRegistry::load(Some(dir.path()));

        assert!(reg.warnings.is_empty(), "{:?}", reg.warnings);
        assert_eq!(reg.themes.len(), BUILTIN_SOURCES.len());
    }
}
