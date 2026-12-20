// SPDX-License-Identifier: Apache-2.0
//! Boards Manager and Library Manager windows (backed by arduino-cli).

use crate::editor::view::clip;
use crate::style::Palette;
use crate::widgets::LineInput;
use lowlvl_core::theme::Slot;
use lowlvl_engine::arduino_cli::{BOARD_PRESETS, InstalledPlatform, LibraryInfo};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerKind {
    Boards,
    Libraries,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemAction {
    InstallPreset(usize),
    InstallPlatform(String),
    InstallLibrary(String),
    Github(String),
    Remove(String),
    Index(String, String),
    None,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub label: String,
    pub detail: String,
    pub installed: Option<String>,
    pub action: ItemAction,
}

pub struct ManagerView {
    pub kind: ManagerKind,
    pub catalog: Vec<Platform>,
    pub boards: Vec<lowlvl_engine::arduino_cli::BoardMatch>,
    pub ports: Vec<String>,
    pub port: usize,
    pub all_ports: bool,
    pub source: usize,
    pub details: bool,
    pub offset: usize,
    pub searching: bool,
    pub typing: bool,
    pub form: Option<usize>,
    pub fields: [LineInput; 8],
    pub home: std::path::PathBuf,
    pub query: LineInput,
    pub last_query: String,
    pub items: Vec<Item>,
    pub sel: usize,
    pub busy: bool,
    pub message: String,
    pub installed_platforms: Vec<InstalledPlatform>,
    pub installed_libs: Vec<LibraryInfo>,
}

impl ManagerView {
    pub fn new(kind: ManagerKind) -> Self {
        let mut m = Self {
            kind,
            catalog: vec![],
            boards: vec![],
            ports: vec![],
            port: 0,
            all_ports: false,
            source: 0,
            details: false,
            offset: 0,
            searching: false,
            typing: false,
            form: None,
            fields: Default::default(),
            home: Default::default(),
            query: LineInput::default(),
            last_query: String::new(),
            items: Vec::new(),
            sel: 0,
            busy: true,
            message: "loading…".into(),
            installed_platforms: Vec::new(),
            installed_libs: Vec::new(),
        };
        m.refresh();
        m
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            ManagerKind::Boards => "Boards Manager",
            ManagerKind::Libraries => "Library Manager",
        }
    }

    /// Default listing: presets + installed platforms, or installed libraries.
    pub fn show_installed(&mut self) {
        self.items.clear();
        match self.kind {
            ManagerKind::Boards => {
                for (i, p) in BOARD_PRESETS.iter().enumerate() {
                    let inst = self
                        .installed_platforms
                        .iter()
                        .find(|x| x.id == p.platform)
                        .map(|x| x.installed.clone());
                    self.items.push(Item {
                        label: format!("★ {}", p.label),
                        detail: p.platform.to_string(),
                        installed: inst,
                        action: ItemAction::InstallPreset(i),
                    });
                }
                for p in &self.catalog {
                    if !BOARD_PRESETS.iter().any(|x| x.platform == p.id)
                        && !self.installed_platforms.iter().any(|x| x.id == p.id)
                    {
                        self.items.push(Item {
                            label: format!("{}  {}", p.name, p.version),
                            detail: p.id.clone(),
                            installed: None,
                            action: ItemAction::InstallPlatform(p.id.clone()),
                        });
                    }
                }
                for b in &self.boards {
                    let Some((id, _)) = b.fqbn.rsplit_once(':') else {
                        continue;
                    };
                    if !self.items.iter().any(|i| i.detail == id)
                        && !self.installed_platforms.iter().any(|i| i.id == id)
                    {
                        self.items.push(Item {
                            label: id.into(),
                            detail: id.into(),
                            installed: None,
                            action: ItemAction::InstallPlatform(id.into()),
                        });
                    }
                }
                for p in &self.installed_platforms {
                    if BOARD_PRESETS.iter().any(|x| x.platform == p.id) {
                        continue;
                    }
                    self.items.push(Item {
                        label: p.name.clone(),
                        detail: p.id.clone(),
                        installed: Some(p.installed.clone()),
                        action: ItemAction::InstallPlatform(p.id.clone()),
                    });
                }
            }
            ManagerKind::Libraries => {
                for l in &self.installed_libs {
                    self.items.push(Item {
                        label: l.name.clone(),
                        detail: l.sentence.clone(),
                        installed: Some(l.version.clone()),
                        action: ItemAction::None,
                    });
                }
            }
        }
        if self.kind == ManagerKind::Libraries {
            if let Ok(entries) = std::fs::read_dir(self.home.join("libraries")) {
                for entry in entries.flatten().take(128) {
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if REPOS
                        .iter()
                        .any(|(repo, _, _)| repo.split('/').next_back() == Some(name.as_str()))
                        || path.is_symlink()
                    {
                        continue;
                    }
                    let file = path.join(".git/config");
                    if file.metadata().is_ok_and(|m| m.len() < 65536)
                        && let Ok(config) = std::fs::read_to_string(file)
                        && let Some(url) =
                            config.lines().find_map(|l| l.trim().strip_prefix("url = "))
                        && github(url).ok() == Some(name.as_str())
                    {
                        self.items.push(Item {
                            label: name.clone(),
                            installed: Some("local".into()),
                            detail: format!("{url}\n#include <{name}.h>"),
                            action: ItemAction::Github(url.into()),
                        });
                    }
                }
            }
            for &(repo, header, desc) in REPOS {
                let name = repo.split('/').next_back().unwrap_or(repo);
                let installed = self
                    .home
                    .join("libraries")
                    .join(name)
                    .is_dir()
                    .then(|| "local".to_owned());
                self.items.push(Item {
                    label: name.into(),
                    detail: format!("https://github.com/{repo}\n{desc}\n#include <{header}>"),
                    installed,
                    action: ItemAction::Github(format!("https://github.com/{repo}")),
                });
            }
        }
        if self.kind == ManagerKind::Boards && !self.searching && self.query.text.is_empty() {
            self.items.retain(|i| i.installed.is_some());
        }
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
    }

    pub fn set_platform_results(&mut self, list: Vec<InstalledPlatform>) {
        if !self.searching {
            return;
        }
        self.items = list
            .into_iter()
            .map(|p| {
                let inst = self
                    .installed_platforms
                    .iter()
                    .find(|x| x.id == p.id)
                    .map(|x| x.installed.clone());
                Item {
                    label: format!("{}  {}", p.name, p.latest),
                    detail: p.id.clone(),
                    installed: inst,
                    action: ItemAction::InstallPlatform(p.id),
                }
            })
            .collect();
        self.sel = 0;
    }

    pub fn set_library_results(&mut self, list: Vec<LibraryInfo>) {
        self.show_installed();
        self.items.extend(list.into_iter().take(100).map(|l| {
            let inst = self
                .installed_libs
                .iter()
                .find(|x| x.name == l.name)
                .map(|x| x.version.clone());
            Item {
                label: format!("{}  {}", l.name, l.version),
                detail: l.sentence,
                installed: inst,
                action: ItemAction::InstallLibrary(if l.version.is_empty() {
                    l.name
                } else {
                    format!("{}@{}", l.name, l.version)
                }),
            }
        }));
        self.filter();
        self.sel = 0;
    }

    pub fn selected(&self) -> Option<&Item> {
        self.items.get(self.sel)
    }

    pub fn archive_clone(&mut self, url: &str) -> Result<(), String> {
        let name = github(url)?;
        let src = self.home.join("libraries").join(name);
        if src.is_symlink() || !src.join(".git").is_dir() {
            return Err("Only local Git clones can be archived".into());
        }
        let dir = self.home.join("removed-libraries");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(format!("{}-{}", name, lowlvl_engine::updater::now_secs()));
        if dest.exists() {
            return Err("Archive already exists".into());
        }
        std::fs::rename(src, &dest).map_err(|e| e.to_string())?;
        self.refresh();
        self.message = format!("Removed. Backup: {}", dest.display());
        Ok(())
    }
    pub fn filter(&mut self) {
        let q = self.query.text.to_lowercase();
        let compact = crate::identity::flat(&q);
        self.items.retain(|i| {
            let github = matches!(i.action, ItemAction::Github(_));
            let source = match self.source {
                1 => i.installed.is_some(),
                2 => !github,
                3 => github,
                _ => true,
            };
            source
                && (q.is_empty()
                    || crate::identity::XIAO.iter().any(|(n, f)| {
                        f.starts_with(&format!("{}:", i.detail))
                            && !compact.is_empty()
                            && crate::identity::flat(n).contains(&compact)
                    })
                    || i.label.to_lowercase().contains(&q)
                    || i.detail.to_lowercase().contains(&q)
                    || self.catalog.iter().any(|p| {
                        p.id == i.detail
                            && p.boards.iter().any(|b| b.name.to_lowercase().contains(&q))
                    })
                    || self.boards.iter().any(|b| {
                        b.fqbn.starts_with(&format!("{}:", i.detail))
                            && b.name.to_lowercase().contains(&q)
                    }))
        });
        self.sel = 0;
        self.offset = 0;
    }
    pub fn exit_search(&mut self) {
        self.typing = false;
        self.searching = false;
        self.query = LineInput::default();
        self.last_query.clear();
        self.catalog = Vec::new();
        self.details = false;
        self.items = Vec::new();
        self.refresh();
    }
    pub fn refresh(&mut self) {
        self.show_installed();
        self.filter();
    }
    pub fn included(&self) -> Vec<&lowlvl_engine::arduino_cli::BoardMatch> {
        let Some(i) = self.selected() else {
            return Vec::new();
        };
        let prefix = format!("{}:", i.detail);
        self.boards
            .iter()
            .filter(|b| b.fqbn.starts_with(&prefix))
            .collect()
    }
    pub fn begin_import(&mut self) {
        self.form = Some(0);
        self.typing = false;
        self.fields = Default::default();
        self.fields[1].set(&self.query.text);
        self.fields[7].set("115200");
    }
    pub fn input(&mut self) -> &mut LineInput {
        if let Some(n) = self.form {
            &mut self.fields[n]
        } else {
            &mut self.query
        }
    }
    pub fn render(
        &mut self,
        f: &mut Frame,
        area: Rect,
        pal: &Palette,
        _focused: bool,
        spinner: &str,
    ) {
        use ratatui::{
            layout::{Constraint, Layout},
            widgets::{Block, Wrap},
        };
        let lib = self.kind == ManagerKind::Libraries;
        let [top, body, foot] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Fill(1),
            Constraint::Length(2),
        ])
        .areas(area);
        let [left, right] =
            Layout::horizontal([Constraint::Percentage(43), Constraint::Fill(1)]).areas(body);
        let add = if lib {
            "[+ Add GitHub Repo URL]"
        } else {
            "[+ Import Custom Board]"
        };
        let filter = if lib {
            format!(
                "[F] Source  {}",
                ["All", "Installed", "Arduino Index", "GitHub"][self.source]
            )
        } else {
            format!(
                "[P] {}   [T] Show all ports [{}]",
                self.ports.get(self.port).map_or("auto", String::as_str),
                if self.all_ports { "x" } else { " " }
            )
        };
        f.render_widget(
            Paragraph::new(format!(
                " {}    [/] Search  {}\n {add}    {filter}",
                self.title(),
                if !lib && !self.searching {
                    "& install more boards"
                } else {
                    self.query.text.as_str()
                }
            ))
            .style(pal.fg(Slot::UiAccent)),
            top,
        );
        let installed = format!(" Installed Platforms ({}) ", self.installed_platforms.len());
        let block = |title, active| {
            Block::bordered()
                .title(title)
                .border_style(pal.border(active))
                .style(pal.base())
        };
        let visible = left.height.saturating_sub(2) as usize / 2;
        let first = (self.sel + 1).saturating_sub(visible);
        let mut rows = Vec::new();
        for (n, i) in self.items.iter().enumerate().skip(first).take(visible) {
            let st = if n == self.sel {
                pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiFg))
            } else {
                pal.base()
            };
            rows.push(Line::styled(
                format!(
                    " {} {}",
                    if n == self.sel { "›" } else { " " },
                    clip(&i.label, left.width.saturating_sub(5) as usize)
                ),
                st,
            ));
            let badge = if matches!(i.action, ItemAction::Github(_)) {
                "GITHUB"
            } else {
                "ARDUINO"
            };
            rows.push(Line::styled(
                format!(
                    "   [{badge}] {}",
                    i.installed
                        .as_ref()
                        .map_or("[AVAILABLE]".to_owned(), |v| format!("[INSTALLED] {v}"))
                ),
                pal.fg(Slot::UiMuted),
            ));
        }
        f.render_widget(
            Paragraph::new(rows).block(block(
                if lib {
                    " Libraries "
                } else {
                    if self.searching {
                        " Board Packages & Platforms "
                    } else {
                        installed.as_str()
                    }
                },
                !self.details,
            )),
            left,
        );
        let mut lines = Vec::new();
        let mut title = if lib {
            " Library Details "
        } else {
            " Package Details & Included Boards "
        };
        if let Some(n) = self.form {
            title = if lib {
                " Add GitHub Repo URL "
            } else {
                " Import Custom Board / Package "
            };
            for (j, field) in [
                "URL or file",
                "Board Name",
                "Brand",
                "FQBN",
                "Architecture/MCU",
                "USB VID:PID",
                "Upload Protocol",
                "Default Baud",
            ]
            .iter()
            .take(if lib { 1 } else { 8 })
            .enumerate()
            {
                lines.push(Line::styled(
                    format!(
                        " {} {field}  {}",
                        if n == j { "›" } else { " " },
                        self.fields[j].text
                    ),
                    if n == j {
                        pal.fg(Slot::UiAccent)
                    } else {
                        pal.base()
                    },
                ));
            }
            lines.push(Line::from(if lib {
                " [Enter] Install   [Esc] Cancel"
            } else {
                " [Enter] Import URL / boards.txt / platformio.ini or save metadata   [Esc] Cancel"
            }));
        } else if let Some(i) = self.selected() {
            lines.push(Line::styled(
                format!(" {}", i.label),
                pal.fg(Slot::UiAccent),
            ));
            lines.push(Line::from(format!(" {}", i.detail)));
            if lib {
                let name = i.label.split("  ").next().unwrap_or("");
                if !i.detail.contains("#include") {
                    lines.push(Line::from(format!(
                        " #include <{}.h>",
                        name.replace(' ', "_")
                    )));
                }
                if let ItemAction::Github(url) = &i.action {
                    lines.push(Line::from(format!(
                        " Author  {}   Version  default branch",
                        url.split('/').nth(3).unwrap_or("")
                    )));
                }
                lines.push(Line::from(" [A] Insert #include into active file"));
            } else {
                let names = self.names();
                let version = self
                    .catalog
                    .iter()
                    .find(|p| p.id == i.detail)
                    .map_or("", |p| p.version.as_str());
                lines.push(Line::from(format!(
                    " {version} · {} boards   [S] Select Board & Port",
                    names.len()
                )));
                for (j, b) in names
                    .iter()
                    .enumerate()
                    .skip(self.offset)
                    .take(right.height as usize)
                {
                    lines.push(Line::styled(
                        format!(" {} {b}", if j == self.offset { "›" } else { " " }),
                        if j == self.offset {
                            pal.fg(Slot::UiAccent2)
                        } else {
                            pal.base()
                        },
                    ));
                }
            }
        } else {
            lines.push(Line::from(format!(
                " No local match. Enter searches the index.\n {add}"
            )));
        }
        f.render_widget(
            Paragraph::new(lines)
                .scroll((
                    if lib && self.form.is_none() {
                        self.offset as u16
                    } else {
                        0
                    },
                    0,
                ))
                .wrap(Wrap { trim: false })
                .block(block(title, self.details || self.form.is_some())),
            right,
        );
        let status = if self.busy { spinner } else { "" };
        if self.typing && self.form.is_none() {
            let cursor = self.title().len() + 17 + self.query.cursor_col();
            if cursor < top.width as usize {
                f.set_cursor_position((top.x + cursor as u16, top.y));
            }
        }
        f.render_widget(
            Paragraph::new(format!(
                " [I / Enter] Install / Upgrade   [D] Remove   {}    [Esc] Back\n {status} {}",
                if lib {
                    "[A] Insert #include"
                } else {
                    "[S] Select Board & Port"
                },
                self.message
            ))
            .style(pal.fg(Slot::UiFg)),
            foot,
        );
    }
}
pub const REPOS: &[(&str, &str, &str)] = &[
    ("FastLED/FastLED", "FastLED.h", "Addressable LEDs"),
    (
        "bblanchon/ArduinoJson",
        "ArduinoJson.h",
        "JSON for microcontrollers",
    ),
    ("knolleary/PubSubClient", "PubSubClient.h", "MQTT client"),
    (
        "adafruit/Adafruit_NeoPixel",
        "Adafruit_NeoPixel.h",
        "NeoPixel LED strips",
    ),
    ("lvgl/lvgl", "lvgl.h", "Embedded graphics"),
    ("Bodmer/TFT_eSPI", "TFT_eSPI.h", "TFT display driver"),
    ("jgromes/RadioLib", "RadioLib.h", "Wireless transceivers"),
    (
        "ESP32Async/AsyncTCP",
        "AsyncTCP.h",
        "Asynchronous ESP32 TCP",
    ),
];

pub fn github(s: &str) -> Result<&str, String> {
    let bad = || "Use https://github.com/owner/repository".to_owned();
    let (owner, name) = s
        .strip_prefix("https://github.com/")
        .and_then(|v| v.split_once('/'))
        .ok_or_else(bad)?;
    for part in [owner, name] {
        if part.len() > 100
            || !part.starts_with(|c: char| c.is_ascii_alphanumeric())
            || part.ends_with('.')
            || part.contains("..")
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return Err(bad());
        }
    }
    Ok(name)
}
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Custom {
    pub name: String,
    pub brand: String,
    pub fqbn: String,
    pub architecture: String,
    pub usb: String,
    pub protocol: String,
    pub baud: u32,
}
impl ManagerView {
    pub fn submit(&mut self) -> Result<Option<ItemAction>, String> {
        let v = self.fields.each_ref().map(|i| i.text.trim().to_owned());
        let [source, name, brand, fqbn, architecture, usb, protocol, baud] = v;
        if self.kind == ManagerKind::Libraries {
            github(&source)?;
            return Ok(Some(ItemAction::Github(source)));
        }
        if source.starts_with("https://") {
            let url = reqwest::Url::parse(&source).map_err(|e| e.to_string())?;
            if !url.path().ends_with(".json")
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err("Expected HTTPS package index JSON URL".into());
            }
            return Ok(Some(ItemAction::Index(
                source,
                fqbn.split(':').take(2).collect::<Vec<_>>().join(":"),
            )));
        }
        if !source.is_empty() {
            let path = std::path::Path::new(&source);
            let ini = path.ends_with("platformio.ini");
            if !(ini || path.ends_with("boards.txt"))
                || !path.is_file()
                || path.metadata().map_err(|e| e.to_string())?.len() > 2_000_000
            {
                return Err("Choose boards.txt or platformio.ini up to 2 MB".into());
            }
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let pairs: Vec<_> = text
                .lines()
                .filter_map(|s| s.split_once('='))
                .map(|(k, v)| (k.trim(), v.trim()))
                .collect();
            let prefix = if ini {
                String::new()
            } else {
                pairs
                    .iter()
                    .find(|(k, _)| k.ends_with(".name"))
                    .map(|(k, _)| k.trim_end_matches("name").to_owned())
                    .ok_or("Missing board name")?
            };
            for (i, key) in [
                (1, "name"),
                (4, "build.mcu"),
                (6, "upload.protocol"),
                (7, "upload.speed"),
                (1, "board"),
                (4, "platform"),
                (6, "upload_protocol"),
                (7, "monitor_speed"),
            ] {
                if let Some((_, value)) = pairs.iter().find(|(k, _)| *k == format!("{prefix}{key}"))
                {
                    self.fields[i].set(*value);
                }
            }
            self.fields[0].set("");
            self.form = Some(3);
            self.message =
                "Review imported metadata and supply the Arduino FQBN before saving".into();
            return Ok(None);
        }
        if name.is_empty() || !lowlvl_core::manifest::is_valid_fqbn(&fqbn) {
            return Err("Provide board name and vendor:architecture:board".into());
        }
        let board = Custom {
            name,
            brand,
            fqbn,
            architecture,
            usb,
            protocol,
            baud: baud
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("Invalid baud rate")?,
        };
        let dir = self.home.join("custom-boards");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}.toml", lowlvl_core::paths::slugify(&board.name)));
        std::fs::write(&path, toml::to_string(&board).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        self.load_custom();
        self.form = None;
        self.query.set("");
        self.refresh();
        self.message = format!("Saved {}", path.display());
        Ok(None)
    }
    pub fn load_custom(&mut self) {
        if let Ok(entries) = std::fs::read_dir(self.home.join("custom-boards")) {
            for e in entries.flatten().take(256) {
                if e.path().extension().is_some_and(|x| x == "toml")
                    && e.metadata().is_ok_and(|m| m.is_file() && m.len() < 65536)
                    && let Ok(text) = std::fs::read_to_string(e.path())
                    && let Ok(b) = toml::from_str::<Custom>(&text)
                {
                    self.boards.retain(|v| v.fqbn != b.fqbn);
                    self.boards.push(lowlvl_engine::arduino_cli::BoardMatch {
                        name: b.name,
                        fqbn: b.fqbn,
                    });
                }
            }
        }
    }
}
#[test]
fn repository_and_metadata() {
    assert!(github("https://github.com/adafruit/Adafruit_NeoPixel").is_ok());
    for bad in [
        "https://github.com/a/../b",
        "https://github.com/a/b;id",
        "http://github.com/a/b",
        "https://github.com/a/-b",
        "https://github.com/a/b?q=3",
    ] {
        assert!(github(bad).is_err());
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("package_test_index.json"),r#"{"packages":[{"name":"foo","platforms":[{"architecture":"arm","name":"Arm","version":"2","boards":[{"name":"lab"}]},{"architecture":"arm","name":"Arm","version":"1"}]}]}"#).unwrap();
    let releases = catalog(d.path());
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].boards[0].name, "lab");
    let mut m = ManagerView::new(ManagerKind::Boards);
    m.home = d.path().to_owned();
    m.begin_import();
    m.fields[1].set("Local");
    m.fields[3].set("test:arm:local");
    m.submit().unwrap();
    m.boards.clear();
    m.load_custom();
    assert_eq!(m.boards[0].fqbn, "test:arm:local");
}

impl ManagerView {
    pub fn names(&self) -> Vec<&str> {
        let installed = self.included();
        if !installed.is_empty() {
            return installed.iter().map(|b| b.name.as_str()).collect();
        }
        self.selected()
            .and_then(|i| self.catalog.iter().find(|p| p.id == i.detail))
            .map_or_else(Vec::new, |p| {
                p.boards.iter().map(|b| b.name.as_str()).collect()
            })
    }
}
#[derive(serde::Deserialize)]
pub struct CatalogBoard {
    pub name: String,
}
#[derive(serde::Deserialize)]
pub struct Platform {
    #[serde(skip)]
    pub id: String,
    name: String,
    architecture: String,
    version: String,
    #[serde(default)]
    boards: Vec<CatalogBoard>,
}
#[derive(serde::Deserialize)]
struct Index {
    packages: Vec<Vendor>,
}
#[derive(serde::Deserialize)]
struct Vendor {
    name: String,
    #[serde(default, deserialize_with = "latest")]
    platforms: Vec<Platform>,
}
// Arduino indexes order releases newest first. Discard older releases before reading the next.
fn latest<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Platform>, D::Error> {
    struct Reader;
    impl<'de> serde::de::Visitor<'de> for Reader {
        type Value = Vec<Platform>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("platform releases")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut out = Vec::<Platform>::new();
            while let Some(p) = seq.next_element::<Platform>()? {
                if out.len() < 256 && !out.iter().any(|v| v.architecture == p.architecture) {
                    out.push(p);
                }
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Reader)
}
pub fn catalog(dir: &std::path::Path) -> Vec<Platform> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if !s.starts_with("package_") || !s.ends_with("index.json") {
            continue;
        }
        if let Ok(f) = std::fs::File::open(entry.path())
            && let Ok(index) = serde_json::from_reader::<_, Index>(std::io::BufReader::new(f))
        {
            for vendor in index.packages {
                for mut p in vendor.platforms {
                    p.id = format!("{}:{}", vendor.name, p.architecture);
                    out.push(p);
                    if out.len() == 512 {
                        return out;
                    }
                }
            }
        }
    }
    out
}
#[test]
fn installed_first() {
    let mut m = ManagerView::new(ManagerKind::Boards);
    m.installed_platforms.push(InstalledPlatform {
        id: "arduino:avr".into(),
        name: "AVR".into(),
        installed: "1".into(),
        latest: "1".into(),
    });
    m.refresh();
    assert_eq!(m.items.len(), 1);
    assert!(m.items[0].installed.is_some());
    m.searching = true;
    m.refresh();
    assert!(!m.items.is_empty());
    m.query.set("XIAO-ESP32-C6");
    m.refresh();
    assert_eq!(m.items[0].detail, "esp32:esp32");
    m.exit_search();
    assert_eq!(m.items.len(), 1);
    assert_eq!(m.catalog.capacity(), 0);
}
