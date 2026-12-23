// SPDX-License-Identifier: Apache-2.0
//! Simulator palettes (the lowlvl-cli themes plus Fritzing Classic Light)
//! and the persistent `sim.toml` settings.

use crate::gfx::Rgb;
use lowlvl_core::theme::{NATIVE_THEME, Slot, Theme, ThemeRegistry};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FRITZING_LIGHT: &str = "Fritzing Classic Light";
pub const DEFAULT_THEME: &str = "Lowlvl Dark";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Rgb,
    pub panel: Rgb,
    pub elev: Rgb,
    pub fg: Rgb,
    pub muted: Rgb,
    pub border: Rgb,
    pub accent: Rgb,
    pub accent2: Rgb,
    pub ok: Rgb,
    pub error: Rgb,
    pub warn: Rgb,
    pub selection: Rgb,
    pub canvas: Rgb,
    pub grid: Rgb,
    pub series: [Rgb; 4],
    pub light: bool,
}

/// A theme as it was asked for, and the one that is really drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTheme {
    /// File-name style id: `tokyo-night`.
    pub requested_id: String,
    pub active_id: String,
    /// What to call the theme on screen.
    pub active_name: String,
    pub palette: Palette,
    /// The requested theme is not installed; the default took its place.
    pub is_fallback: bool,
}

fn theme_id(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "-")
}

/// Find a theme by name. A missing one falls back to [`DEFAULT_THEME`], and
/// the result says so.
pub fn resolve(name: &str, themes: &ThemeRegistry) -> ResolvedTheme {
    let found = if name == FRITZING_LIGHT {
        Some(FRITZING_LIGHT.to_string())
    } else {
        themes
            .find(name)
            .filter(|t| t.name != NATIVE_THEME)
            .map(|t| t.name.clone())
    };
    let is_fallback = found.is_none();
    let active_name = found.unwrap_or_else(|| DEFAULT_THEME.into());
    ResolvedTheme {
        requested_id: theme_id(name),
        active_id: theme_id(&active_name),
        palette: Palette::named(&active_name, themes),
        active_name,
        is_fallback,
    }
}

/// Community themes lowlvl-cli can download that are not in `themes`.
pub fn not_installed(themes: &ThemeRegistry) -> Vec<String> {
    #[derive(Deserialize)]
    struct Index {
        theme: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        name: String,
    }
    toml::from_str::<Index>(include_str!("../../../themes/index.toml"))
        .map(|i| i.theme)
        .unwrap_or_default()
        .into_iter()
        .map(|e| e.name)
        .filter(|n| themes.find(n).is_none())
        .collect()
}

impl Palette {
    pub fn named(name: &str, themes: &ThemeRegistry) -> Palette {
        if name == FRITZING_LIGHT {
            return fritzing_light();
        }
        let base = themes
            .find(DEFAULT_THEME)
            .cloned()
            .unwrap_or_else(Theme::terminal_native);
        let theme = themes
            .find(name)
            .filter(|t| t.name != NATIVE_THEME)
            .cloned()
            .unwrap_or_else(|| base.clone());
        let c = |slot: Slot, fallback: u32| -> Rgb {
            theme
                .style(slot)
                .color
                .and_then(|c| c.rgb())
                .or_else(|| base.style(slot).color.and_then(|c| c.rgb()))
                .map(|(r, g, b)| Rgb(r, g, b))
                .unwrap_or(Rgb::hex(fallback))
        };
        let bg = c(Slot::UiBg, 0x0C0E14);
        let light = bg.luma() > 0.5;
        let series: Vec<Rgb> = theme
            .series()
            .iter()
            .filter_map(|c| c.rgb())
            .map(|(r, g, b)| Rgb(r, g, b))
            .collect();
        let s = |i: usize, f: u32| series.get(i).copied().unwrap_or(Rgb::hex(f));
        let canvas = c(Slot::UiBgAlt, 0x131620);
        // the two house themes use the workbench colours of the design
        let workbench = match theme.name.as_str() {
            "Lowlvl Dark" => Some(Rgb::hex(0x10151E)),
            "Tokyo Night" => Some(Rgb::hex(0x131622)),
            _ => None,
        };
        let canvas_c = workbench.unwrap_or(canvas.mix(bg, 0.5));
        Palette {
            bg,
            panel: c(Slot::UiBgAlt, 0x131620),
            elev: c(Slot::UiBgElev, 0x1A1E2C),
            fg: c(Slot::UiFg, 0xE2E8F0),
            muted: c(Slot::UiMuted, 0x7B88A1),
            border: c(Slot::UiBorder, 0x2A3142),
            accent: c(Slot::UiAccent, 0x38BDF8),
            accent2: c(Slot::UiAccent2, 0xF59E0B),
            ok: c(Slot::UiOk, 0x4ADE80),
            error: c(Slot::DiagError, 0xF87171),
            warn: c(Slot::DiagWarning, 0xFBBF24),
            selection: c(Slot::UiSelectionBg, 0x243954),
            canvas: canvas_c,
            grid: canvas_c.mix(c(Slot::UiFg, 0xE2E8F0), if light { 0.16 } else { 0.09 }),
            series: [
                s(0, 0xF87171),
                s(1, 0x9ECE6A),
                s(2, 0x5AA9FF),
                s(3, 0xFBBF24),
            ],
            light,
        }
    }
}

fn fritzing_light() -> Palette {
    Palette {
        bg: Rgb::hex(0xE9E9E9),
        panel: Rgb::hex(0xF4F4F4),
        elev: Rgb::hex(0xFFFFFF),
        fg: Rgb::hex(0x202124),
        muted: Rgb::hex(0x6B6F76),
        border: Rgb::hex(0xC4C7CC),
        accent: Rgb::hex(0x1A73C9),
        accent2: Rgb::hex(0xB45309),
        ok: Rgb::hex(0x188038),
        error: Rgb::hex(0xC5221F),
        warn: Rgb::hex(0xB06000),
        selection: Rgb::hex(0xCFE3FA),
        canvas: Rgb::hex(0xFFFFFF),
        grid: Rgb::hex(0xDCDFE4),
        series: [
            Rgb::hex(0xD93025),
            Rgb::hex(0x188038),
            Rgb::hex(0x1A73E8),
            Rgb::hex(0xE37400),
        ],
        light: true,
    }
}

/// Every theme name offered in the picker.
pub fn theme_names(themes: &ThemeRegistry) -> Vec<String> {
    let mut v: Vec<String> = themes
        .names()
        .into_iter()
        .filter(|n| *n != NATIVE_THEME)
        .map(String::from)
        .collect();
    v.push(FRITZING_LIGHT.into());
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Performance {
    /// HiDPI, anti-aliasing, shadows, up to 60 FPS.
    #[default]
    High,
    /// 1× buffer, no AA or shadows, 30 FPS cap, flat wires.
    Legacy,
}

impl Performance {
    /// Short label for the status-bar pill.
    pub fn pill(self) -> &'static str {
        match self {
            Performance::High => "High Quality",
            Performance::Legacy => "Legacy 1x",
        }
    }
    pub fn fps(self) -> u32 {
        match self {
            Performance::High | Performance::Legacy => 30,
        }
    }
}

/// `<config>/sim.toml`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub sync_theme: bool,
    pub performance: Performance,
    pub grid: bool,
    pub current_flow: bool,
    pub snap: bool,
    pub scope_dock: bool,
    /// 0.05" snapping instead of 0.1".
    pub fine: bool,
    /// Dock width in logical pixels, once the user drags it.
    pub dock_w: Option<f32>,
    /// Share of the dock the palette takes (the inspector gets the rest).
    pub palette_frac: f32,
    /// The right dock (parts and inspector) is shown.
    pub dock_open: bool,
    pub last_project: Option<PathBuf>,
    /// lowlvl-cli and lowlvl-desktop, where they are not found by themselves.
    pub cli_path: Option<PathBuf>,
    pub desktop_path: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: DEFAULT_THEME.into(),
            sync_theme: true,
            performance: Performance::High,
            grid: true,
            current_flow: false,
            snap: true,
            scope_dock: true,
            fine: false,
            dock_w: None,
            palette_frac: 0.65,
            dock_open: true,
            last_project: None,
            cli_path: None,
            desktop_path: None,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        let mut s: Settings = std::fs::read_to_string(path)
            .ok()
            .filter(|s| s.len() < 64 * 1024)
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default();
        // the file may have been edited by hand (TOML has `nan`)
        s.dock_w = s.dock_w.filter(|w| w.is_finite());
        s.palette_frac = if s.palette_frac.is_finite() {
            s.palette_frac.clamp(0.3, 0.85)
        } else {
            Settings::default().palette_frac
        };
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_a_palette() {
        let reg = ThemeRegistry::builtin();
        let names = theme_names(&reg);
        assert!(names.len() >= 14, "{names:?}");
        assert!(names.contains(&FRITZING_LIGHT.to_string()));
        assert!(!names.contains(&NATIVE_THEME.to_string()));
        let dark = Palette::named("Lowlvl Dark", &reg);
        assert!(!dark.light);
        assert_eq!(dark.bg, Rgb::hex(0x0C0E14));
        assert!(Palette::named("Solarized Light", &reg).light);
        assert!(Palette::named(FRITZING_LIGHT, &reg).light);
        // unknown names fall back to the default
        assert_eq!(Palette::named("nope", &reg), dark);
    }

    #[test]
    fn a_missing_theme_is_called_by_the_name_of_its_stand_in() {
        let reg = ThemeRegistry::builtin();
        for missing in ["Tokyo Night", "no such theme", NATIVE_THEME] {
            let t = resolve(missing, &reg);
            assert!(t.is_fallback, "{missing}");
            assert_eq!(t.active_name, "Lowlvl Dark");
            assert_eq!(t.active_id, "lowlvl-dark");
            assert_eq!(t.palette, Palette::named("Lowlvl Dark", &reg));
        }
        assert_eq!(resolve("Tokyo Night", &reg).requested_id, "tokyo-night");
        for name in theme_names(&reg) {
            let t = resolve(&name, &reg);
            assert!(!t.is_fallback && t.active_name == name, "{name}");
        }
        let missing = not_installed(&reg);
        assert!(missing.contains(&"Tokyo Night".to_string()), "{missing:?}");
        // the repository's themes folder has them all
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let all = ThemeRegistry::load(Some(&dir));
        assert_eq!(not_installed(&all), Vec::<String>::new());
        assert!(!resolve("Tokyo Night", &all).is_fallback);
    }

    #[test]
    fn badges_and_banners_read_in_every_theme() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let reg = ThemeRegistry::load(Some(&dir));
        for name in theme_names(&reg) {
            let p = resolve(&name, &reg).palette;
            for (what, text, bg) in [
                ("hover badge", p.fg.readable_on(p.elev), p.elev),
                ("schematic label", p.accent2.readable_on(p.canvas), p.canvas),
                ("link pill", p.warn.readable_on(p.elev), p.elev),
            ] {
                assert!(text.contrast(bg) >= 4.5, "{name}: {what}");
            }
        }
    }

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sim.toml");
        let s = Settings {
            theme: "Nord".into(),
            performance: Performance::Legacy,
            ..Default::default()
        };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        std::fs::write(&p, "dock_w = nan\npalette_frac = nan").unwrap();
        assert_eq!(Settings::load(&p), Settings::default());
        std::fs::write(&p, "palette_frac = 7.0").unwrap();
        assert_eq!(Settings::load(&p).palette_frac, 0.85);
        std::fs::write(&p, "garbage = [").unwrap();
        assert_eq!(Settings::load(&p), Settings::default());
    }
}
