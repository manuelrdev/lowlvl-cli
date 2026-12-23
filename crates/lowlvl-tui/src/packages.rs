// SPDX-License-Identifier: Apache-2.0
//! On-demand, checksum-pinned tools. Neither discovery nor installation runs code.
use crate::{app::App, overlays::Overlay};
use lowlvl_core::{config::StudioConfig, theme::Slot};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode as K, KeyEvent},
    layout::Rect,
    widgets::{Block, Paragraph, Wrap},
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
const BUILTINS: [&str; 10] = [
    include_str!("../../../packages/lowlvl-mod-rtos/package.toml"),
    include_str!("../../../packages/lowlvl-mod-memhex/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-probes/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-static-analysis/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-arduino-student/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-arm-riscv/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-esp32-helper/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-stm32-stlink/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-rp2040-picotool/package.toml"),
    include_str!("../../../packages/lowlvl-pkg-logic-decoders/package.toml"),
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
impl Package {
    fn meta(&self) -> crate::catalog::Meta {
        let usage = vec![
            format!("Commands: {}", self.commands.join(" · ")),
            format!("Usage: {}", self.usage),
            format!("Supports: {}", self.architectures),
            String::new(),
            format!("CLI: lowlvl-cli --install-package {}", self.id),
            format!("SHA-256: {}", self.sha256),
        ];
        crate::catalog::Meta {
            name: self.name.clone(),
            source: crate::catalog::Source::LowlvlPkg,
            summary: self.description.clone(),
            author: "lowlvl-cli project".into(),
            category: self.category.clone(),
            version: self.version.clone(),
            architectures: self.architectures.clone(),
            dependencies: self.dependencies.join(", "),
            footprint: format!(
                "{} on disk · {}",
                crate::catalog::human(self.disk_bytes),
                if self.ram_mb == 0 {
                    "runs on demand · 0 MB idle RAM".into()
                } else {
                    format!("{} MB while running", self.ram_mb)
                }
            ),
            url: format!(
                "https://github.com/manuelrdev/lowlvl-cli/tree/main/packages/{}",
                self.id
            ),
            usage_title: "Included components",
            usage,
            description: String::new(),
        }
    }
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
    lowlvl_engine::proc::configure_background_command(&mut cmd);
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
    /// Tab 5 reopens the section used last (Libraries by default).
    pub(crate) packages_last: bool,
    pub(crate) switch_hits: Vec<(Rect, u8)>,
    pub(crate) action_hits: Vec<(Rect, char)>,
}
/// A row in the Packages section: a lowlvl-cli package or a 3rd-party platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Row {
    Pkg(usize),
    Board(usize),
}
const LIST_TOP: u16 = 5;
fn row_step(h: u16) -> u16 {
    if h >= 32 { 3 } else { 1 }
}
impl Manager {
    pub(crate) fn typing(&self) -> bool {
        self.search || self.tool.is_some()
    }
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
        (active + 1).saturating_sub((h.saturating_sub(LIST_TOP + 4) / row_step(h)).max(1) as usize)
    }
    pub(crate) fn rows(&self) -> Vec<Row> {
        let q = self.query.to_lowercase();
        let mut rows: Vec<_> = self.list().into_iter().map(Row::Pkg).collect();
        rows.extend(
            crate::catalog::third_party()
                .iter()
                .enumerate()
                .filter(|(_, t)| q.is_empty() || t.matches(&q))
                .map(|(i, _)| Row::Board(i)),
        );
        rows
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
        self.sel = self.sel.min(self.rows().len().saturating_sub(1));
        self.marked.clear();
    }
}
/// The lowlvl-cli home (`LOWLVL_HOME`, the portable root or ~/Developer/lowlvl-cli).
pub fn root_for(paths: Option<&lowlvl_core::paths::AppPaths>) -> PathBuf {
    paths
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

/// Built-in packages as (id, name, version, description, disk bytes).
pub fn builtin_packages() -> Vec<(String, String, String, String, u64)> {
    BUILTINS
        .iter()
        .filter_map(|s| parse(s).ok())
        .map(|p| (p.id, p.name, p.version, p.description, p.disk_bytes))
        .collect()
}

/// `--install-package ID`: download and verify one built-in package.
pub async fn install_by_id(root: &Path, id: &str) -> Result<String> {
    let p = BUILTINS
        .iter()
        .filter_map(|s| parse(s).ok())
        .find(|p| p.id == id)
        .ok_or_else(|| format!("Unknown package '{id}'"))?;
    let dir = root.join("packages");
    if verify(&dir, &p).is_ok() {
        return Ok(format!("{} v{} is already installed", p.name, p.version));
    }
    download(&dir, &p).await?;
    Ok(format!(
        "Installed {} v{} into {}",
        p.name,
        p.version,
        dir.display()
    ))
}

impl App {
    pub fn package_root(&self) -> PathBuf {
        root_for(self.paths.as_ref())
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
        m.packages_last = true;
        if !matches!(self.overlays.last(), Some(Overlay::Packages)) {
            self.overlays.push(Overlay::Packages);
        }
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
            m.scroll = 0;
            return keep;
        }
        let rows = m.rows();
        let current = rows.get(m.sel).copied();
        if m.tool.is_none() && k.code == K::Char('3') {
            self.open_rtos_manager(crate::rtos_ui::Panel::Catalog);
            return None;
        }
        // Switch to the Libraries section (Tab, ←/→, 1, or a click on its header).
        if m.tool.is_none()
            && matches!(
                k.code,
                K::Tab | K::BackTab | K::Left | K::Right | K::Char('1')
            )
        {
            m.packages_last = false;
            self.show_libraries();
            return None;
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
            K::Up => {
                m.sel = m.sel.saturating_sub(1);
                m.scroll = 0;
            }
            K::Down => {
                m.sel = (m.sel + 1).min(rows.len().saturating_sub(1));
                m.scroll = 0;
            }
            K::Char('p' | 'P') => m.marked = [2, 5, 7, 8].into(),
            K::Char('s' | 'S') => m.marked = [1, 4].into(),
            K::Char('e' | 'E') => m.marked = [0, 1, 2, 3, 5, 6, 9].into(),
            K::Char(' ') => {
                if let Some(Row::Pkg(i)) = current
                    && !m.marked.remove(&i)
                {
                    m.marked.insert(i);
                }
            }
            // Board support lives in the Boards Manager, which installs it after [Y].
            K::Enter | K::Char('i' | 'I') if matches!(current, Some(Row::Board(_))) => {
                if let Some(Row::Board(b)) = current {
                    self.install_board_platform(b);
                }
                return None;
            }
            K::Enter
                if m.marked.is_empty()
                    && matches!(current, Some(Row::Pkg(i)) if m.installed.contains(&i))
                    && !m.confirmed =>
            {
                if let Some(Row::Pkg(i)) = current {
                    m.tool = Some(i);
                }
                m.command = 0;
                m.message.clear();
                m.input.clear();
            }
            K::Char('d' | 'D') | K::Enter | K::Char('i' | 'I') => {
                let deleting = matches!(k.code, K::Char('d' | 'D'))
                    || m.confirmed && m.message.starts_with("Remove");
                let selected: Vec<_> = if m.marked.is_empty() {
                    match current {
                        Some(Row::Pkg(i)) => vec![i],
                        _ => Vec::new(),
                    }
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
                if !deleting {
                    // Ask with the shared [Y]/[N] prompt; nothing downloads before Y.
                    let names: Vec<_> = plans.iter().map(|p| p.name.as_str()).collect();
                    let total: u64 = plans.iter().map(|p| p.disk_bytes).sum();
                    let title = if plans.len() == 1 {
                        format!(
                            "Install {} (v{} · lowlvl-cli package)?",
                            plans[0].name, plans[0].version
                        )
                    } else {
                        format!("Install {} lowlvl-cli packages?", plans.len())
                    };
                    let body = vec![
                        ("Packages".into(), names.join(", ")),
                        (
                            "Download from".into(),
                            "github.com/manuelrdev/lowlvl-cli (checksum-pinned tool.py)".into(),
                        ),
                        (
                            "Size".into(),
                            format!("{} on disk · runs on demand", crate::catalog::human(total)),
                        ),
                        (
                            "Dependencies".into(),
                            plans
                                .iter()
                                .flat_map(|p| p.dependencies.iter().cloned())
                                .collect::<BTreeSet<_>>()
                                .into_iter()
                                .collect::<Vec<_>>()
                                .join(", "),
                        ),
                        (
                            "Adds".into(),
                            plans
                                .iter()
                                .map(|p| p.commands.join(" "))
                                .collect::<Vec<_>>()
                                .join(" · "),
                        ),
                    ];
                    let ids = plans.into_iter().map(|p| p.id).collect();
                    self.overlays.push(Overlay::Install {
                        title,
                        body,
                        then: crate::install::InstallThen::Packages(ids),
                    });
                    return keep;
                }
                if !m.confirmed {
                    m.message = format!(
                        "Remove {}? Enter confirms.",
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
                self.apply_packages(plans, true);
            }
            _ => {}
        }
        keep
    }

    /// Download built-in packages after the user confirmed with `[Y]`.
    pub(crate) fn install_packages(&mut self, ids: Vec<String>) {
        let plans: Vec<_> = self
            .desk
            .packages
            .catalog
            .iter()
            .take(BUILTINS.len())
            .filter(|p| ids.contains(&p.id))
            .cloned()
            .collect();
        if !plans.is_empty() {
            self.apply_packages(plans, false);
        }
    }

    fn apply_packages(&mut self, plans: Vec<Package>, deleting: bool) {
        let root = self.package_root().join("packages");
        let m = &mut self.desk.packages;
        m.marked.clear();
        m.message = format!(
            "{} {}…",
            if deleting { "Removing" } else { "Downloading" },
            plans
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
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

    /// Open the Libraries section (the Library & Package Manager window).
    pub(crate) fn show_libraries(&mut self) {
        let lib = matches!(&self.ws.active().content, crate::workspace::Content::Manager(m) if m.kind == crate::views::manager::ManagerKind::Libraries);
        self.overlays.retain(|o| !matches!(o, Overlay::Packages));
        if !lib {
            self.dispatch(lowlvl_core::keymap::Action::LibraryManager);
        }
    }

    /// Show a 3rd-party platform in the Boards Manager and ask before installing it.
    fn install_board_platform(&mut self, b: usize) {
        let Some(t) = crate::catalog::third_party().get(b) else {
            return;
        };
        let (id, url) = (t.id.clone(), t.url.clone());
        self.overlays.clear();
        self.dispatch(lowlvl_core::keymap::Action::BoardsManager);
        if let Some(m) = self.manager_mut("boards") {
            m.searching = true;
            m.query.set(&id);
            m.refresh();
            if let Some(i) = m.items.iter().position(|i| i.detail == id) {
                m.sel = i;
            }
        }
        self.ask_install(crate::views::manager::ItemAction::Index(url, id));
    }

    pub fn package_click(&mut self, x: u16, y: u16) {
        let h = self.screen.height;
        if h < 12 {
            return;
        }
        if let Some(&(_, n)) = self
            .desk
            .packages
            .switch_hits
            .iter()
            .find(|(r, _)| r.contains((x, y).into()))
        {
            if n == 1 {
                self.key_click(K::Char('1'));
            } else if n == 3 {
                self.open_rtos_manager(crate::rtos_ui::Panel::Catalog);
            }
            return;
        }
        if let Some(&(_, key)) = self
            .desk
            .packages
            .action_hits
            .iter()
            .find(|(r, _)| r.contains((x, y).into()))
        {
            self.key_click(if key == '\n' { K::Enter } else { K::Char(key) });
            return;
        }
        let m = &mut self.desk.packages;
        let split = self.screen.width * 43 / 100;
        if y == 2 && x < split && m.tool.is_none() {
            self.key_click(K::Char('/'));
            return;
        }
        m.details = x >= split;
        if y < LIST_TOP || x >= split || y >= h.saturating_sub(4) {
            return;
        }
        let row = ((y - LIST_TOP) / row_step(h)) as usize + m.offset(h);
        if let Some(i) = m.tool {
            if row < m.catalog[i].commands.len() {
                m.command = row;
                m.confirmed = false;
            }
        } else if row < m.rows().len() {
            if m.sel == row && x >= 6 {
                self.key_click(K::Enter);
                return;
            }
            m.sel = row;
            m.scroll = 0;
            m.confirmed = false;
            if x < 6 {
                self.key_click(K::Char(' '));
            }
        }
    }

    pub fn render_packages(&mut self, f: &mut Frame, a: Rect) {
        let p = self.pal.clone();
        let m = &mut self.desk.packages;
        if a.height < 12 {
            return;
        }
        let rect = |x, y, w, h| Rect::new(x, y, w, h).intersection(a);
        let split = a.width * 43 / 100;
        let width = a.width - split;
        let accent = p.fg(Slot::UiAccent);
        let block = |title: String, active: bool| {
            Block::bordered()
                .title(title)
                .border_style(p.border(active))
                .title_style(p.title(active))
                .style(p.base())
        };
        crate::hover::modal(f, a);
        f.render_widget(Block::default().style(p.base()), a);
        let (hits, x) = crate::catalog::switcher(f, rect(0, 1, a.width, 1), 2, &p);
        m.switch_hits = hits;
        f.render_widget(
            Paragraph::new(format!(
                "  [/] Search {}{}",
                m.query,
                if m.search { "▏" } else { "" }
            ))
            .style(accent),
            rect(x, 1, a.width.saturating_sub(x), 1),
        );
        f.render_widget(
            Paragraph::new(
                " Presets: [S] Student · [E] Firmware · [P] ARM/RISC-V Pro   [Space] Select   Tab / ←→ / 1 · 2 · 3 switch section",
            )
            .style(p.fg(Slot::UiMuted)),
            rect(0, 2, a.width, 1),
        );
        let rows = m.rows();
        let tool = m.tool.is_some();
        let bottom = a.height - 3;
        let footer = if tool {
            " [Enter] Run   [↑/↓] Command   [PgUp/PgDn] Scroll output                [Esc] Back"
        } else {
            " [Enter] Install / Open   [D] Remove   [Space] Select   [/] Search   [Esc] Back"
        };
        f.render_widget(
            Paragraph::new(footer).style(accent),
            rect(0, bottom, a.width, 1),
        );
        f.render_widget(
            Paragraph::new(&*m.message).style(p.fg(Slot::UiAccent2)),
            rect(0, bottom + 1, a.width, 1),
        );
        let label = if tool {
            " Commands ".into()
        } else {
            format!(" Packages ({}) ", rows.len())
        };
        f.render_widget(
            block(label, !m.details),
            rect(0, LIST_TOP - 1, split, bottom - LIST_TOP + 1),
        );
        let offset = m.offset(a.height);
        let step = row_step(a.height);
        let total = match m.tool {
            Some(i) => m.catalog[i].commands.len(),
            None => rows.len(),
        };
        let w = split.saturating_sub(4);
        for j in (offset..total).take(((bottom - LIST_TOP) / step) as usize) {
            let y = LIST_TOP + (j - offset) as u16 * step;
            crate::hover::item(rect(1, y, split.saturating_sub(2), step));
            let selected = j == if tool { m.command } else { m.sel };
            let st = p.row(selected, p.base());
            let mark = crate::widgets::mark(selected);
            if let Some(i) = m.tool {
                f.render_widget(
                    Paragraph::new(format!("{mark}{}", m.catalog[i].commands[j])).style(st),
                    rect(2, y, w, 1),
                );
                continue;
            }
            let (title, sub, badge, ok) = match rows[j] {
                Row::Pkg(idx) => {
                    let row = &m.catalog[idx];
                    let installed = m.installed.contains(&idx);
                    let tick = if m.marked.contains(&idx) { "x" } else { " " };
                    (
                        format!("[{tick}] {}", row.name),
                        format!(
                            "    [LOWLVL PKG] {} · {}",
                            row.category,
                            if row.ram_mb == 0 {
                                "on demand".into()
                            } else {
                                format!("{} MB", row.ram_mb)
                            }
                        ),
                        if installed {
                            "[INSTALLED]"
                        } else {
                            "[AVAILABLE]"
                        },
                        installed,
                    )
                }
                Row::Board(b) => {
                    let t = &crate::catalog::third_party()[b];
                    (
                        format!("    {}", t.name),
                        format!("    [3RD-PARTY] {} · {} boards", t.id, t.board_count),
                        "[BOARDS]",
                        false,
                    )
                }
            };
            let text = if step > 1 {
                format!("{mark}{title}\n  {sub}")
            } else {
                format!("{mark}{title}")
            };
            f.render_widget(Paragraph::new(text).style(st), rect(2, y, w, step.min(2)));
            if w > 28 {
                f.render_widget(
                    Paragraph::new(badge).style(p.row(
                        selected,
                        st.patch(p.fg(if ok { Slot::UiOk } else { Slot::UiMuted })),
                    )),
                    rect(split - 14, y, 11, 1),
                );
            }
        }
        m.action_hits.clear();
        let right = rect(split, LIST_TOP - 1, width, bottom - LIST_TOP + 1);
        if let Some(i) = m.tool {
            let pack = &m.catalog[i];
            f.render_widget(
                Paragraph::new(format!(
                    "\n {}\n\n > {} {}▏\n\n{}",
                    pack.usage, pack.commands[m.command], m.input, m.message
                ))
                .block(block(format!(" {} · Run ", pack.name), m.details))
                .wrap(Wrap { trim: false })
                .scroll((m.scroll, 0)),
                right,
            );
        } else if let Some(row) = rows.get(m.sel).copied() {
            let (meta, installed, actions): (_, _, &[(&str, char)]) = match row {
                Row::Pkg(i) => (
                    m.catalog[i].meta(),
                    m.installed
                        .contains(&i)
                        .then(|| m.catalog[i].version.clone()),
                    if m.installed.contains(&i) {
                        &[("[Enter] Open tool", '\n'), ("[D] Uninstall", 'd')]
                    } else {
                        &[("[Enter] Install", '\n'), ("[Space] Select", ' ')]
                    },
                ),
                Row::Board(b) => (
                    crate::catalog::third_party()[b].meta(),
                    None,
                    &[("[Enter] Install via Boards Manager", '\n')],
                ),
            };
            let outer = block(" Details ".into(), m.details);
            let inner = outer.inner(right);
            f.render_widget(outer, right);
            let lines = crate::catalog::details(&meta, installed.as_deref(), inner.width, &p);
            let room = inner.height.saturating_sub(2);
            m.scroll = m.scroll.min((lines.len() as u16).saturating_sub(room));
            f.render_widget(
                Paragraph::new(lines).scroll((m.scroll, 0)),
                Rect {
                    height: room,
                    ..inner
                },
            );
            let bar = Rect {
                y: inner.bottom().saturating_sub(1),
                height: 1,
                ..inner
            };
            m.action_hits = crate::catalog::action_bar(f, bar, actions, &p);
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
        self.marked == [2, 5, 7, 8].into()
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
