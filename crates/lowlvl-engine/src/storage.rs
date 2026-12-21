// SPDX-License-Identifier: Apache-2.0
//! Storage analyzer and pruner for Arduino data folders.
//!
//! arduino-cli keeps every downloaded archive in `staging/` forever, leaves
//! older platform versions and their toolchains behind after upgrades, and
//! `esp32:esp32` installs precompiled SDKs for nine chips plus both Xtensa
//! and RISC-V compilers. Together that is how a four-board setup reaches tens
//! of gigabytes. [`scan`] measures all of it without changing anything;
//! [`delete`] removes one entry, and only inside the folder it was found in.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// An Arduino data folder (`directories.data` of arduino-cli).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub path: PathBuf,
    pub label: String,
    /// Shared with the Arduino IDE (the default `Arduino15` folder), not
    /// lowlvl-cli's own. Only download caches are cleaned there by default.
    pub shared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// Installer archives in `staging/` (and `tmp/`).
    Staging,
    /// Older platform versions and toolchains nothing installed uses.
    OldVersions,
    /// Platforms none of My Boards (or recent projects) need.
    UnusedPlatforms,
    /// ESP32 chip SDKs and compilers none of My Boards use.
    UnusedChips,
    /// Build caches, temporary example builds and old logs.
    Caches,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::Staging,
        Category::OldVersions,
        Category::UnusedPlatforms,
        Category::UnusedChips,
        Category::Caches,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Category::Staging => "Installer archives (staging/)",
            Category::OldVersions => "Older core & tool versions",
            Category::UnusedPlatforms => "Platforms none of My Boards use",
            Category::UnusedChips => "ESP32 chip SDKs & compilers not in My Boards",
            Category::Caches => "Build caches, temp builds & old logs",
        }
    }
    /// The command-line flag that selects this category.
    pub fn flag(self) -> &'static str {
        match self {
            Category::Staging => "staging",
            Category::OldVersions => "old-versions",
            Category::UnusedPlatforms => "unused-platforms",
            Category::UnusedChips => "unused-chips",
            Category::Caches => "caches",
        }
    }
    /// Safe without a second thought: archives and caches download or rebuild.
    pub fn default_on(self) -> bool {
        matches!(
            self,
            Category::Staging | Category::OldVersions | Category::Caches
        )
    }
    pub fn from_flag(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.flag() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub category: Category,
    /// Index into [`Report::roots`], or `None` for a cache folder.
    pub root: Option<usize>,
    pub path: PathBuf,
    pub bytes: u64,
    pub what: String,
    /// `vendor:arch@version` to reinstall if this was part of a kept platform.
    pub restore: Option<String>,
}

/// What a folder holds, for the analyzer's breakdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    pub label: String,
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub roots: Vec<Root>,
    /// Per root: total size and the biggest parts.
    pub usage: Vec<(u64, Vec<Usage>)>,
    pub entries: Vec<Entry>,
    /// Measured but never deleted here (for example a Rust `target/`).
    pub report_only: Vec<Usage>,
    pub caches: Vec<PathBuf>,
}

/// What must stay: platforms (`vendor:arch`) and ESP32 chips in use.
#[derive(Debug, Clone, Default)]
pub struct Keep {
    pub platforms: BTreeSet<String>,
    pub chips: BTreeSet<String>,
}

impl Report {
    pub fn total(&self) -> u64 {
        self.usage.iter().map(|(t, _)| t).sum()
    }
    pub fn bytes(&self, cat: Category, shared: bool) -> u64 {
        self.selected(&[cat], shared).map(|e| e.bytes).sum()
    }
    /// Entries in `cats`. Shared roots contribute only staging archives and
    /// caches unless `shared` is set.
    pub fn selected<'a>(
        &'a self,
        cats: &'a [Category],
        shared: bool,
    ) -> impl Iterator<Item = &'a Entry> + 'a {
        self.entries.iter().filter(move |e| {
            cats.contains(&e.category)
                && (shared
                    || e.category == Category::Staging
                    || e.root.is_none_or(|r| !self.roots[r].shared))
        })
    }
    /// Platforms whose chip SDKs or compilers would be removed (to reinstall later).
    pub fn restores(&self, cats: &[Category], shared: bool) -> BTreeSet<String> {
        self.selected(cats, shared)
            .filter_map(|e| e.restore.clone())
            .collect()
    }
}

/// Size on disk: allocated blocks on Unix, file length elsewhere. Symlinks are
/// counted as links and never followed.
pub fn dir_size(path: &Path) -> u64 {
    fn size(m: &std::fs::Metadata) -> u64 {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            m.blocks() * 512
        }
        #[cfg(not(unix))]
        {
            m.len()
        }
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return size(&meta);
    }
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                total += size(&m);
            }
        }
    }
    total
}

fn children(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn subdirs(p: &Path) -> Vec<(String, PathBuf)> {
    children(p)
        .into_iter()
        .filter(|c| {
            std::fs::symlink_metadata(c).is_ok_and(|m| m.is_dir()) && c.file_name().is_some()
        })
        .map(|c| (c.file_name().unwrap().to_string_lossy().into_owned(), c))
        .filter(|(n, _)| !n.starts_with('.'))
        .collect()
}

/// Compare versions like `3.3.12` < `4.0.0` and `2.0.17-arduino.5` < `2.0.18`.
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| -> Vec<(u64, String)> {
        s.split(['.', '-', '_', '+'])
            .map(|p| {
                let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
                (digits.parse().unwrap_or(0), p[digits.len()..].to_string())
            })
            .collect()
    };
    parts(a).cmp(&parts(b))
}

#[derive(Debug, Clone)]
struct Platform {
    id: String,
    version: String,
    path: PathBuf,
    /// `(packager, tool, version)`; `None` when `installed.json` is missing.
    deps: Option<Vec<(String, String, String)>>,
}

fn read_deps(dir: &Path) -> Option<Vec<(String, String, String)>> {
    let file = dir.join("installed.json");
    if std::fs::metadata(&file).ok()?.len() > 32 * 1024 * 1024 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let mut out = Vec::new();
    // Other packages may be listed only for their tools (no `platforms`).
    for pkg in v.get("packages")?.as_array()? {
        for plat in pkg
            .get("platforms")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
        {
            for t in plat
                .get("toolsDependencies")
                .and_then(|t| t.as_array())
                .into_iter()
                .flatten()
            {
                let s = |k: &str| t.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                out.push((s("packager"), s("name"), s("version")));
            }
        }
    }
    Some(out)
}

fn platforms(root: &Path) -> Vec<Platform> {
    let mut out = Vec::new();
    for (vendor, vdir) in subdirs(&root.join("packages")) {
        for (arch, adir) in subdirs(&vdir.join("hardware")) {
            for (version, path) in subdirs(&adir) {
                out.push(Platform {
                    id: format!("{vendor}:{arch}"),
                    deps: read_deps(&path),
                    version,
                    path,
                });
            }
        }
    }
    out
}

/// `esp32s3-libs` → `esp32s3`; `esp32p4_es-libs` → `esp32p4`; `esp32-libs` → `esp32`.
fn chip_of_libs(tool: &str) -> Option<String> {
    let chip = tool.strip_suffix("-libs")?;
    if !chip.starts_with("esp32") || chip == "esp32-arduino" {
        return None;
    }
    Some(chip.trim_end_matches("_es").to_string())
}

/// Which CPU a compiler or debugger tool targets, if it is one.
fn toolchain_arch(tool: &str) -> Option<&'static str> {
    if tool == "esp-x32" || tool.starts_with("xtensa-") || tool == "esp32ulp-elf" {
        Some("xtensa")
    } else if tool == "esp-rv32" || tool.starts_with("riscv32-esp") {
        Some("riscv")
    } else {
        None
    }
}

fn arch_of_chip(chip: &str) -> &'static str {
    match chip {
        "esp32" | "esp32s2" | "esp32s3" => "xtensa",
        _ => "riscv",
    }
}

/// Measure `roots` and list what can go. Nothing is changed.
pub fn scan(roots: &[Root], caches: &[PathBuf], keep: &Keep) -> Report {
    let mut report = Report {
        roots: roots.to_vec(),
        caches: caches.to_vec(),
        ..Default::default()
    };
    for (ri, root) in roots.iter().enumerate() {
        let mut parts = Vec::new();
        for (label, rel) in [
            ("Installer archives", "staging"),
            ("Board cores & toolchains", "packages"),
            ("Libraries", "libraries"),
            ("Temporary files", "tmp"),
        ] {
            let path = root.path.join(rel);
            let bytes = dir_size(&path);
            if bytes > 0 {
                parts.push(Usage {
                    label: label.into(),
                    path,
                    bytes,
                });
            }
        }
        let total = dir_size(&root.path);
        report.usage.push((total, parts));
        let mut push = |category, path: PathBuf, what: String, restore: Option<String>| {
            let bytes = dir_size(&path);
            if bytes > 0 {
                report.entries.push(Entry {
                    category,
                    root: Some(ri),
                    path,
                    bytes,
                    what,
                    restore,
                });
            }
        };
        for sub in ["staging/packages", "staging/libraries", "tmp"] {
            for c in children(&root.path.join(sub)) {
                let name = c
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                push(Category::Staging, c, format!("{sub}/{name}"), None);
            }
        }

        let all = platforms(&root.path);
        let mut newest: BTreeMap<&str, &Platform> = BTreeMap::new();
        for p in &all {
            let e = newest.entry(p.id.as_str()).or_insert(p);
            if version_cmp(&p.version, &e.version).is_gt() {
                *e = p;
            }
        }
        let mut unused = BTreeSet::new();
        let mut kept = Vec::new();
        for p in &all {
            if !std::ptr::eq(newest[p.id.as_str()], p) {
                push(
                    Category::OldVersions,
                    p.path.clone(),
                    format!(
                        "{} {} (newer {} installed)",
                        p.id,
                        p.version,
                        newest[p.id.as_str()].version
                    ),
                    None,
                );
            } else if !keep.platforms.is_empty()
                && !keep.platforms.contains(&p.id)
                && !p.id.starts_with("builtin:")
            {
                unused.insert(p.path.clone());
                push(
                    Category::UnusedPlatforms,
                    p.path.clone(),
                    format!("{} {} (no board in My Boards uses it)", p.id, p.version),
                    None,
                );
            } else {
                kept.push(p);
            }
        }

        // Chip SDKs and compilers inside the kept esp32:esp32 platform.
        let mut pruned_tools = BTreeSet::new();
        let arches: BTreeSet<&str> = keep.chips.iter().map(|c| arch_of_chip(c)).collect();
        for p in kept.iter().filter(|p| p.id == "esp32:esp32") {
            let Some(deps) = &p.deps else { continue };
            if keep.chips.is_empty() {
                continue;
            }
            let restore = Some(format!("{}@{}", p.id, p.version));
            for (packager, tool, version) in deps {
                let dir = root
                    .path
                    .join("packages")
                    .join(packager)
                    .join("tools")
                    .join(tool)
                    .join(version);
                if let Some(chip) = chip_of_libs(tool) {
                    if !keep.chips.contains(&chip) {
                        pruned_tools.insert(dir.clone());
                        push(
                            Category::UnusedChips,
                            dir,
                            format!("{chip} SDK ({tool} {version})"),
                            restore.clone(),
                        );
                    }
                } else if tool == "esp32-arduino-libs" {
                    for (chip, sub) in subdirs(&dir) {
                        if chip.starts_with("esp32") && !keep.chips.contains(&chip) {
                            push(
                                Category::UnusedChips,
                                sub,
                                format!("{chip} SDK ({tool} {version})"),
                                restore.clone(),
                            );
                        }
                    }
                } else if let Some(arch) = toolchain_arch(tool)
                    && !arches.contains(arch)
                {
                    pruned_tools.insert(dir.clone());
                    push(
                        Category::UnusedChips,
                        dir,
                        format!("{arch} compiler ({tool} {version})"),
                        restore.clone(),
                    );
                }
            }
        }

        // Tools nothing kept depends on. Without every installed.json we
        // cannot know what is used, so leave tools alone.
        if all.iter().all(|p| p.deps.is_some()) {
            let mut used = BTreeSet::new();
            let mut by_unused = BTreeSet::new();
            for p in &all {
                for (packager, tool, version) in p.deps.iter().flatten() {
                    let key = (packager.clone(), tool.clone(), version.clone());
                    if kept.iter().any(|k| std::ptr::eq(*k, p)) {
                        used.insert(key);
                    } else if unused.contains(&p.path) {
                        by_unused.insert(key);
                    }
                }
            }
            for (packager, pdir) in subdirs(&root.path.join("packages")) {
                if packager == "builtin" {
                    continue;
                }
                for (tool, tdir) in subdirs(&pdir.join("tools")) {
                    for (version, vdir) in subdirs(&tdir) {
                        let key = (packager.clone(), tool.clone(), version.clone());
                        if used.contains(&key) || pruned_tools.contains(&vdir) {
                            continue;
                        }
                        let category = if by_unused.contains(&key) {
                            Category::UnusedPlatforms
                        } else {
                            Category::OldVersions
                        };
                        push(
                            category,
                            vdir,
                            format!("{packager}/{tool} {version} (unused tool)"),
                            None,
                        );
                    }
                }
            }
        }
    }
    for dir in caches {
        for c in children(dir) {
            let bytes = dir_size(&c);
            if bytes > 0 {
                report.entries.push(Entry {
                    category: Category::Caches,
                    root: None,
                    what: c.display().to_string(),
                    path: c,
                    bytes,
                    restore: None,
                });
            }
        }
    }
    report
}

/// A Rust `target/` directory in `start` or one of its parents (measured only).
pub fn dev_target(start: &Path) -> Option<Usage> {
    start.ancestors().take(5).find_map(|d| {
        let t = d.join("target");
        (d.join("Cargo.toml").is_file() && t.is_dir()).then(|| Usage {
            label: "Rust build output (report only)".into(),
            bytes: dir_size(&t),
            path: t,
        })
    })
}

/// Whether any version of `vendor:arch` is installed in `data`.
pub fn platform_installed(data: &Path, platform: &str) -> bool {
    let Some((v, a)) = platform.split_once(':') else {
        return false;
    };
    !subdirs(&data.join("packages").join(v).join("hardware").join(a)).is_empty()
}

/// Installed size of a platform: its cores plus the tools it depends on.
pub fn platform_footprint(data: &Path, platform: &str) -> u64 {
    let Some((v, a)) = platform.split_once(':') else {
        return 0;
    };
    let hw = data.join("packages").join(v).join("hardware").join(a);
    let mut total = dir_size(&hw);
    let mut seen = BTreeSet::new();
    for (_, dir) in subdirs(&hw) {
        for (p, t, ver) in read_deps(&dir).into_iter().flatten() {
            let tool = data
                .join("packages")
                .join(p)
                .join("tools")
                .join(t)
                .join(ver);
            if seen.insert(tool.clone()) {
                total += dir_size(&tool);
            }
        }
    }
    total
}

/// Whether the SDK for an ESP32 chip is present (in either the per-chip
/// `esp32<chip>-libs` tools or the older `esp32-arduino-libs/<ver>/<chip>`).
pub fn chip_installed(data: &Path, chip: &str) -> bool {
    let tools = data.join("packages/esp32/tools");
    if !subdirs(&tools.join(format!("{chip}-libs"))).is_empty() {
        return true;
    }
    let old = tools.join("esp32-arduino-libs");
    if subdirs(&old).iter().any(|(_, d)| d.join(chip).is_dir()) {
        return true;
    }
    // Neither layout is installed (older cores bundle the SDK): not pruned.
    let split = subdirs(&tools)
        .iter()
        .any(|(n, _)| n.starts_with("esp32") && n.ends_with("-libs"));
    !(split || old.is_dir())
}

/// Download size of a platform and its tools for this computer, from the
/// package indexes arduino-cli already downloaded. `None` if not listed.
pub fn download_size(data: &Path, platform: &str) -> Option<u64> {
    let (vendor, arch) = platform.split_once(':')?;
    let host_ok = |h: &str| -> bool {
        let h = h.to_ascii_lowercase();
        let os = if cfg!(target_os = "macos") {
            h.contains("apple-darwin")
        } else if cfg!(windows) {
            h.contains("mingw") || h.contains("windows")
        } else {
            h.contains("linux")
        };
        let arm = cfg!(target_arch = "aarch64");
        os && if arm {
            h.starts_with("arm64") || h.starts_with("aarch64") || cfg!(target_os = "macos")
        } else {
            h.starts_with("x86_64") || h.starts_with("i686") || h.starts_with("i386")
        }
    };
    let size = |v: &serde_json::Value| -> u64 {
        v.get("size")
            .and_then(|s| {
                s.as_str()
                    .map(str::to_owned)
                    .or_else(|| s.as_u64().map(|n| n.to_string()))
            })
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    };
    let mut indexes = Vec::new();
    for c in children(data) {
        let name = c.file_name()?.to_string_lossy().into_owned();
        if name.starts_with("package_")
            && name.ends_with("index.json")
            && std::fs::metadata(&c).is_ok_and(|m| m.len() < 64 * 1024 * 1024)
            && let Ok(bytes) = std::fs::read(&c)
            && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes)
        {
            indexes.push(v);
        }
    }
    let packages: Vec<&serde_json::Value> = indexes
        .iter()
        .filter_map(|v| v.get("packages")?.as_array())
        .flatten()
        .collect();
    let best = packages
        .iter()
        .filter(|p| p.get("name").and_then(|n| n.as_str()) == Some(vendor))
        .filter_map(|p| p.get("platforms")?.as_array())
        .flatten()
        .filter(|p| p.get("architecture").and_then(|a| a.as_str()) == Some(arch))
        .max_by(|a, b| {
            let v = |x: &serde_json::Value| {
                x.get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            };
            version_cmp(&v(a), &v(b))
        })?;
    let mut total = size(best);
    for d in best
        .get("toolsDependencies")
        .and_then(|t| t.as_array())
        .into_iter()
        .flatten()
    {
        let get = |k: &str| d.get(k).and_then(|x| x.as_str()).unwrap_or("");
        let tool = packages
            .iter()
            .filter(|p| p.get("name").and_then(|n| n.as_str()) == Some(get("packager")))
            .filter_map(|p| p.get("tools")?.as_array())
            .flatten()
            .find(|t| {
                t.get("name").and_then(|x| x.as_str()) == Some(get("name"))
                    && t.get("version").and_then(|x| x.as_str()) == Some(get("version"))
            });
        if let Some(sys) = tool
            .and_then(|t| t.get("systems")?.as_array())
            .and_then(|s| {
                s.iter()
                    .find(|s| s.get("host").and_then(|h| h.as_str()).is_some_and(host_ok))
            })
        {
            total += size(sys);
        }
    }
    Some(total)
}

/// Remove one entry. Refuses anything outside the root or cache folder the
/// scan found it in, the folder itself, and paths that resolve elsewhere.
pub fn delete(report: &Report, e: &Entry) -> std::io::Result<u64> {
    let base = match e.root {
        Some(r) => report
            .roots
            .get(r)
            .map(|r| r.path.clone())
            .ok_or_else(|| std::io::Error::other("unknown root"))?,
        None => report
            .caches
            .iter()
            .find(|c| e.path.parent() == Some(c.as_path()))
            .cloned()
            .ok_or_else(|| std::io::Error::other("not in a cache folder"))?,
    };
    let base = base.canonicalize()?;
    let meta = std::fs::symlink_metadata(&e.path)?;
    let parent = e
        .path
        .parent()
        .ok_or_else(|| std::io::Error::other("no parent"))?
        .canonicalize()?;
    let target = parent.join(e.path.file_name().unwrap_or_default());
    if !parent.starts_with(&base) || target == base || e.path.file_name().is_none() {
        return Err(std::io::Error::other(format!(
            "refusing to delete {} outside {}",
            e.path.display(),
            base.display()
        )));
    }
    if meta.is_dir() {
        std::fs::remove_dir_all(&target)?;
    } else {
        std::fs::remove_file(&target)?;
    }
    Ok(e.bytes)
}

/// Default Arduino data folder used by the Arduino IDE and a plain arduino-cli.
pub fn arduino15() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .map(PathBuf::from)?;
    let p = if cfg!(target_os = "macos") {
        home.join("Library/Arduino15")
    } else if cfg!(windows) {
        home.join("Arduino15")
    } else {
        home.join(".arduino15")
    };
    p.is_dir().then_some(p)
}

/// arduino-cli's compile cache and temporary sketch builds.
pub fn build_caches() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let tmp = std::env::temp_dir();
    for d in ["arduino", "arduino-sketches", "arduino-core-cache"] {
        v.push(tmp.join(d));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        v.push(if cfg!(target_os = "macos") {
            home.join("Library/Caches/arduino")
        } else {
            home.join(".cache/arduino")
        });
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        v.push(l.join("arduino"));
    }
    v.retain(|p| p.is_dir());
    v
}

/// Platforms whose chip SDKs were pruned, so a new board can restore them.
pub fn record_pruned(path: &Path, add: &BTreeSet<String>) -> std::io::Result<()> {
    let mut all = pruned(path);
    all.extend(add.iter().cloned());
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let body: String = all.iter().map(|p| format!("\"{p}\",\n")).collect();
    std::fs::write(
        path,
        format!("# Reinstall these to restore removed chip SDKs.\nplatforms = [\n{body}]\n"),
    )
}

pub fn pruned(path: &Path) -> BTreeSet<String> {
    #[derive(serde::Deserialize)]
    struct F {
        platforms: Vec<String>,
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| toml::from_str::<F>(&s).ok())
        .map(|f| {
            f.platforms
                .into_iter()
                .filter(|p| {
                    p.len() < 128
                        && p.chars().all(|c| {
                            c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-' | '.' | '@')
                        })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn forget_pruned(path: &Path, platform: &str) {
    let mut all = pruned(path);
    let id = platform.split('@').next().unwrap_or(platform);
    all.retain(|p| p.split('@').next() != Some(id));
    let _ = std::fs::remove_file(path);
    if !all.is_empty() {
        let _ = record_pruned(path, &all);
    }
}

/// `1536 MB` → `1.5 GB`.
pub fn human(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} KB", b / 1e3)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(p: &Path, bytes: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![7u8; bytes]).unwrap();
    }

    fn platform(root: &Path, id: &str, version: &str, deps: &[(&str, &str, &str)]) {
        let (v, a) = id.split_once(':').unwrap();
        let dir = root
            .join("packages")
            .join(v)
            .join("hardware")
            .join(a)
            .join(version);
        file(&dir.join("platform.txt"), 9000);
        let deps: Vec<_> = deps
            .iter()
            .map(|(p, n, v)| serde_json::json!({"packager": p, "name": n, "version": v}))
            .collect();
        // Real files also list the tool packagers, without `platforms`.
        let j = serde_json::json!({"packages":[
            {"name":v,"platforms":[{"architecture":a,"version":version,"toolsDependencies":deps}]},
            {"name":"arduino","tools":[]}
        ]});
        std::fs::write(dir.join("installed.json"), j.to_string()).unwrap();
        for (p, n, ver) in deps.iter().map(|d| {
            (
                d["packager"].as_str().unwrap().to_owned(),
                d["name"].as_str().unwrap().to_owned(),
                d["version"].as_str().unwrap().to_owned(),
            )
        }) {
            let t = root
                .join("packages")
                .join(p)
                .join("tools")
                .join(&n)
                .join(ver);
            if n == "esp32-arduino-libs" {
                for chip in ["esp32", "esp32s3", "esp32c6", "esp32p4"] {
                    file(&t.join(chip).join("lib.a"), 20000);
                }
            } else {
                file(&t.join("bin"), 30000);
            }
        }
    }

    fn fixture() -> (tempfile::TempDir, Vec<Root>) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("arduino-data");
        file(&root.join("staging/packages/esp32-core-4.0.0.zip"), 50000);
        file(&root.join("staging/libraries/FastLED-3.9.zip"), 4000);
        let esp_new = [
            ("esp32", "esp-x32", "2601"),
            ("esp32", "esp-rv32", "2601"),
            ("esp32", "esp32s3-libs", "4.0.0"),
            ("esp32", "esp32c6-libs", "4.0.0"),
            ("esp32", "esp32p4-libs", "4.0.0"),
            ("esp32", "esp32p4_es-libs", "4.0.0"),
            ("esp32", "esp32-libs", "4.0.0"),
            ("esp32", "esptool_py", "5.3.1"),
        ];
        platform(&root, "esp32:esp32", "4.0.0", &esp_new);
        platform(
            &root,
            "esp32:esp32",
            "3.3.12",
            &[
                ("esp32", "esp-x32", "2512"),
                ("esp32", "esptool_py", "5.3.1"),
            ],
        );
        platform(
            &root,
            "arduino:avr",
            "1.8.8",
            &[("arduino", "avr-gcc", "7.3.0")],
        );
        platform(
            &root,
            "arduino:esp32",
            "2.0.18",
            &[("arduino", "xtensa-esp32-elf-gcc", "esp-2021r2")],
        );
        file(
            &root.join("packages/builtin/tools/serial-discovery/1.4.1/bin"),
            3000,
        );
        // A leftover nobody references.
        file(
            &root.join("packages/esp32/tools/openocd-esp32/v0.12.0-2023/bin"),
            5000,
        );
        let roots = vec![Root {
            path: root,
            label: "lowlvl-cli".into(),
            shared: false,
        }];
        (d, roots)
    }

    fn keep() -> Keep {
        Keep {
            platforms: ["esp32:esp32", "arduino:avr"].map(String::from).into(),
            chips: ["esp32s3", "esp32c6"].map(String::from).into(),
        }
    }

    fn whats(r: &Report, c: Category) -> Vec<String> {
        r.entries
            .iter()
            .filter(|e| e.category == c)
            .map(|e| e.what.clone())
            .collect()
    }

    #[test]
    fn dry_run_finds_every_category_and_changes_nothing() {
        let (d, roots) = fixture();
        let before = dir_size(d.path());
        let r = scan(&roots, &[], &keep());
        assert_eq!(dir_size(d.path()), before, "scan must not change anything");
        assert_eq!(whats(&r, Category::Staging).len(), 2);
        let old = whats(&r, Category::OldVersions);
        assert!(
            old.iter().any(|w| w.starts_with("esp32:esp32 3.3.12")),
            "{old:?}"
        );
        assert!(old.iter().any(|w| w.contains("esp-x32 2512")), "{old:?}");
        assert!(old.iter().any(|w| w.contains("openocd-esp32")), "{old:?}");
        let unused = whats(&r, Category::UnusedPlatforms);
        assert!(unused.iter().any(|w| w.starts_with("arduino:esp32 2.0.18")));
        assert!(unused.iter().any(|w| w.contains("xtensa-esp32-elf-gcc")));
        let chips = whats(&r, Category::UnusedChips);
        assert_eq!(chips.len(), 3, "{chips:?}");
        assert!(
            chips
                .iter()
                .any(|w| w.starts_with("esp32p4 SDK (esp32p4-libs"))
        );
        assert!(
            chips
                .iter()
                .any(|w| w.starts_with("esp32p4 SDK (esp32p4_es-libs"))
        );
        assert!(chips.iter().any(|w| w.starts_with("esp32 SDK (esp32-libs")));
        // S3 (Xtensa) and C6 (RISC-V) keep both compilers and their SDKs.
        for w in r.entries.iter().map(|e| &e.what) {
            assert!(
                !w.contains("esp32s3") && !w.contains("esp32c6") && !w.contains("2601"),
                "{w}"
            );
            assert!(!w.contains("builtin") && !w.contains("avr"), "{w}");
        }
        assert_eq!(
            r.restores(&[Category::UnusedChips], false),
            ["esp32:esp32@4.0.0".to_string()].into()
        );
        // Without My Boards nothing is called unused.
        let r = scan(&roots, &[], &Keep::default());
        assert!(whats(&r, Category::UnusedPlatforms).is_empty());
        assert!(whats(&r, Category::UnusedChips).is_empty());
    }

    #[test]
    fn s3_only_drops_the_riscv_compiler_and_old_layout_chips() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_path_buf();
        platform(
            &root,
            "esp32:esp32",
            "3.1.0",
            &[
                ("esp32", "esp32-arduino-libs", "idf-5.3"),
                ("esp32", "xtensa-esp-elf-gcc", "13.2"),
                ("esp32", "riscv32-esp-elf-gcc", "13.2"),
            ],
        );
        let roots = [Root {
            path: root,
            label: "x".into(),
            shared: false,
        }];
        let keep = Keep {
            platforms: ["esp32:esp32".to_string()].into(),
            chips: ["esp32s3".to_string()].into(),
        };
        let r = scan(&roots, &[], &keep);
        let mut chips = whats(&r, Category::UnusedChips);
        chips.sort();
        assert_eq!(
            chips,
            [
                "esp32 SDK (esp32-arduino-libs idf-5.3)",
                "esp32c6 SDK (esp32-arduino-libs idf-5.3)",
                "esp32p4 SDK (esp32-arduino-libs idf-5.3)",
                "riscv compiler (riscv32-esp-elf-gcc 13.2)",
            ]
        );
    }

    #[test]
    fn delete_reclaims_and_refuses_outside_paths() {
        let (d, roots) = fixture();
        let r = scan(&roots, &[], &keep());
        let before = dir_size(d.path());
        let mut freed = 0;
        for e in r.selected(&[Category::Staging, Category::UnusedChips], false) {
            freed += delete(&r, e).unwrap();
        }
        assert!(freed > 0 && dir_size(d.path()) < before);
        let again = scan(&roots, &[], &keep());
        assert!(whats(&again, Category::Staging).is_empty());
        assert!(whats(&again, Category::UnusedChips).is_empty());
        assert!(
            roots[0]
                .path
                .join("packages/esp32/tools/esp32s3-libs/4.0.0")
                .is_dir()
        );
        // A path that escapes the root, or the root itself, is refused.
        let outside = d.path().join("keep-me.txt");
        file(&outside, 10);
        for path in [
            outside.clone(),
            roots[0].path.clone(),
            roots[0].path.join("../keep-me.txt"),
        ] {
            let e = Entry {
                category: Category::Staging,
                root: Some(0),
                path,
                bytes: 1,
                what: String::new(),
                restore: None,
            };
            assert!(delete(&r, &e).is_err());
        }
        assert!(outside.exists());
    }

    #[test]
    fn shared_roots_only_offer_archives_by_default() {
        let (_d, mut roots) = fixture();
        roots[0].shared = true;
        let r = scan(&roots, &[], &keep());
        let cats: BTreeSet<_> = r
            .selected(&Category::ALL, false)
            .map(|e| e.category)
            .collect();
        assert_eq!(cats, [Category::Staging].into());
        assert!(r.selected(&Category::ALL, true).count() > 2);
    }

    #[test]
    fn footprint_chip_presence_and_download_size() {
        let (_d, roots) = fixture();
        let data = &roots[0].path;
        assert!(platform_installed(data, "esp32:esp32"));
        assert!(!platform_installed(data, "arduino:renesas_uno"));
        assert!(platform_footprint(data, "esp32:esp32") > platform_footprint(data, "arduino:avr"));
        assert!(chip_installed(data, "esp32s3") && !chip_installed(data, "esp32h2"));
        let host = if cfg!(target_os = "macos") {
            "arm64-apple-darwin"
        } else if cfg!(windows) {
            "x86_64-mingw32"
        } else if cfg!(target_arch = "aarch64") {
            "aarch64-linux-gnu"
        } else {
            "x86_64-pc-linux-gnu"
        };
        let index = serde_json::json!({"packages": [{
            "name": "arduino",
            "platforms": [
                {"architecture": "avr", "version": "1.8.6", "size": "100"},
                {"architecture": "avr", "version": "1.8.10", "size": "4000000",
                 "toolsDependencies": [{"packager": "arduino", "name": "avr-gcc", "version": "7.3.0"}]}
            ],
            "tools": [{"name": "avr-gcc", "version": "7.3.0", "systems": [
                {"host": "other-unknown-os", "size": "1"},
                {"host": host, "size": "31000000"}
            ]}]
        }]});
        std::fs::write(data.join("package_index.json"), index.to_string()).unwrap();
        assert_eq!(download_size(data, "arduino:avr"), Some(35_000_000));
        assert_eq!(download_size(data, "esp32:esp32"), None);
    }

    #[test]
    fn versions_pruned_record_and_human() {
        use std::cmp::Ordering::*;
        assert_eq!(version_cmp("3.3.12", "4.0.0"), Less);
        assert_eq!(version_cmp("2.0.17-arduino.5", "2.0.18"), Less);
        assert_eq!(version_cmp("1.10.0", "1.9.9"), Greater);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("pruned.toml");
        record_pruned(&p, &["esp32:esp32@4.0.0".to_string()].into()).unwrap();
        assert_eq!(pruned(&p), ["esp32:esp32@4.0.0".to_string()].into());
        forget_pruned(&p, "esp32:esp32");
        assert!(pruned(&p).is_empty());
        assert_eq!(human(3_900_000_000), "3.9 GB");
        assert_eq!(human(212_000_000), "212 MB");
    }
}
