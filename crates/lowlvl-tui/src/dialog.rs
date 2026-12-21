// SPDX-License-Identifier: Apache-2.0
use crate::{
    app::App,
    builtins::EXAMPLES,
    editor::{Editor, view},
    widgets::{LineInput, centered, popup_block},
    workspace::{Content, WindowKey},
};
use lowlvl_core::theme::Slot;
use lowlvl_engine::portable::{INDEXES, configure_indexes};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode as K, KeyEvent},
    layout::Rect,
    widgets::{Block, Paragraph},
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
#[derive(Default)]
struct Entry {
    group: String,
    name: String,
    file: Option<PathBuf>,
    index: Option<usize>,
}
impl Entry {
    fn code(&self) -> Result<String, String> {
        if let Some(i) = self.index {
            return Ok(EXAMPLES[i].3.into());
        }
        use std::io::Read;
        let mut text = String::new();
        fs::File::open(self.file.as_ref().ok_or("Select an example")?)
            .and_then(|f| f.take(131073).read_to_string(&mut text))
            .map_err(|e| e.to_string())?;
        if text.len() > 131072 {
            return Err("Example exceeds 128 KiB".into());
        }
        Ok(text)
    }
}
fn discover(path: &Path, group: &str, depth: usize, budget: &mut usize, out: &mut Vec<Entry>) {
    if depth == 0 || *budget == 0 || out.len() >= 512 {
        return;
    }
    for d in fs::read_dir(path).into_iter().flatten().flatten() {
        if *budget == 0 || out.len() >= 512 {
            break;
        }
        *budget -= 1;
        let Ok(t) = d.file_type() else { continue };
        let p = d.path();
        if t.is_dir() {
            discover(&p, group, depth - 1, budget, out)
        } else if t.is_file()
            && matches!(p.extension().and_then(|s| s.to_str()), Some("ino" | "cpp"))
            && p.components().any(|c| c.as_os_str() == "examples")
        {
            out.push(Entry {
                group: group.into(),
                name: d.file_name().to_string_lossy().into_owned(),
                file: Some(p),
                index: None,
            })
        }
    }
}
#[derive(Default)]
pub struct Dialog {
    examples: bool,
    urls: bool,
    root: PathBuf,
    input: LineInput,
    folder: Option<LineInput>,
    entries: Vec<Entry>,
    preview: Option<(usize, Editor)>,
    collapsed: BTreeSet<String>,
    sel: usize,
    first: usize,
    filter: bool,
    browsing: bool,
    rect: Rect,
    err: String,
    scroll: usize,
}
fn valid(name: &str) -> bool {
    !name.trim().is_empty()
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}
impl Dialog {
    pub fn paste(&mut self, s: &str) {
        self.folder.as_mut().unwrap_or(&mut self.input).insert_str(
            &s.chars()
                .filter(|c| !c.is_control())
                .take(2048)
                .collect::<String>(),
        );
        self.sel = usize::from(self.examples);
    }
    fn target(&self) -> Result<PathBuf, String> {
        let name = self.input.text.trim();
        if !valid(name) {
            return Err("Enter a program name without a path".into());
        }
        let mut path = self.root.join(name);
        if path.extension().is_none() {
            path.set_extension("ino");
        }
        if path.extension().is_some_and(|e| e == "ino") && path.file_stem() != self.root.file_name()
        {
            path = self
                .root
                .join(path.file_stem().unwrap())
                .join(path.file_name().unwrap())
        }
        if path.exists() {
            return Err("Name already exists. Choose another.".into());
        }
        Ok(path)
    }
    fn reload(&mut self) {
        self.sel = 0;
        self.browsing = false;
        self.first = 0;
        self.entries = if self.urls {
            match configure_indexes(&self.root, None) {
                Ok(mut urls) => {
                    if !urls.iter().any(|s| s == INDEXES[3]) {
                        urls.push(format!("[off] {}", INDEXES[3]))
                    }
                    urls.into_iter()
                        .map(|name| Entry {
                            name,
                            ..Default::default()
                        })
                        .collect()
                }
                Err(e) => {
                    self.err = e;
                    Vec::new()
                }
            }
        } else {
            let mut v = fs::read_dir(&self.root)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|d| d.file_type().is_ok_and(|t| t.is_dir()))
                .take(1024)
                .map(|d| Entry {
                    name: d.file_name().to_string_lossy().into_owned(),
                    file: Some(d.path()),
                    ..Default::default()
                })
                .collect::<Vec<_>>();
            v.sort_by(|a, b| a.name.cmp(&b.name));
            v.insert(
                0,
                Entry {
                    name: "..".into(),
                    file: self.root.parent().map(PathBuf::from),
                    ..Default::default()
                },
            );
            v.insert(
                1,
                Entry {
                    name: "[+ New Folder]".into(),
                    ..Default::default()
                },
            );
            v
        }
    }
    fn visible(&self) -> Vec<(String, Option<usize>)> {
        let mut rows = vec![];
        let mut last = "";
        let q = self.input.text.to_lowercase();
        for (i, e) in self.entries.iter().enumerate() {
            if self.examples {
                if !format!("{} {}", e.group, e.name)
                    .to_lowercase()
                    .contains(&q)
                {
                    continue;
                }
                let closed = self.collapsed.contains(&e.group) && q.is_empty();
                if last != e.group {
                    rows.push((
                        format!("{} {}", if closed { "▸" } else { "▾" }, e.group),
                        None,
                    ));
                    last = &e.group;
                }
                if closed {
                    continue;
                }
            }
            rows.push((format!("  {}", e.name), Some(i)))
        }
        rows
    }
    fn render(&mut self, f: &mut Frame, p: &crate::style::Palette) {
        let a = centered(
            f.area(),
            if self.examples { 134 } else { 104 },
            if self.examples { 36 } else { 21 },
        );
        self.rect = a;
        crate::hover::modal(f, a);
        let title = if self.examples {
            "Built-in Examples"
        } else if self.urls {
            "Additional Boards Manager URLs"
        } else {
            "Save Sketch / File"
        };
        f.render_widget(popup_block(title, p), a);
        if a.width < 14 || a.height < 9 {
            return;
        }
        let x = a.x + 2;
        let w = a.width - 4;
        let y = a.y + 1;
        let field = if self.examples {
            "[/] Filter"
        } else if self.urls {
            "Add HTTPS .json URL"
        } else if self.folder.is_some() {
            "New folder"
        } else {
            "Program Name"
        };
        f.render_widget(
            Paragraph::new(format!(
                "{field}  {}▏",
                self.folder.as_ref().unwrap_or(&self.input).text
            ))
            .style(p.fg(Slot::UiAccent)),
            Rect::new(x, y, w, 1),
        );
        let path = self.root.display().to_string();
        f.render_widget(
            Paragraph::new(if self.examples {
                "↑ ↓ select   ← → collapse / expand   PgUp PgDn preview"
            } else if self.urls {
                "Enter toggles selected custom or Dev URL. Stable indexes stay enabled."
            } else {
                &path
            }),
            Rect::new(x, y + 1, w, 1),
        );
        let width = if self.examples { w * 38 / 100 } else { w };
        let body = Rect::new(x, y + 2, width, a.height - 6);
        f.render_widget(
            Block::bordered().title(if self.examples {
                " Categories "
            } else if self.urls {
                " Board indexes "
            } else {
                " Destination Folder "
            }),
            body,
        );
        let rows = self.visible();
        let n = body.height.saturating_sub(2) as usize;
        self.first = (self.sel + 1).saturating_sub(n);
        crate::hover::rows(Rect::new(
            x + 1,
            y + 3,
            width.saturating_sub(2),
            body.height.saturating_sub(2),
        ));
        for (i, (s, _)) in rows.iter().enumerate().skip(self.first).take(n) {
            let style = if i == self.sel {
                p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent))
            } else {
                p.base()
            };
            f.render_widget(
                Paragraph::new(s.as_str()).style(style),
                Rect::new(
                    x + 1,
                    y + 3 + (i - self.first) as u16,
                    width.saturating_sub(2),
                    1,
                ),
            );
        }
        if self.examples
            && let Some((_, Some(i))) = rows.get(self.sel)
        {
            let e = &self.entries[*i];
            let r = Rect::new(x + width, y + 2, w - width, body.height);
            f.render_widget(Block::bordered().title(format!(" {} ", e.name)), r);
            let note = e
                .index
                .map_or("Installed example · check dependencies", |i| EXAMPLES[i].2);
            f.render_widget(
                Paragraph::new(format!("{note}\nCheck pin aliases on XIAO (D1 vs 1)."))
                    .style(p.fg(Slot::UiAccent)),
                Rect::new(r.x + 1, r.y + 1, r.width - 2, 2),
            );
            if self.preview.as_ref().is_none_or(|(idx, _)| idx != i) {
                self.preview = match e.code() {
                    Ok(s) => Some((*i, Editor::from_text(Some("Preview.ino".into()), &s))),
                    Err(err) => {
                        self.err = err;
                        None
                    }
                };
            }
            if let Some((_, ed)) = &mut self.preview {
                ed.scroll_top = self.scroll.min(ed.len_lines().saturating_sub(1));
                ed.goto_line(ed.scroll_top + 1);
                view::render(
                    ed,
                    f,
                    Rect::new(r.x + 1, r.y + 3, r.width - 2, r.height.saturating_sub(4)),
                    p,
                    &view::ViewOpts {
                        diags: &[],
                        syntax: true,
                        gutter_icons: false,
                        inline_text: false,
                        focused: false,
                        breakpoints: None,
                        exec_line: None,
                    },
                );
            }
        }
        let foot = if !self.err.is_empty() {
            self.err.as_str()
        } else if self.examples {
            "[Enter] Open as New Sketch     [Esc] Back"
        } else if self.urls {
            "[Enter] Apply    [Esc] Back"
        } else {
            "[Enter] Save Here    [Esc] Cancel"
        };
        f.render_widget(
            Paragraph::new(foot).style(p.fg(Slot::UiAccent)),
            Rect::new(x, a.bottom() - 2, w, 1),
        );
    }
}
impl App {
    pub fn untitled(&mut self, text: &str) {
        let id = self.ws.fresh_id();
        let n=(1..).find(|n|!self.ws.windows().iter().any(|w|matches!(&w.content,Content::Editor(e) if e.path.is_none()&&!e.is_example_preview&&e.untitled_id==*n))).unwrap();
        let ed = Editor::untitled(n, text);
        self.open_window(WindowKey::Untitled(id), Content::Editor(Box::new(ed)));
    }
    pub fn saving(&mut self, urls: bool) {
        let mut d = Dialog {
            urls,
            root: if urls {
                self.package_root().join("arduino-data")
            } else {
                self.project
                    .as_ref()
                    .filter(|p| {
                        !p.root
                            .starts_with(self.package_root().join("cache/example-runs"))
                    })
                    .map(|p| p.root.clone())
                    .unwrap_or_else(|| self.package_root().join("sketches"))
            },
            ..Default::default()
        };
        d.reload();
        self.desk.dialog = Some(Box::new(d))
    }
    pub fn examples(&mut self) {
        let mut d = Dialog {
            examples: true,
            sel: 1,
            ..Default::default()
        };
        for (i, (g, n, _, _)) in EXAMPLES.iter().enumerate() {
            d.entries.push(Entry {
                group: g.to_string(),
                name: n.to_string(),
                index: Some(i),
                ..Default::default()
            })
        }
        let home = self.package_root();
        let board = self
            .connected_board()
            .and_then(|p| self.board_target(&p.name))
            .or_else(|| self.project.as_ref()?.env(self.env_name.as_deref())?.1.fqbn);
        if let Some(f) = board
            && let Some(platform) = lowlvl_engine::boards::platform_of(&f)
            && let Some((vendor, arch)) = platform.split_once(':')
        {
            let root = home
                .join("arduino-data/packages")
                .join(vendor)
                .join("hardware")
                .join(arch);
            if let Some(v) = fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|d| d.path())
                .max_by_key(|p| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .split('.')
                        .map(|s| s.parse::<u32>().unwrap_or(0))
                        .collect::<Vec<_>>()
                })
            {
                discover(
                    &v.join("libraries"),
                    &format!(
                        "Examples for {}",
                        crate::identity::resolve(&f, false).map_or(f, |b| b.name)
                    ),
                    7,
                    &mut 4096,
                    &mut d.entries,
                );
            }
        }
        let mut seen = BTreeSet::new();
        for dir in [
            home.join("libraries"),
            home.join("sketches/libraries"),
            lowlvl_engine::project::sketchbook_dir().join("libraries"),
        ] {
            if !seen.insert(dir.clone()) {
                continue;
            }
            discover(
                &dir,
                "Examples from Installed Libraries",
                6,
                &mut 4096,
                &mut d.entries,
            )
        }
        self.desk.dialog = Some(Box::new(d));
    }
    pub fn draw_dialog(&mut self, f: &mut Frame) {
        if let Some(d) = &mut self.desk.dialog {
            d.render(f, &self.pal)
        }
    }
    pub fn dialog_click(&mut self, x: u16, y: u16) {
        let Some(d) = self.desk.dialog.as_mut() else {
            return;
        };
        let a = d.rect;
        if !a.contains((x, y).into()) {
            return;
        }
        if y == a.bottom() - 2 {
            let offset = if d.examples { 30 } else { 19 };
            if x >= a.x + offset {
                self.key_click(K::Esc);
                return;
            }
            d.browsing = false;
            d.sel = if d.examples || d.urls { d.sel } else { 0 };
            d.filter = false;
            self.key_click(K::Enter);
            return;
        }
        if y == a.y + 1 {
            d.browsing = false;
            d.filter = d.examples;
            d.sel = 0;
            return;
        }
        if y < a.y + 4 || y >= a.bottom() - 3 {
            return;
        }
        if d.examples && x >= a.x + 2 + (a.width - 4) * 38 / 100 {
            return;
        }
        let n = d.first + (y - a.y - 4) as usize;
        if n >= d.visible().len() {
            return;
        }
        d.sel = n;
        d.filter = false;
        d.scroll = 0;
        if !d.examples || d.visible()[n].1.is_none() {
            self.dialog_enter(true)
        }
    }
    pub fn dialog_key(&mut self, k: &KeyEvent) {
        let Some(d) = &mut self.desk.dialog else {
            return;
        };
        d.err.clear();
        match k.code {
            K::Esc => {
                if d.folder.take().is_none() {
                    self.desk.dialog = None
                }
            }
            K::Char('/') if d.examples => d.filter = true,
            K::PageDown => d.scroll = d.scroll.saturating_add(5),
            K::PageUp => d.scroll = d.scroll.saturating_sub(5),
            K::Down | K::Up if d.folder.is_none() => {
                d.filter = false;
                d.scroll = 0;
                if !d.examples && !d.urls && !d.browsing {
                    d.browsing = true;
                    d.sel = 0;
                    return;
                }
                d.sel = if k.code == K::Up {
                    d.sel.saturating_sub(1)
                } else {
                    (d.sel + 1).min(d.visible().len().saturating_sub(1))
                };
            }
            K::Left | K::Right if d.examples && !d.filter => {
                let rows = d.visible();
                if let Some(i) = (0..=d.sel)
                    .rev()
                    .find(|&i| rows.get(i).is_some_and(|r| r.1.is_none()))
                {
                    let name = rows[i].0[4..].to_string();
                    d.sel = i;
                    if k.code == K::Left {
                        d.collapsed.insert(name);
                    } else {
                        d.collapsed.remove(&name);
                    }
                }
            }
            K::Enter => self.dialog_enter(false),
            _ => {
                d.browsing = false;
                d.folder.as_mut().unwrap_or(&mut d.input).handle(k);
                d.sel = usize::from(d.examples);
                d.scroll = 0;
            }
        }
    }
    fn dialog_enter(&mut self, click: bool) {
        let Some(mut d) = self.desk.dialog.take() else {
            return;
        };
        let result = (|| -> Result<bool, String> {
            if d.examples {
                let rows = d.visible();
                let Some((name, index)) = rows.get(d.sel) else {
                    return Ok(false);
                };
                if let Some(i) = index {
                    let item = &d.entries[*i];
                    let id = self.ws.fresh_id();
                    let mut ed = Editor::untitled(id, &item.code()?);
                    ed.is_example_preview = true;
                    ed.example_name = item.name.trim_end_matches(".ino").to_string();
                    ed.mark_saved();
                    self.open_window(WindowKey::Untitled(id), Content::Editor(Box::new(ed)));
                    return Ok(true);
                }
                let name = name[4..].to_string();
                if !d.collapsed.remove(&name) {
                    d.collapsed.insert(name);
                }
                return Ok(false);
            }
            if d.urls {
                let u = if d.input.text.is_empty() {
                    d.entries
                        .get(d.sel)
                        .map_or("", |e| e.name.trim_start_matches("[off] "))
                } else {
                    d.input.text.trim()
                };
                configure_indexes(&d.root, Some(u))?;
                d.input = LineInput::default();
                d.reload();
                return Ok(false);
            }
            if let Some(folder) = &d.folder {
                if !valid(&folder.text) {
                    return Err("Choose a folder name".into());
                }
                let path = d.root.join(&folder.text);
                fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                d.root = path;
                d.folder = None;
                d.reload();
                return Ok(false);
            }
            if click || d.browsing || d.sel != 0 {
                if d.sel == 1 {
                    d.folder = Some(LineInput::default())
                } else if let Some(path) = d.entries[d.sel].file.clone() {
                    d.root = path;
                    d.reload()
                }
                return Ok(false);
            }
            let target = d.target()?;
            let id = self.ws.active().id;
            let p = self
                .active_editor()
                .ok_or("Select a file first")?
                .save(Some(&target))?;
            let path = p.canonicalize().unwrap_or(p);
            if let Some(w) = self.ws.get_mut_by_id(id) {
                w.key = WindowKey::File(path.clone())
            }
            if let Ok((pr, _)) = lowlvl_engine::project::Project::detect(&path) {
                self.project = Some(pr);
                self.env_name = None
            }
            self.lsp_open(id);
            self.set_status(format!("Saved {}", path.display()), false);
            Ok(true)
        })();
        match result {
            Ok(true) => return,
            Ok(false) => {}
            Err(e) => d.err = e,
        }
        self.desk.dialog = Some(d)
    }
}
#[test]
fn save_target() {
    let mut d = Dialog {
        root: "sketches".into(),
        ..Default::default()
    };
    d.input.set("blink");
    assert_eq!(
        d.target().unwrap(),
        PathBuf::from("sketches/blink/blink.ino")
    );
    d.input.set("demo.c");
    assert_eq!(d.target().unwrap(), PathBuf::from("sketches/demo.c"));
    d.input.set("../unsafe");
    assert!(d.target().is_err());
}
#[test]
fn catalog() {
    let mut d = Dialog {
        examples: true,
        ..Default::default()
    };
    assert_eq!(EXAMPLES.len(), 24);
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("examples");
    fs::create_dir(&p).unwrap();
    fs::write(p.join("Blink.ino"), "void loop(){}").unwrap();
    discover(tmp.path(), "Test", 5, &mut 32, &mut d.entries);
    assert_eq!(d.entries.len(), 1);
    d.input.set("missing");
    assert!(d.visible().is_empty());
    let ed = Editor::untitled(1, EXAMPLES[0].3);
    assert!(ed.path.is_none() && ed.is_dirty());
    assert_eq!(ed.text(), EXAMPLES[0].3);
}
