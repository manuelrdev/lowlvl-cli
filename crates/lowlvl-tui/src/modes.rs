// SPDX-License-Identifier: Apache-2.0
//! Project modes (Arduino | C/C++ | RTOS): the Code Studio `[Mode: …]`
//! badge, its picker, and the New Project wizard.
//!
//! The mode comes from `lowlvl.toml` (`[project] mode`/`rtos`), else from
//! `.lowlvl/mode` (an override for sketches and loose files, which have no
//! manifest), else it is inferred from the files.

use crate::app::App;
use crate::overlays::{Overlay, PickerKind, PromptKind};
use crate::widgets::LineInput;
use lowlvl_core::project_mode::{self, ModeInfo, ProjectMode, RtosKind, STANDARDS};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a computed mode is reused before the files are looked at again.
const CACHE_FOR: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct ModeCache(std::cell::RefCell<Option<(PathBuf, Instant, ModeInfo)>>);

impl ModeCache {
    pub fn clear(&self) {
        self.0.borrow_mut().take();
    }
}

/// `.lowlvl/mode` holds `arduino`, `cpp` or `rtos:<os>`.
pub fn override_path(root: &Path) -> PathBuf {
    root.join(".lowlvl").join("mode")
}

/// Parse a mode value (`arduino`, `cpp`, `rtos:zephyr`, `auto`).
pub fn parse_value(v: &str) -> Option<(ProjectMode, Option<RtosKind>)> {
    match v.trim() {
        "arduino" => Some((ProjectMode::Arduino, None)),
        "cpp" => Some((ProjectMode::Cpp, None)),
        r => {
            let os = r.strip_prefix("rtos:")?;
            Some((ProjectMode::Rtos, Some(RtosKind::from_id(os)?)))
        }
    }
}

/// Mode of the project at `root`, given its manifest.
pub fn resolve(
    root: &Path,
    manifest: Option<&lowlvl_core::manifest::Manifest>,
    env: Option<&lowlvl_core::manifest::Env>,
) -> ModeInfo {
    let mut info = project_mode::infer(root);
    let explicit = manifest
        .and_then(|m| m.project.mode.map(|mode| (mode, m.project.rtos)))
        .or_else(|| {
            std::fs::read_to_string(override_path(root))
                .ok()
                .and_then(|s| parse_value(&s))
        });
    if let Some((mode, rtos)) = explicit {
        info.mode = mode;
        info.inferred = false;
        if mode == ProjectMode::Rtos {
            info.rtos = rtos.or(info.rtos).or(Some(RtosKind::Freertos));
        } else {
            info.rtos = None;
        }
    }
    if let Some(e) = env {
        if info.std.is_none() {
            info.std.clone_from(&e.std);
        }
        info.target = e.board.clone().or_else(|| {
            (e.kind == lowlvl_core::manifest::EnvKind::Cmake && info.mode == ProjectMode::Rtos)
                .then(|| "posix".to_string())
        });
    }
    if info.mode == ProjectMode::Rtos
        && info.target.is_none()
        && info.rtos == Some(RtosKind::Freertos)
        && info.cmake
    {
        info.target = Some(if cfg!(windows) { "win32" } else { "posix" }.into());
    }
    info
}

impl App {
    /// Mode of the open project (cached for a moment: drawn every frame).
    pub(crate) fn mode_info(&self) -> ModeInfo {
        let root = match self.ws.active().content_path() {
            Some(p)
                if self
                    .project
                    .as_ref()
                    .is_some_and(|pr| p.starts_with(&pr.root)) =>
            {
                self.project.as_ref().map(|p| p.root.clone())
            }
            Some(p) => p.parent().map(Path::to_path_buf),
            None => self.project.as_ref().map(|p| p.root.clone()),
        };
        let Some(root) = root else {
            return ModeInfo::default();
        };
        if let Some((r, at, info)) = &*self.desk.mode_cache.0.borrow()
            && *r == root
            && at.elapsed() < CACHE_FOR
        {
            return info.clone();
        }
        let project = self.project.as_ref().filter(|p| p.root == root);
        let env = project
            .and_then(|p| p.env(self.env_name.as_deref()))
            .map(|(_, e)| e);
        let mut info = resolve(
            &root,
            project.and_then(|p| p.manifest.as_ref()),
            env.as_ref(),
        );
        // A lone .c/.cpp file is C/C++ even inside a sketch folder.
        if info.inferred
            && let Some(ext) = self.ws.active().content_path().and_then(|p| {
                p.extension()
                    .map(|x| x.to_string_lossy().to_ascii_lowercase())
            })
            && matches!(ext.as_str(), "c" | "cc" | "cpp" | "cxx")
            && project.is_none_or(|p| p.kind == lowlvl_engine::project::ProjectKind::Plain)
        {
            info.mode = ProjectMode::Cpp;
        }
        *self.desk.mode_cache.0.borrow_mut() = Some((root, Instant::now(), info.clone()));
        info
    }

    pub(crate) fn open_mode_picker(&mut self) {
        let cur = self.mode_info();
        let mark = |on: bool| if on { "● " } else { "  " };
        let mut items = vec![
            (
                format!("{}Arduino", mark(cur.mode == ProjectMode::Arduino)),
                "sketch (.ino) · board over USB".to_string(),
                "arduino".to_string(),
            ),
            (
                format!("{}C / C++", mark(cur.mode == ProjectMode::Cpp)),
                "native program · single file or CMake · runs here".into(),
                "cpp".into(),
            ),
        ];
        for os in RtosKind::ALL {
            items.push((
                format!(
                    "{}RTOS · {}",
                    mark(cur.mode == ProjectMode::Rtos && cur.rtos == Some(os)),
                    os.label()
                ),
                os.license().to_string(),
                format!("rtos:{}", os.id()),
            ));
        }
        items.push((
            format!("{}Auto-detect from files", mark(cur.inferred)),
            "CMakeLists.txt → C/C++ · prj.conf → Zephyr · FreeRTOSConfig.h → FreeRTOS · .ino → Arduino".into(),
            "auto".into(),
        ));
        self.overlays.push(Overlay::Picker {
            title: format!(
                "Project Mode — now {}",
                cur.badge().trim_start_matches("Mode: ")
            ),
            input: LineInput::default(),
            items,
            sel: 0,
            kind: PickerKind::Mode,
        });
    }

    /// Persist a mode chosen in the picker.
    pub(crate) fn apply_mode(&mut self, value: &str) {
        let Some(root) = self.project.as_ref().map(|p| p.root.clone()).or_else(|| {
            self.ws
                .active()
                .content_path()
                .and_then(|p| p.parent().map(Path::to_path_buf))
        }) else {
            self.set_status("open a project or file first", true);
            return;
        };
        let parsed = parse_value(value);
        let manifest = root.join(lowlvl_core::manifest::MANIFEST_FILE);
        let result = if manifest.is_file() {
            std::fs::read_to_string(&manifest)
                .map_err(|e| e.to_string())
                .and_then(|text| {
                    let (mode, rtos) = match parsed {
                        Some((m, r)) => (Some(m), r),
                        None => (None, None),
                    };
                    let mode_id = mode.map(|m| match m {
                        ProjectMode::Arduino => "arduino",
                        ProjectMode::Cpp => "cpp",
                        ProjectMode::Rtos => "rtos",
                    });
                    let out = lowlvl_core::manifest::set_project_keys(
                        &text,
                        &[("mode", mode_id), ("rtos", rtos.map(RtosKind::id))],
                    );
                    lowlvl_core::manifest::Manifest::parse(&out)?;
                    {
                        let tmp = manifest.with_extension("toml.tmp");
                        std::fs::write(&tmp, out.as_bytes())
                            .and_then(|()| std::fs::rename(&tmp, &manifest))
                            .map_err(|e| {
                                let _ = std::fs::remove_file(&tmp);
                                e.to_string()
                            })
                    }
                })
                .map(|()| "lowlvl.toml")
        } else {
            let path = override_path(&root);
            if parsed.is_some() {
                std::fs::create_dir_all(root.join(".lowlvl"))
                    .and_then(|()| std::fs::write(&path, value))
                    .map_err(|e| e.to_string())
                    .map(|()| ".lowlvl/mode")
            } else {
                match std::fs::remove_file(&path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                    _ => Ok(".lowlvl/mode"),
                }
            }
        };
        match result {
            Ok(file) => {
                if let Ok(Some(m)) = lowlvl_core::manifest::Manifest::load(&root)
                    && let Some(p) = &mut self.project
                    && p.root == root
                {
                    p.manifest = Some(m);
                }
                self.desk.mode_cache.clear();
                let badge = self.mode_info().badge();
                self.set_status(format!("{badge} (saved in {file})"), false);
            }
            Err(e) => self.set_status(format!("could not save the mode: {e}"), true),
        }
        self.dirty = true;
    }

    /// New Project: Arduino sketch, C/C++ (CMake or one file) or RTOS.
    pub(crate) fn new_project_wizard(&mut self) {
        let items = vec![
            (
                "Arduino Sketch (.ino)".to_string(),
                "setup()/loop() for a board over USB".to_string(),
                "arduino".to_string(),
            ),
            (
                "C / C++ Project (Native · CMake)".into(),
                "C17/C23 or C++17/20/23 · CMakePresets · clangd · debugger".into(),
                "cmake".into(),
            ),
            (
                "C / C++ single folder (no CMake)".into(),
                "src/, include/, test/ and lowlvl.toml · host compiler".into(),
                "plain".into(),
            ),
            (
                "RTOS Project (FreeRTOS · Zephyr · QNX · VxWorks)".into(),
                "target board or simulator from the RTOS catalog".into(),
                "rtos".into(),
            ),
        ];
        self.overlays.push(Overlay::Picker {
            title: "New Project".into(),
            input: LineInput::default(),
            items,
            sel: 0,
            kind: PickerKind::NewKind,
        });
    }

    pub(crate) fn wizard_pick(&mut self, kind: PickerKind, value: String) {
        let base = lowlvl_engine::project::sketchbook_dir();
        match kind {
            PickerKind::NewKind => match value.as_str() {
                "arduino" => self.dispatch(lowlvl_core::keymap::Action::NewSketch),
                "plain" => self.prompt(
                    "New C/C++ Project",
                    "",
                    PromptKind::NewProject,
                    format!(
                        "created in {} (src/, include/, test/, lowlvl.toml)",
                        base.display()
                    ),
                ),
                "cmake" => {
                    let items = STANDARDS
                        .iter()
                        .map(|s| {
                            let detail = if s.starts_with("c++") {
                                "C++ · CMake + Ninja"
                            } else {
                                "C · CMake + Ninja"
                            };
                            (
                                project_mode::pretty_std(s),
                                detail.to_string(),
                                (*s).to_string(),
                            )
                        })
                        .collect();
                    self.overlays.push(Overlay::Picker {
                        title: "C / C++ standard".into(),
                        input: LineInput::default(),
                        items,
                        sel: 3,
                        kind: PickerKind::NewStd,
                    });
                }
                _ => {
                    let items = RtosKind::ALL
                        .iter()
                        .map(|os| {
                            (
                                os.label().to_string(),
                                os.license().to_string(),
                                os.id().to_string(),
                            )
                        })
                        .collect();
                    self.overlays.push(Overlay::Picker {
                        title: "RTOS".into(),
                        input: LineInput::default(),
                        items,
                        sel: 0,
                        kind: PickerKind::NewRtos,
                    });
                }
            },
            PickerKind::NewStd => self.prompt(
                &format!(
                    "New {} CMake project — name",
                    project_mode::pretty_std(&value)
                ),
                "",
                PromptKind::NewCmake { std: value },
                format!(
                    "created in {} (CMakeLists.txt, CMakePresets.json, src/)",
                    base.display()
                ),
            ),
            PickerKind::NewRtos => {
                let Some(os) = RtosKind::from_id(&value) else {
                    return;
                };
                let items = self.rtos_board_items(os);
                self.overlays.push(Overlay::Picker {
                    title: format!(
                        "{} target — My Boards first · MMU boards only for QNX/VxWorks",
                        os.short()
                    ),
                    input: LineInput::default(),
                    items,
                    sel: 0,
                    kind: PickerKind::NewBoard(os),
                });
            }
            PickerKind::NewBoard(os) => {
                let cat = lowlvl_core::rtos::Catalog::bundled();
                let Some(b) = cat.get(&value) else { return };
                match b.eligibility(os) {
                    lowlvl_core::rtos::Eligibility::No(why) => {
                        self.overlays.push(Overlay::Info {
                            title: format!("{} cannot run {}", b.name, os.label()),
                            text: why,
                            scroll: 0,
                        });
                        return;
                    }
                    lowlvl_core::rtos::Eligibility::Commercial(_)
                    | lowlvl_core::rtos::Eligibility::Yes(_) => {}
                }
                self.prompt(
                    &format!("New {} project for {} — name", os.short(), b.name),
                    "",
                    PromptKind::NewRtos {
                        os,
                        board: b.id.clone(),
                    },
                    format!("created in {}", base.display()),
                );
            }
            _ => {}
        }
    }

    /// Catalog rows for an RTOS: My Boards first, unusable boards last.
    pub(crate) fn rtos_board_items(&self, os: RtosKind) -> Vec<(String, String, String)> {
        let cat = lowlvl_core::rtos::Catalog::bundled();
        let mine: Vec<String> = self
            .my_boards()
            .boards
            .into_iter()
            .map(|b| b.fqbn)
            .collect();
        let is_mine = |b: &lowlvl_core::rtos::Board| {
            mine.iter()
                .any(|f| cat.by_fqbn(f).is_some_and(|m| m.id == b.id))
        };
        let mut rows: Vec<(u8, String, String, String)> = cat
            .boards
            .iter()
            .filter(|b| b.support(os).is_some() || os.needs_mmu())
            .map(|b| {
                let el = b.eligibility(os);
                let rank = match (&el, is_mine(b)) {
                    (lowlvl_core::rtos::Eligibility::No(_), _) => 3,
                    (_, true) => 0,
                    _ if b.kind == lowlvl_core::rtos::catalog::Kind::Sim => 1,
                    _ => 2,
                };
                let status = b.support(os).map_or("—", |s| s.status.label());
                let label = format!("{}{}", if is_mine(b) { "★ " } else { "" }, b.name);
                let detail = match el {
                    lowlvl_core::rtos::Eligibility::No(_) => format!("✕ no MMU · {}", b.cpu),
                    _ => format!("{status} · {} · {}", b.kind.label(), b.cpu),
                };
                (rank, label, detail, b.id.clone())
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        rows.into_iter().map(|(_, l, d, v)| (l, d, v)).collect()
    }

    pub(crate) fn create_cmake(&mut self, name: &str, std: &str) {
        let ninja = self
            .toolchains
            .as_ref()
            .is_some_and(|t| t.path("ninja").is_some())
            || !lowlvl_engine::cpp::portable_bins(&self.package_root()).is_empty();
        match lowlvl_engine::cpp::create_cmake_project(
            &lowlvl_engine::project::sketchbook_dir(),
            name,
            std,
            ninja,
        ) {
            Ok(main) => {
                self.overlays.retain(|o| !matches!(o, Overlay::Rtos));
                self.open_path(main);
                self.desk.mode_cache.clear();
                self.set_status(
                    "C/C++ project created · ▶ Run (Ctrl/Cmd+U) builds with CMake and runs it here",
                    false,
                );
            }
            Err(e) => self.set_status(e, true),
        }
    }

    pub(crate) fn create_rtos(&mut self, name: &str, os: RtosKind, board: &str) {
        let cat = lowlvl_core::rtos::Catalog::bundled();
        let Some(b) = cat.get(board) else { return };
        match lowlvl_engine::rtos::create_project(
            &lowlvl_engine::project::sketchbook_dir(),
            name,
            os,
            b,
            false,
        ) {
            Ok(main) => {
                self.overlays.retain(|o| !matches!(o, Overlay::Rtos));
                self.open_path(main);
                self.desk.mode_cache.clear();
                let next = match (os, self.sdk_ready(os)) {
                    (_, true) => "▶ Run builds it".to_string(),
                    (RtosKind::Freertos | RtosKind::Zephyr, false) => format!(
                        "install {} in the RTOS Manager (Opt/Alt+Shift+R) to build it",
                        os.short()
                    ),
                    _ => format!(
                        "set up the {} SDK in the RTOS Manager (Opt/Alt+Shift+R) to build it",
                        os.short()
                    ),
                };
                self.set_status(format!("{} project created · {next}", os.short()), false);
            }
            Err(e) => self.set_status(e, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_overrides() {
        assert_eq!(parse_value("cpp"), Some((ProjectMode::Cpp, None)));
        assert_eq!(
            parse_value("rtos:zephyr\n"),
            Some((ProjectMode::Rtos, Some(RtosKind::Zephyr)))
        );
        assert_eq!(parse_value("rtos:nope"), None);
        assert_eq!(parse_value("auto"), None);
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("demo.ino"), "void setup(){}").unwrap();
        assert_eq!(resolve(d.path(), None, None).mode, ProjectMode::Arduino);
        std::fs::create_dir_all(d.path().join(".lowlvl")).unwrap();
        std::fs::write(override_path(d.path()), "rtos:freertos").unwrap();
        let m = resolve(d.path(), None, None);
        assert_eq!(
            (m.mode, m.rtos, m.inferred),
            (ProjectMode::Rtos, Some(RtosKind::Freertos), false)
        );
        std::fs::write(
            d.path().join("CMakeLists.txt"),
            "set(CMAKE_CXX_STANDARD 20)\nadd_executable(a a.cpp)\n",
        )
        .unwrap();
        std::fs::remove_file(override_path(d.path())).unwrap();
        let m = resolve(d.path(), None, None);
        assert_eq!(m.badge(), "Mode: C++20 · CMake");
        assert!(m.runs_without_board());
        // The manifest wins over the files.
        let man = lowlvl_core::manifest::Manifest::parse(
            "[project]\nname = \"a\"\nmode = \"rtos\"\nrtos = \"zephyr\"\n[env.main]\nkind = \"west\"\nboard = \"xiao_esp32c6/esp32c6/hpcore\"\n",
        )
        .unwrap();
        let env = man.env.get("main").cloned();
        let m = resolve(d.path(), Some(&man), env.as_ref());
        assert_eq!(m.badge(), "Mode: Zephyr · xiao_esp32c6");
        assert!(!m.runs_without_board());
    }
}
