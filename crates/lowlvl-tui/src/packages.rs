// SPDX-License-Identifier: Apache-2.0
//! On-demand, checksum-pinned tools. Neither discovery nor installation runs code.
use crate::{app::App, overlays::Overlay};
use lowlvl_core::{config::StudioConfig, theme::Slot};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode as K, KeyEvent},
    layout::Rect,
    widgets::{Block, Clear, Paragraph, Wrap},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::oneshot;
type Result<T> = std::result::Result<T, String>;
const BUILTINS: [&str; 6] = [
    include_str!("../../../packages/lowlvl-mod-rtos/package.toml"),
    include_str!("../../../packages/lowlvl-mod-memhex/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-probes/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-static-analysis/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-arduino-student/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-arm-riscv/package.toml"),
];
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
struct Package {
    id: String,
    name: String,
    version: String,
    category: String,
    description: String,
    platforms: Vec<String>,
    architectures: String,
    dependencies: Vec<String>,
    entrypoint: String,
    commands: Vec<String>,
    usage: String,
    sha256: String,
    disk_bytes: u64,
    ram_mb: u32,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn parse(text: &str) -> Result<Package> {
    if text.len() > 32768 {
        return Err("Manifest too large".into());
    }
    let p: Package = toml::from_str(text).map_err(err)?;
    if !(2..=64).contains(&p.id.len())
        || p.id.starts_with('-')
        || !p
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || p.entrypoint != "tool.py"
        || p.commands.is_empty()
        || p.commands.iter().any(|s| {
            s.is_empty()
                || s.starts_with('-')
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-:".contains(&b))
        })
        || p.sha256.len() != 64
        || !p.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        || !(1..=1048576).contains(&p.disk_bytes)
        || p.version.split('.').count() != 3
        || p.version.split('.').any(|v| v.parse::<u32>().is_err())
        || !p.platforms.iter().any(|s| s == std::env::consts::OS)
        || p.dependencies.is_empty()
        || [
            &p.name,
            &p.category,
            &p.description,
            &p.usage,
            &p.architectures,
        ]
        .into_iter()
        .chain(p.dependencies.iter())
        .any(|v| v.is_empty() || v.chars().any(char::is_control))
    {
        return Err("Invalid manifest or unsupported platform".into());
    }
    Ok(p)
}
type Index = BTreeMap<String, String>;
fn index(root: &Path) -> Result<Index> {
    let path = root.join("installed.toml");
    if path.is_symlink() {
        return Err("Unsafe index".into());
    }
    match fs::read_to_string(path) {
        Ok(s) => toml::from_str(&s).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Index::new()),
        Err(e) => Err(err(e)),
    }
}
fn save(root: &Path, idx: &Index) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(root).map_err(err)?;
    temp.write_all(toml::to_string(idx).map_err(err)?.as_bytes())
        .map_err(err)?;
    temp.persist(root.join("installed.toml")).map_err(err)?;
    Ok(())
}
fn verify(root: &Path, p: &Package) -> Result<PathBuf> {
    let dir = root.join(&p.id);
    let path = dir.join(&p.entrypoint);
    if root.is_symlink()
        || dir.is_symlink()
        || path.is_symlink()
        || !path.is_file()
        || path.metadata().map_err(err)?.len() != p.disk_bytes
        || hash(&fs::read(&path).map_err(err)?) != p.sha256
    {
        return Err("Missing or modified package. Preserving files.".into());
    }
    Ok(path)
}
fn install(root: &Path, p: &Package, bytes: &[u8]) -> Result<()> {
    if hash(bytes) != p.sha256 || bytes.len() as u64 != p.disk_bytes {
        return Err("Checksum mismatch".into());
    }
    let mut idx = index(root)?;
    if idx.contains_key(&p.id) || root.is_symlink() {
        return Err("Already managed or unsafe path".into());
    }
    fs::create_dir_all(root).map_err(err)?;
    let staging = tempfile::tempdir_in(root).map_err(err)?;
    fs::write(
        staging.path().join("package.toml"),
        toml::to_string(p).map_err(err)?,
    )
    .map_err(err)?;
    fs::write(staging.path().join(&p.entrypoint), bytes).map_err(err)?;
    let dest = root.join(&p.id);
    if dest.exists() || dest.is_symlink() {
        return Err("Unmanaged directory preserved".into());
    }
    fs::rename(staging.path(), &dest).map_err(err)?;
    idx.insert(p.id.clone(), p.sha256.clone());
    if let Err(e) = save(root, &idx) {
        let _ = fs::rename(&dest, staging.path());
        return Err(e);
    }
    Ok(())
}
fn remove(root: &Path, p: &Package) -> Result<()> {
    let mut idx = index(root)?;
    if idx.get(&p.id) != Some(&p.sha256) {
        return Err("Unmanaged files preserved".into());
    }
    let dir = root.join(&p.id);
    verify(root, p)?;
    let m = dir.join("package.toml");
    if m.is_symlink()
        || fs::read_to_string(&m).map_err(err)? != toml::to_string(p).map_err(err)?
        || fs::read_dir(&dir).map_err(err)?.count() != 2
    {
        return Err("Local changes detected. Directory preserved.".into());
    }
    let stage = tempfile::tempdir_in(root).map_err(err)?;
    let old = stage.path().join("removed");
    fs::rename(&dir, &old).map_err(err)?;
    idx.remove(&p.id);
    if let Err(e) = save(root, &idx) {
        let _ = fs::rename(old, dir);
        return Err(e);
    }
    Ok(())
}
async fn download(root: &Path, p: &Package) -> Result<()> {
    let url = format!(
        "https://raw.githubusercontent.com/manuelrdev/lowlvl-cli/main/packages/{}/tool.py",
        p.id
    );
    let mut response = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(err)?
        .get(url)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        if data.len() + chunk.len() > p.disk_bytes as usize {
            return Err("Oversized download".into());
        }
        data.extend_from_slice(&chunk);
    }
    install(root, p, &data)
}
// Drain both pipes without retaining unbounded subprocess output.
async fn capture(
    mut pipe: impl tokio::io::AsyncRead + Unpin,
    feed: Option<tokio::sync::mpsc::Sender<Vec<u8>>>,
) -> Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut buffer = [0; 4096];
    let mut result = Vec::new();
    loop {
        let n = pipe.read(&mut buffer).await.map_err(err)?;
        if n == 0 {
            return Ok(result);
        }
        if let Some(tx) = &feed {
            let _ = tx.try_send(buffer[..n].to_vec());
        }
        result.extend_from_slice(&buffer[..n.min(65536 - result.len())]);
    }
}
async fn run(
    root: PathBuf,
    p: Package,
    op: String,
    input: String,
    c: StudioConfig,
    feed: Option<tokio::sync::mpsc::Sender<Vec<u8>>>,
) -> Result<String> {
    let script = verify(&root, &p)?;
    if !p.commands.contains(&op) {
        return Err("Unknown command".into());
    }
    let mut cmd = tokio::process::Command::new(if cfg!(windows) { "python" } else { "python3" });
    cmd.arg("-I")
        .arg(script)
        .arg(op)
        .args(input.split_whitespace())
        .env("LOWLVL_INTERFACE", c.interface)
        .env("LOWLVL_CLOCK_KHZ", c.clock_khz.to_string())
        .env("LOWLVL_PROBE", c.backend)
        .env("LOWLVL_SVD", c.svd)
        .env("LOWLVL_RTT", c.rtt.to_string())
        .env("LOWLVL_SWO", c.swo.to_string())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(err)?;
    let stdout = child.stdout.take().ok_or("No stdout")?;
    let stderr = child.stderr.take().ok_or("No stderr")?;
    let (status, out, errors) = tokio::time::timeout(Duration::from_secs(90), async {
        tokio::join!(child.wait(), capture(stdout, feed), capture(stderr, None))
    })
    .await
    .map_err(|_| "Timed out".to_string())?;
    let text = format!(
        "{}\n{}{}",
        status.map_err(err)?,
        String::from_utf8_lossy(&out?),
        String::from_utf8_lossy(&errors?)
    );
    Ok(text
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(32768)
        .collect())
}
#[derive(Default)]
pub struct Manager {
    catalog: Vec<Package>,
    installed: BTreeSet<usize>,
    marked: BTreeSet<usize>,
    sel: usize,
    query: String,
    search: bool,
    tool: Option<usize>,
    command: usize,
    input: String,
    message: String,
    scroll: u16,
    pub(crate) details: bool,
    feed: Option<(u64, tokio::sync::mpsc::Receiver<Vec<u8>>)>,
    pending: Option<oneshot::Receiver<Result<String>>>,
    pending_count: usize,
    confirmed: bool,
}
fn row_step(h: u16) -> u16 {
    if h >= 32 { 3 } else { 1 }
}
impl Manager {
    pub(crate) fn leave_search(&mut self) {
        self.search = false;
    }
    pub(crate) fn module_tab(&self) -> u8 {
        match self.tool {
            Some(i @ 0..=1) => 7 + i as u8,
            _ => 5,
        }
    }
    fn offset(&self, h: u16) -> usize {
        let active = if self.tool.is_some() {
            self.command
        } else {
            self.sel
        };
        (active + 1).saturating_sub((h.saturating_sub(10) / row_step(h)).max(1) as usize)
    }
    fn list(&self) -> Vec<usize> {
        self.catalog
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                format!("{} {} {}", p.name, p.id, p.category)
                    .to_lowercase()
                    .contains(&self.query.to_lowercase())
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn refresh(&mut self, root: &Path) {
        self.catalog = BUILTINS
            .iter()
            .map(|s| parse(s).expect("built-in manifest"))
            .collect();
        self.installed.clear();
        if root.is_symlink() {
            return;
        }
        let idx = match index(root) {
            Ok(idx) => idx,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        for (i, p) in self.catalog.iter().enumerate() {
            if idx.get(&p.id) == Some(&p.sha256) && verify(root, p).is_ok() {
                self.installed.insert(i);
            }
        }
        if let Ok(entries) = fs::read_dir(root) {
            for e in entries.flatten().take(256) {
                let dir = e.path();
                let manifest = dir.join("package.toml");
                if dir.is_symlink()
                    || manifest.is_symlink()
                    || !manifest.is_file()
                    || manifest.metadata().is_ok_and(|m| m.len() > 32768)
                {
                    continue;
                }
                if let Ok(s) = fs::read_to_string(manifest)
                    && let Ok(p) = parse(&s)
                    && dir == root.join(&p.id)
                    && !self.catalog.iter().any(|v| v.id == p.id)
                    && verify(root, &p).is_ok()
                {
                    self.installed.insert(self.catalog.len());
                    self.catalog.push(p);
                }
            }
        }
        self.sel = self.sel.min(self.list().len().saturating_sub(1));
        self.marked.clear();
    }
}
impl App {
    pub fn package_root(&self) -> PathBuf {
        self.paths
            .as_ref()
            .and_then(|p| p.portable_root.clone())
            .or_else(|| std::env::var_os("LOWLVL_HOME").map(PathBuf::from))
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    PathBuf::from(r"C:\Developer\lowlvl-cli")
                } else {
                    std::env::home_dir()
                        .unwrap_or_default()
                        .join("Developer/lowlvl-cli")
                }
            })
    }
    pub fn init_modules(&mut self) {
        let root = self.package_root().join("packages");
        if root.join("installed.toml").is_file() {
            self.desk.packages.refresh(&root);
        }
    }
    pub fn unlocked(&self, i: usize) -> bool {
        i < 2 && self.desk.packages.installed.contains(&i)
    }
    pub fn open_module(&mut self, i: usize) {
        self.show_packages();
        if self.unlocked(i) && !self.package_busy() {
            let m = &mut self.desk.packages;
            m.tool = Some(i);
            m.input.clear();
            m.message.clear();
            m.command = 0;
            m.scroll = 0;
            m.search = false;
        }
    }
    pub fn show_packages(&mut self) {
        let root = self.package_root().join("packages");
        let m = &mut self.desk.packages;
        m.refresh(&root);
        m.tool = None;
        m.confirmed = false;
        self.overlays.push(Overlay::Packages);
    }
    pub fn package_busy(&self) -> bool {
        self.desk.packages.pending.is_some()
    }
    pub fn poll_package(&mut self) {
        if let Some((id, rx)) = &mut self.desk.packages.feed {
            while let Ok(bytes) = rx.try_recv() {
                if let Some(w) = self.ws.get_mut_by_id(*id)
                    && let crate::workspace::Content::Plot(v) = &mut w.content
                {
                    v.feed(&bytes);
                }
            }
        }
        let m = &mut self.desk.packages;
        let Some(rx) = m.pending.as_mut() else { return };
        let res = match rx.try_recv() {
            Ok(r) => r,
            Err(oneshot::error::TryRecvError::Empty) => {
                m.pending_count += 1;
                self.dirty = true;
                return;
            }
            Err(_) => Err("Task stopped".into()),
        };
        m.pending = None;
        m.feed = None;
        m.message = res.unwrap_or_else(|e| e);
        m.scroll = 0;
        if m.tool.is_none() {
            let root = self.package_root().join("packages");
            self.desk.packages.refresh(&root);
        }
        self.dirty = true;
    }
    pub fn package_key(&mut self, k: &KeyEvent) -> Option<Overlay> {
        let root = self.package_root().join("packages");
        let m = &mut self.desk.packages;
        let keep = Some(Overlay::Packages);
        if m.pending.is_some() {
            return if k.code == K::Esc { None } else { keep };
        }
        if m.search {
            match k.code {
                K::Esc => {
                    m.search = false;
                    m.query.clear()
                }
                K::Enter => m.search = false,
                K::Backspace => {
                    m.query.pop();
                }
                K::Char(ch) if m.query.len() < 128 => m.query.push(ch),
                _ => {}
            }
            m.sel = 0;
            return keep;
        }
        let list = m.list();
        let current = list.get(m.sel).copied();
        if m.input.is_empty() {
            match k.code {
                K::Left | K::Right | K::Tab | K::BackTab => {
                    m.details = match k.code {
                        K::Left => false,
                        K::Right => true,
                        _ => !m.details,
                    };
                    return keep;
                }
                K::Up if m.details => {
                    m.scroll = m.scroll.saturating_sub(1);
                    return keep;
                }
                K::Down if m.details => {
                    m.scroll = m.scroll.saturating_add(1);
                    return keep;
                }
                _ => {}
            }
        }
        if k.code != K::Enter {
            m.confirmed = false;
        }
        if let Some(i) = m.tool {
            let p = &m.catalog[i];
            let n = p.commands.len();
            match k.code {
                K::Esc => {
                    m.tool = None;
                    m.message.clear();
                    m.input.clear();
                }
                K::Up => m.command = (m.command + n - 1) % n,
                K::Down | K::Tab => m.command = (m.command + 1) % n,
                K::PageUp => m.scroll = m.scroll.saturating_sub(5),
                K::PageDown => m.scroll = m.scroll.saturating_add(5),
                K::Backspace => {
                    m.input.pop();
                }
                K::Char(ch) if m.input.len() < 1024 => m.input.push(ch),
                K::Enter => {
                    let op = p.commands[m.command].clone();
                    if self.offline && (p.category == "Boards" || i >= BUILTINS.len()) {
                        m.message = "Offline mode blocks external package actions".into();
                        return keep;
                    }
                    if i == 2
                        && (op == "rtt" && !self.config.studio.rtt
                            || op == "swo" && !self.config.studio.swo)
                    {
                        m.message = "Enable RTT or SWO in Embedded & Probes first".into();
                        return keep;
                    }
                    if !m.confirmed {
                        m.message = format!(
                            "Run {} {} {}? Enter confirms. Only run trusted packages and inputs.",
                            p.id, op, m.input
                        );
                        m.confirmed = true;
                        return keep;
                    }
                    m.confirmed = false;
                    let (tx, rx) = oneshot::channel();
                    m.pending = Some(rx);
                    let p = p.clone();
                    let input = m.input.clone();
                    let c = self.config.studio.clone();
                    let stream = i == 2 && op == "rtt" && c.source == "RTT";
                    let feed = if stream {
                        let (sender, receiver) = tokio::sync::mpsc::channel(32);
                        if let Some(id) = self.open_window(
                            crate::workspace::WindowKey::Plot("RTT".into()),
                            crate::workspace::Content::Plot(Box::new(
                                crate::views::serial::PlotView::new("RTT"),
                            )),
                        ) {
                            self.desk.packages.feed = Some((id, receiver));
                        }
                        Some(sender)
                    } else {
                        None
                    };
                    tokio::spawn(async move {
                        let _ = tx.send(run(root, p, op, input, c, feed).await);
                    });
                    if stream {
                        return None;
                    }
                }
                _ => {}
            }
            return keep;
        }
        match k.code {
            K::Esc => return None,
            K::PageUp => m.scroll = m.scroll.saturating_sub(5),
            K::PageDown => m.scroll = m.scroll.saturating_add(5),
            K::Char('/') => m.search = true,
            K::Up => m.sel = m.sel.saturating_sub(1),
            K::Down => m.sel = (m.sel + 1).min(list.len().saturating_sub(1)),
            K::Char('3') => m.marked = [2, 5].into(),
            K::Char('1' | 's') => m.marked = [1, 4].into(),
            K::Char('2' | 'e') => m.marked = [0, 1, 2, 3, 5].into(),
            K::Char(' ') => {
                if let Some(i) = current
                    && !m.marked.remove(&i)
                {
                    m.marked.insert(i);
                }
            }
            K::Enter
                if m.marked.is_empty()
                    && current.is_some_and(|i| m.installed.contains(&i))
                    && !m.confirmed =>
            {
                m.tool = current;
                m.command = 0;
                m.message.clear();
                m.input.clear();
            }
            K::Char('d') | K::Enter | K::Char('i') => {
                let deleting =
                    k.code == K::Char('d') || m.confirmed && m.message.starts_with("Remove");
                let selected: Vec<_> = if m.marked.is_empty() {
                    current.into_iter().collect()
                } else {
                    m.marked.iter().copied().collect()
                };
                let plans: Vec<_> = selected
                    .into_iter()
                    .filter(|i| *i < BUILTINS.len() && m.installed.contains(i) == deleting)
                    .map(|i| m.catalog[i].clone())
                    .collect();
                if plans.is_empty() {
                    m.message =
                        "No eligible changes. Community directories are never removed.".into();
                    return keep;
                }
                if !deleting && self.offline {
                    m.message = "Offline mode. No download attempted.".into();
                    return keep;
                }
                if !m.confirmed {
                    m.message = format!(
                        "{} {}? Enter confirms.",
                        if deleting { "Remove" } else { "Download" },
                        plans
                            .iter()
                            .map(|p| p.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    m.confirmed = true;
                    return keep;
                }
                m.confirmed = false;
                let (tx, rx) = oneshot::channel();
                m.pending = Some(rx);
                tokio::spawn(async move {
                    let result = async {
                        for p in plans {
                            if deleting {
                                remove(&root, &p)?
                            } else {
                                download(&root, &p).await?
                            }
                        }
                        Ok("Package changes complete".to_owned())
                    }
                    .await;
                    let _ = tx.send(result);
                });
            }
            _ => {}
        }
        keep
    }
    pub fn package_click(&mut self, x: u16, y: u16) {
        let m = &mut self.desk.packages;
        let h = self.screen.height;
        if h < 12 {
            return;
        }
        let split = self.screen.width * 5 / 12;
        if y == 2 && m.tool.is_none() {
            self.key_click(K::Char(if x < split {
                '/'
            } else if x < split + 18 {
                '1'
            } else if x < split + 39 {
                '2'
            } else {
                '3'
            }));
            return;
        }
        if y == h.saturating_sub(3) {
            self.key_click(if x >= 70 {
                K::Char('i')
            } else if x < 15 {
                K::Enter
            } else if x < 28 {
                K::Char('d')
            } else if x < 45 {
                K::Char(' ')
            } else if x < 58 {
                K::Char('/')
            } else {
                K::Esc
            });
            return;
        }
        m.details = x >= split;
        if y < 6 || x >= split || y >= h.saturating_sub(4) {
            return;
        }
        let row = ((y - 6) / row_step(h)) as usize + m.offset(h);
        if let Some(i) = m.tool {
            if row < m.catalog[i].commands.len() {
                m.command = row;
                m.confirmed = false;
            }
        } else if row < m.list().len() {
            m.sel = row;
            m.confirmed = false;
            if x < 6 {
                self.key_click(K::Char(' '));
            }
        }
    }
    pub fn render_packages(&self, f: &mut Frame, a: Rect) {
        let m = &self.desk.packages;
        let p = &self.pal;
        if a.height < 12 {
            return;
        }
        let rect = |x, y, w, h| Rect::new(x, y, w, h).intersection(a);
        let split = a.width * 5 / 12;
        let width = a.width - split;
        let accent = p.fg(Slot::UiAccent);
        let block = |title: String| Block::bordered().title(title).border_style(p.border(false));
        f.render_widget(Clear, a);
        f.render_widget(Block::default().style(p.base()), a);
        f.render_widget(
            Paragraph::new(" Optional Embedded Packages & CLI Modules").style(accent),
            rect(0, 1, split, 1),
        );
        f.render_widget(
            Paragraph::new(format!(
                " [/] Search  {}{}",
                m.query,
                if m.search { "▏" } else { "" }
            ))
            .style(p.bg(Slot::UiBgElev)),
            rect(0, 2, split, 1),
        );
        f.render_widget(
            Paragraph::new(" Base core · ~10–15 MB target · optional tools run on demand")
                .style(p.fg(Slot::UiMuted)),
            rect(0, 3, split, 1),
        );
        f.render_widget(
            Paragraph::new("[1] Student Core  [2] Firmware Stack   [3] ARM/RISC-V Pro Probe Pack")
                .style(accent)
                .block(block(" Quick presets · select before installing ".into())),
            rect(split, 1, width, 3),
        );
        let list = m.list();
        let tool = m.tool.is_some();
        let bottom = a.height - 3;
        let footer = if tool {
            " [Enter] Run                                                [Esc] Back"
        } else {
            " [Enter] Act   [D] Remove  [Space] Select   [/] Search    [Esc] Back   [I] Install"
        };
        f.render_widget(
            Paragraph::new(footer).style(accent),
            rect(0, bottom, a.width, 1),
        );
        f.render_widget(
            Paragraph::new(&*m.message).style(p.fg(Slot::UiAccent2)),
            rect(0, bottom + 1, a.width, 1),
        );
        let Some(&i) = m.tool.as_ref().or_else(|| list.get(m.sel)) else {
            return;
        };
        let pack = &m.catalog[i];
        let label = if tool {
            " Commands ".into()
        } else {
            format!(" Optional Packages ({}) ", list.len())
        };
        f.render_widget(block(label), rect(0, 4, split, bottom - 4));
        let offset = m.offset(a.height);
        let step = row_step(a.height);
        let total = if tool {
            pack.commands.len()
        } else {
            list.len()
        };
        for j in (offset..total).take(((a.height - 10) / step) as usize) {
            let y = 6 + (j - offset) as u16 * step;
            let selected = j == if tool { m.command } else { m.sel };
            let st = if selected && !m.details {
                p.bg(Slot::UiSelectionBg).patch(p.fg(Slot::UiFg))
            } else {
                p.base()
            };
            let w = split.saturating_sub(4);
            if tool {
                f.render_widget(
                    Paragraph::new(pack.commands[j].as_str()).style(st),
                    rect(2, y, w, 1),
                );
                continue;
            }
            let idx = list[j];
            let row = &m.catalog[idx];
            let installed = m.installed.contains(&idx);
            let badge = if installed {
                "[INSTALLED]"
            } else {
                "[OPTIONAL] "
            };
            let mark = if m.marked.contains(&idx) { "x" } else { " " };
            let mut title = format!("[{mark}] {}", row.name);
            if step > 1 {
                title.push_str(&format!(
                    "\n    {} · {}",
                    row.id,
                    if row.ram_mb == 0 {
                        "on demand".into()
                    } else {
                        format!("{} MB", row.ram_mb)
                    }
                ));
            }
            f.render_widget(Paragraph::new(title).style(st), rect(2, y, w, step.min(2)));
            if w > 28 {
                f.render_widget(
                    Paragraph::new(badge).style(st.patch(p.fg(if installed {
                        Slot::UiOk
                    } else {
                        Slot::DiagWarning
                    }))),
                    rect(split - 14, y, 11, 1),
                );
            }
        }
        let installed = m.installed.contains(&i);
        let status = if installed { "INSTALLED" } else { "OPTIONAL" };
        let info = if tool {
            format!(
                "\n {}\n\n > {} {}▏\n\n{}",
                pack.usage, pack.commands[m.command], m.input, m.message
            )
        } else {
            format!(
                "\n Package ID      {}\n Category        {}\n Version         v{}\n Disk / RAM      {} B · {}\n Unlocks         {}\n Architectures   {}\n Dependencies    {}\n\n {}\n\n {}\n\n SHA-256\n {}",
                pack.id,
                pack.category,
                pack.version,
                pack.disk_bytes,
                if pack.ram_mb == 0 {
                    "on demand".into()
                } else {
                    format!("{} MB", pack.ram_mb)
                },
                pack.commands.join(" · "),
                pack.architectures,
                pack.dependencies.join(" · "),
                pack.description,
                pack.usage,
                pack.sha256
            )
        };
        let cmd = if !tool && bottom > 18 { 3 } else { 0 };
        f.render_widget(
            Paragraph::new(info)
                .block(block(format!(" {} · {} ", pack.name, status)))
                .wrap(Wrap { trim: false })
                .scroll((m.scroll, 0)),
            rect(split, 4, width, bottom - 4 - cmd),
        );
        if cmd > 0 {
            f.render_widget(
                Paragraph::new(format!(" $ lowlvl-cli pkg install {}", pack.id))
                    .style(accent)
                    .block(block(" CLI ".into())),
                rect(split, bottom - cmd, width, cmd),
            );
        }
        if m.pending.is_some() {
            let j = m.pending_count % 12;
            f.render_widget(
                Paragraph::new(format!(
                    " Working [{}█{}]",
                    "░".repeat(j),
                    "░".repeat(11 - j)
                ))
                .style(accent),
                rect(0, bottom + 1, a.width, 1),
            );
        }
    }
}
#[cfg(test)]
impl App {
    pub async fn demo_package(&mut self, i: usize, input: &str) {
        let root = self.package_root().join("packages");
        let p = parse(BUILTINS[i]).unwrap();
        let bytes = fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages")
                .join(&p.id)
                .join("tool.py"),
        )
        .unwrap();
        install(&root, &p, &bytes).unwrap();
        self.open_module(i);
        assert!(self.unlocked(i));
        let op = p.commands[i].clone();
        let m = &mut self.desk.packages;
        m.command = i;
        m.input = input.into();
        m.message = run(root, p, op, input.into(), self.config.studio.clone(), None)
            .await
            .unwrap();
    }
}

#[cfg(test)]
impl Manager {
    pub(crate) fn probe_preset(&self) -> bool {
        self.marked == [2, 5].into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifests_install_verify_and_unload() {
        for s in BUILTINS {
            let p = parse(s).unwrap();
            let root = tempfile::tempdir().unwrap();
            let dir = root.path();
            let bytes = fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../packages")
                    .join(&p.id)
                    .join("tool.py"),
            )
            .unwrap();
            assert!(install(dir, &p, b"bad").is_err());
            install(dir, &p, &bytes).unwrap();
            let path = verify(dir, &p).unwrap();
            fs::write(&path, "edited").unwrap();
            assert!(remove(dir, &p).is_err());
            fs::write(&path, bytes).unwrap();
            remove(dir, &p).unwrap();
            assert!(index(dir).unwrap().is_empty());
            assert!(!path.exists());
            assert!(parse(&s.replace(&p.id, "../bad")).is_err());
        }
    }
}
