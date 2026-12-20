// SPDX-License-Identifier: Apache-2.0
//! Repository consistency checks:
//! * every community theme in `themes/` is valid, warning-free, listed in
//!   `themes/index.toml`, and downloadable by name;
//! * generated files (`website/assets/themes.json`, the table in
//!   `docs/KEYBINDINGS.md`) match the code.
//!
//! Regenerate the generated files with `LOWLVL_BLESS=1 cargo test -p lowlvl-core --test registry`.
//! Skipped when the crate is built outside the repository (e.g. from crates.io).

use lowlvl_core::keymap::{Action, default_bindings_for};
use lowlvl_core::paths::{is_safe_theme_filename, slugify};
use lowlvl_core::theme::{Color, MAX_THEME_BYTES, Slot, Theme, ThemeRegistry};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn repo() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.join("themes/index.toml").is_file().then_some(root)
}

fn bless() -> bool {
    std::env::var_os("LOWLVL_BLESS").is_some()
}

/// Compare `actual` with the file (or rewrite it when blessing).
fn check_generated(path: &Path, actual: &str) {
    if bless() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, actual).unwrap();
        return;
    }
    let current = std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        current == actual,
        "{} is out of date: run `LOWLVL_BLESS=1 cargo test -p lowlvl-core --test registry`",
        path.display()
    );
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    theme: Vec<Entry>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    file: String,
    name: String,
    author: String,
    description: String,
}

fn community_themes(root: &Path) -> Vec<(String, Theme)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("themes"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|e| e == "toml") && p.file_name().unwrap() != "index.toml"
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let file = p.file_name().unwrap().to_str().unwrap().to_string();
            let src = std::fs::read_to_string(&p).unwrap();
            assert!(src.len() <= MAX_THEME_BYTES, "{file}: larger than 64 KiB");
            let (theme, warnings) =
                Theme::from_toml(&src).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(warnings.is_empty(), "{file}: {warnings:?}");
            (file, theme)
        })
        .collect()
}

#[test]
fn community_themes_are_valid_and_indexed() {
    let Some(root) = repo() else { return };
    let themes = community_themes(&root);
    assert!(!themes.is_empty());
    let builtin: BTreeSet<String> = ThemeRegistry::builtin()
        .themes()
        .iter()
        .map(|t| t.name.to_ascii_lowercase())
        .collect();
    let index: Index =
        toml::from_str(&std::fs::read_to_string(root.join("themes/index.toml")).unwrap()).unwrap();
    let listed: Vec<&str> = index.theme.iter().map(|e| e.file.as_str()).collect();
    let mut sorted = listed.clone();
    sorted.sort_unstable();
    assert_eq!(listed, sorted, "index.toml must be sorted by file");

    for (file, theme) in &themes {
        assert!(is_safe_theme_filename(file), "{file}: unsafe file name");
        // The in-app downloader turns a typed name into `<slug>.toml`.
        assert_eq!(
            *file,
            format!("{}.toml", slugify(&theme.name)),
            "{file}: file name must be the slugified theme name"
        );
        assert!(
            !builtin.contains(&theme.name.to_ascii_lowercase()),
            "{file}: '{}' clashes with a built-in theme",
            theme.name
        );
        let entry = index
            .theme
            .iter()
            .find(|e| e.file == *file)
            .unwrap_or_else(|| panic!("{file} is not listed in themes/index.toml"));
        assert_eq!(entry.name, theme.name, "{file}: index name differs");
        assert!(!entry.author.trim().is_empty() && !entry.description.trim().is_empty());
    }
    for e in &index.theme {
        assert!(
            themes.iter().any(|(f, _)| *f == e.file),
            "index.toml lists missing file {}",
            e.file
        );
    }
}

/// Web form of a color: `#rrggbb`, `ansi:N` (resolved by the site's terminal
/// palette, like Terminal Native in a real terminal) or `reset`.
fn web_color(c: Color) -> String {
    match c {
        Color::Reset => "reset".into(),
        Color::Ansi(i) => format!("ansi:{i}"),
        other => {
            let (r, g, b) = other.rgb().expect("indexed and rgb colors have RGB values");
            format!("#{r:02x}{g:02x}{b:02x}")
        }
    }
}

fn theme_json(t: &Theme, source: &str) -> serde_json::Value {
    let mut slots = serde_json::Map::new();
    for &slot in Slot::ALL {
        let s = t.style(slot);
        let mut v = serde_json::Map::new();
        if let Some(c) = s.color {
            v.insert("c".into(), web_color(c).into());
        }
        if let Some(c) = s.bg {
            v.insert("bg".into(), web_color(c).into());
        }
        for (flag, on) in [
            ("b", s.bold),
            ("i", s.italic),
            ("u", s.underline),
            ("r", s.reverse),
        ] {
            if on {
                v.insert(flag.into(), true.into());
            }
        }
        slots.insert(slot.key().into(), v.into());
    }
    serde_json::json!({
        "name": t.name,
        "source": source,
        "min_colors": t.min_colors.label(),
        "slots": slots,
        "series": t.series().iter().map(|c| web_color(*c)).collect::<Vec<_>>(),
    })
}

#[test]
fn website_theme_data_is_current() {
    let Some(root) = repo() else { return };
    let mut all: Vec<serde_json::Value> = ThemeRegistry::builtin()
        .themes()
        .iter()
        .map(|t| theme_json(t, "built-in"))
        .collect();
    all.extend(
        community_themes(&root)
            .iter()
            .map(|(_, t)| theme_json(t, "community")),
    );
    let mut text = serde_json::to_string_pretty(&all).unwrap();
    text.push('\n');
    check_generated(&root.join("website/assets/themes.json"), &text);
}

const BEGIN: &str = "<!-- BEGIN GENERATED: keymap -->";
const END: &str = "<!-- END GENERATED: keymap -->";

fn group(id: &str) -> &'static str {
    match id.split('.').next().unwrap_or("") {
        "window" | "palette" => "Windows & navigation",
        "file" | "app" => "File",
        "edit" => "Editor",
        "build" => "Build, upload & debug",
        "tools" => "Tools",
        "diag" => "Problems",
        _ => "Help",
    }
}

fn keymap_table() -> String {
    // the cheat sheet documents the Windows/Linux table; macOS adds Cmd chords
    let bindings = default_bindings_for(false);
    let chords_of = |a: Action| -> String {
        bindings
            .iter()
            .find(|(b, _)| *b == a)
            .map(|(_, c)| {
                c.iter()
                    .map(|k| format!("`{}`", k.label(false)))
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .unwrap_or_default()
    };
    let mut out = String::new();
    for g in [
        "Windows & navigation",
        "File",
        "Editor",
        "Build, upload & debug",
        "Tools",
        "Problems",
        "Help",
    ] {
        let _ = writeln!(
            out,
            "\n### {g}\n\n| Action | Keys | Config id |\n|---|---|---|"
        );
        for a in Action::all().into_iter().filter(|a| group(&a.id()) == g) {
            let keys = chords_of(a);
            let keys = if keys.is_empty() {
                "palette (`F1`)".to_string()
            } else {
                keys
            };
            let _ = writeln!(out, "| {} | {keys} | `{}` |", a.title(), a.id());
        }
    }
    out
}

#[test]
fn keybinding_cheatsheet_is_current() {
    let Some(root) = repo() else { return };
    let path = root.join("docs/KEYBINDINGS.md");
    let doc = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let (Some(b), Some(e)) = (doc.find(BEGIN), doc.find(END)) else {
        panic!("docs/KEYBINDINGS.md lacks the {BEGIN} / {END} markers");
    };
    let rebuilt = format!("{}{BEGIN}\n{}\n{}", &doc[..b], keymap_table(), &doc[e..]);
    check_generated(&path, &rebuilt);
}
