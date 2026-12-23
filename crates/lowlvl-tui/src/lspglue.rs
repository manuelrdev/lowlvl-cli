// SPDX-License-Identifier: Apache-2.0
//! Glue between editors and the clangd client: document sync (debounced),
//! `.ino` shadow mapping, diagnostics, completion, hover and definition.

use crate::app::App;
use crate::diag::{Origin, canon};
use crate::msg::AppEvent;
use crate::overlays::Overlay;
use lowlvl_core::config::LspMode;
use lowlvl_core::diag::Diagnostic;
use lowlvl_core::manifest::EnvKind;
use lowlvl_engine::arduino_cli::ArduinoCli;
use lowlvl_engine::ino_shadow::{self, LineMap};
use lowlvl_engine::lsp::{LspClient, LspEvent};
use lowlvl_engine::project::ProjectKind;
use lowlvl_engine::toolchain::host::{HostBuild, HostCompiler};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// (clangd path, sketch path + line map, text, version)
type DocPayload = (PathBuf, Option<(PathBuf, LineMap)>, String, i32);

const DEBOUNCE: Duration = Duration::from_millis(300);

struct OpenDoc {
    window: u64,
    /// Path sent to clangd (the shadow `.ino.cpp` for sketches).
    doc_path: PathBuf,
    /// For sketches: real `.ino` path and its line map.
    ino: Option<(PathBuf, LineMap)>,
}

pub struct LspState {
    client: LspClient,
    root: PathBuf,
    pub ready: bool,
    /// An RTOS project that was never built: clangd cannot find the kernel's
    /// headers yet, so its errors would be false.
    unbuilt: bool,
    /// `compile_commands.json` was missing when clangd started.
    no_database: bool,
    docs: Vec<OpenDoc>,
    pending: HashMap<u64, Instant>,
}

impl LspState {
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
}

fn is_ino(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "ino" || e == "pde")
}

fn is_c_like(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("c" | "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp" | "hxx" | "ino" | "pde")
    )
}

impl App {
    fn lsp_enabled(&self) -> Option<PathBuf> {
        if self.config.diagnostics.lsp == LspMode::Off {
            return None;
        }
        self.toolchains
            .as_ref()?
            .path("clangd")
            .map(Path::to_path_buf)
    }

    /// `Some(is RTOS)` when CMake or west has not written the project's
    /// `compile_commands.json` yet; `None` when it is there or not needed.
    pub(crate) fn missing_database(&self) -> Option<bool> {
        let project = self.project.as_ref()?;
        let (_, env) = project.env(self.env_name.as_deref())?;
        let dir = match env.kind {
            EnvKind::Cmake => lowlvl_engine::cpp::cmake_build_dir(
                &project.root,
                env.preset.as_deref().unwrap_or("debug"),
            ),
            EnvKind::West => project.root.join("build"),
            _ => return None,
        };
        let rtos = project
            .manifest
            .as_ref()
            .is_some_and(|m| m.project.rtos.is_some());
        (!dir.join("compile_commands.json").is_file()).then_some(rtos)
    }

    /// After a build: let clangd read the file that the build has written.
    pub(crate) fn lsp_after_build(&mut self) {
        if self.lsp.as_ref().is_some_and(|l| l.no_database) && self.missing_database().is_none() {
            self.lsp_restart();
        }
    }

    /// (Re)start clangd for the current project and environment.
    pub fn lsp_restart(&mut self) {
        if let Some(old) = self.lsp.take() {
            old.client.shutdown();
            for d in &old.docs {
                let p = d
                    .ino
                    .as_ref()
                    .map_or(d.doc_path.clone(), |(i, _)| i.clone());
                self.diags.clear_origin(&Origin::Lsp(canon(&p)));
            }
        }
        let Some(clangd) = self.lsp_enabled() else {
            return;
        };
        let Some(project) = self.project.clone() else {
            return;
        };
        let env = project.env(self.env_name.as_deref());
        match env {
            Some((name, e)) if e.kind == EnvKind::Host && project.kind != ProjectKind::Plain => {
                let dir = project.build_dir(&name);
                if let Some(tc) = &self.toolchains
                    && let Some(compiler) =
                        HostCompiler::pick(tc, e.compiler.as_deref().unwrap_or("auto"))
                {
                    let hb = HostBuild {
                        compiler,
                        sources: project.host_sources(&e),
                        output: dir.join("a.out"),
                        std: e.std.clone(),
                        flags: e.build_flags.clone(),
                        include_dirs: project.include_dirs(),
                    };
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = hb.write_compile_commands(&dir);
                }
                self.lsp_start(&clangd, &project.root, Some(dir), None);
            }
            Some((name, e)) if e.kind == EnvKind::Arduino => {
                let (Some(fqbn), Some(cli)) = (
                    e.fqbn.clone(),
                    self.toolchains
                        .as_ref()
                        .and_then(|t| t.path("arduino-cli"))
                        .map(Path::to_path_buf),
                ) else {
                    return; // without a board, clangd would only report missing Arduino.h
                };
                let build = project.build_dir(&name);
                let root = project.root.clone();
                let ino = root.join(format!("{}.ino", project.name));
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = async {
                        let db_path = ArduinoCli::new(&cli)
                            .compilation_database(&root, &fqbn, &build)
                            .await
                            .map_err(|e| e.to_string())?;
                        let shadow = ino_shadow::shadow_path(&root, &ino);
                        let dir = shadow
                            .parent()
                            .map(Path::to_path_buf)
                            .ok_or("bad shadow path")?;
                        tokio::task::spawn_blocking(move || {
                            ino_shadow::write_shadow_db(&db_path, &build, &root, &shadow)
                        })
                        .await
                        .map_err(|e| e.to_string())??;
                        Ok::<PathBuf, String>(dir)
                    }
                    .await;
                    let _ = tx.send(AppEvent::LspDbReady(r));
                });
            }
            _ => self.lsp_start(&clangd, &project.root, None, None),
        }
    }

    pub fn lsp_db_ready(&mut self, r: Result<PathBuf, String>) {
        match r {
            Ok(dir) => {
                let Some(clangd) = self.lsp_enabled() else {
                    return;
                };
                let Some(root) = self.project.as_ref().map(|p| p.root.clone()) else {
                    return;
                };
                // Let clangd query the Arduino cross-compilers for their system headers.
                let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                    .map(PathBuf::from);
                let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
                let qd = lowlvl_engine::toolchain::arduino_data_dir(home.as_deref(), &env)
                    .map(|d| format!("--query-driver={}", d.join("packages").join("**").display()));
                self.lsp_start(&clangd, &root, Some(dir), qd);
            }
            Err(e) => self.set_status(format!("clangd for sketches unavailable: {e}"), true),
        }
    }

    fn lsp_start(
        &mut self,
        clangd: &Path,
        root: &Path,
        cc_dir: Option<PathBuf>,
        query_driver: Option<String>,
    ) {
        let mut args = Vec::new();
        if let Some(d) = cc_dir {
            args.push(format!("--compile-commands-dir={}", d.display()));
        }
        args.extend(query_driver);
        let (etx, mut erx) = tokio::sync::mpsc::unbounded_channel();
        let app_tx = self.tx.clone();
        tokio::spawn(async move {
            while let Some(ev) = erx.recv().await {
                if app_tx.send(AppEvent::Lsp(ev)).is_err() {
                    break;
                }
            }
        });
        let missing = self.missing_database();
        match LspClient::start(clangd, root, &args, etx) {
            Ok(client) => {
                self.lsp = Some(LspState {
                    client,
                    root: root.to_path_buf(),
                    ready: false,
                    unbuilt: missing == Some(true),
                    no_database: missing.is_some(),
                    docs: Vec::new(),
                    pending: HashMap::new(),
                });
            }
            Err(e) => self.set_status(format!("clangd failed to start: {e}"), true),
        }
    }

    pub fn lsp_event(&mut self, ev: LspEvent) {
        match ev {
            LspEvent::Ready { .. } => {
                if let Some(l) = &mut self.lsp {
                    l.ready = true;
                }
                let ids: Vec<u64> = self
                    .ws
                    .windows()
                    .iter()
                    .filter(|w| w.content_path().is_some())
                    .map(|w| w.id)
                    .collect();
                for id in ids {
                    self.lsp_open(id);
                }
            }
            LspEvent::Diagnostics { path, diagnostics } => {
                let Some(l) = self.lsp.as_ref().filter(|l| !l.unbuilt) else {
                    return;
                };
                let mapped: Option<(PathBuf, Vec<Diagnostic>)> =
                    match l.docs.iter().find(|d| d.doc_path == path) {
                        Some(OpenDoc {
                            ino: Some((ino, map)),
                            ..
                        }) => {
                            let ino = ino.clone();
                            let v = diagnostics
                                .into_iter()
                                .filter_map(|mut d| {
                                    let span = d.span?;
                                    let line =
                                        map.to_sketch(span.line.saturating_sub(1) as usize)?;
                                    d.span = Some(lowlvl_core::diag::Span {
                                        line: line as u32 + 1,
                                        col: span.col,
                                    });
                                    d.path = Some(ino.clone());
                                    Some(d)
                                })
                                .collect();
                            Some((ino, v))
                        }
                        Some(_) => Some((path, diagnostics)),
                        None => None,
                    };
                if let Some((p, d)) = mapped {
                    self.diags.set(Origin::Lsp(canon(&p)), d, 0);
                }
            }
            LspEvent::Completion { items } => {
                if items.is_empty() {
                    self.set_status("no completions", false);
                    return;
                }
                let prefix = self.word_before_cursor();
                let lower = prefix.to_lowercase();
                let mut items: Vec<_> = items
                    .into_iter()
                    .filter(|i| i.insert.to_lowercase().starts_with(&lower))
                    .collect();
                items.truncate(100);
                if !items.is_empty() && self.overlays.is_empty() {
                    self.overlays.push(Overlay::Completion {
                        items,
                        sel: 0,
                        prefix,
                    });
                }
            }
            LspEvent::Hover { text } => {
                if !text.trim().is_empty() {
                    self.overlays.push(Overlay::Info {
                        title: "Hover".into(),
                        text,
                        scroll: 0,
                    });
                }
            }
            LspEvent::Definition { path, line, col } => {
                let (target, line) = self.unshadow(&path, line as usize);
                self.open_file(&target);
                if let Some(e) = self.active_editor() {
                    e.set_cursor_line_col(line, col as usize);
                }
            }
            LspEvent::Exited(reason) => {
                if self.lsp.take().is_some() {
                    self.set_status(format!("clangd stopped: {reason}"), true);
                }
            }
        }
    }

    fn unshadow(&self, path: &Path, line: usize) -> (PathBuf, usize) {
        if let Some(l) = &self.lsp
            && let Some(OpenDoc {
                ino: Some((ino, map)),
                ..
            }) = l.docs.iter().find(|d| d.doc_path == path)
        {
            return (ino.clone(), map.to_sketch(line).unwrap_or(0));
        }
        (path.to_path_buf(), line)
    }

    fn word_before_cursor(&mut self) -> String {
        let Some(e) = self.active_editor() else {
            return String::new();
        };
        let (l, c) = e.cursor_line_col();
        let line: Vec<char> = e.line(l).chars().take(c).collect();
        let start = line
            .iter()
            .rposition(|ch| !(ch.is_alphanumeric() || *ch == '_'))
            .map_or(0, |p| p + 1);
        line[start..].iter().collect()
    }

    /// Text + path to send for a window (shadow for sketches).
    fn doc_payload(&mut self, window: u64) -> Option<DocPayload> {
        let root = self.lsp.as_ref()?.root.clone();
        let e = self.editor_by_id(window)?;
        let path = e.path.clone()?;
        if !is_c_like(&path) || !path.starts_with(&root) && !path.starts_with(canon(&root)) {
            return None;
        }
        let version = e.version;
        if is_ino(&path) {
            let sh = ino_shadow::build(&e.text());
            let doc = ino_shadow::shadow_path(&root, &path);
            if let Some(dir) = doc.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&doc, &sh.text);
            Some((doc, Some((path, sh.map)), sh.text, version))
        } else {
            Some((path, None, e.text(), version))
        }
    }

    pub fn lsp_open(&mut self, window: u64) {
        if !self.lsp.as_ref().is_some_and(|l| l.ready) {
            return;
        }
        let Some((doc, ino, text, version)) = self.doc_payload(window) else {
            return;
        };
        let Some(l) = &mut self.lsp else { return };
        if l.docs.iter().any(|d| d.window == window) {
            return;
        }
        l.client.did_open(&doc, version, &text);
        l.docs.push(OpenDoc {
            window,
            doc_path: doc,
            ino,
        });
    }

    pub fn lsp_changed(&mut self, window: u64) {
        if let Some(l) = &mut self.lsp
            && l.docs.iter().any(|d| d.window == window)
        {
            l.pending.insert(window, Instant::now());
        }
    }

    /// Send debounced changes (all of them when `force`).
    pub fn lsp_flush(&mut self, force: bool) {
        let due: Vec<u64> = match &self.lsp {
            Some(l) => l
                .pending
                .iter()
                .filter(|(_, t)| force || t.elapsed() >= DEBOUNCE)
                .map(|(w, _)| *w)
                .collect(),
            None => return,
        };
        for w in due {
            if let Some(l) = &mut self.lsp {
                l.pending.remove(&w);
            }
            let Some((doc, ino, text, version)) = self.doc_payload(w) else {
                continue;
            };
            if let Some(l) = &mut self.lsp {
                l.client.did_change(&doc, version, &text);
                if let Some(d) = l.docs.iter_mut().find(|d| d.window == w) {
                    d.ino = ino;
                }
            }
        }
    }

    pub fn lsp_saved(&mut self, window: u64) {
        self.lsp_flush(true);
        if let Some(l) = &self.lsp
            && let Some(d) = l.docs.iter().find(|d| d.window == window)
        {
            l.client.did_save(&d.doc_path);
        }
    }

    pub fn lsp_close(&mut self, window: u64) {
        let Some(l) = &mut self.lsp else { return };
        if let Some(i) = l.docs.iter().position(|d| d.window == window) {
            let d = l.docs.remove(i);
            l.client.did_close(&d.doc_path);
            l.pending.remove(&window);
            let p = d.ino.map_or(d.doc_path, |(p, _)| p);
            self.diags.clear_origin(&Origin::Lsp(canon(&p)));
        }
    }

    /// Mapped (doc path, line, col) for the active editor's cursor.
    fn lsp_position(&mut self) -> Option<(LspClient, PathBuf, u32, u32)> {
        let window = self.ws.active().id;
        self.lsp_flush(true);
        let (line, col) = self.active_editor()?.cursor_line_col();
        let l = self.lsp.as_ref().filter(|l| l.ready)?;
        let d = l.docs.iter().find(|d| d.window == window)?;
        let line = d.ino.as_ref().map_or(line, |(_, m)| m.to_shadow(line));
        Some((
            l.client.clone(),
            d.doc_path.clone(),
            line as u32,
            col as u32,
        ))
    }

    fn lsp_unavailable(&mut self) {
        let why = if self.lsp_enabled().is_none() {
            "clangd is not installed or is turned off in Preferences"
        } else {
            "clangd is not ready for this file yet"
        };
        self.set_status(why, true);
    }

    pub fn lsp_complete(&mut self) {
        match self.lsp_position() {
            Some((c, p, l, col)) => c.completion(&p, l, col),
            None => self.lsp_unavailable(),
        }
    }

    pub fn lsp_hover(&mut self) {
        match self.lsp_position() {
            Some((c, p, l, col)) => c.hover(&p, l, col),
            None => self.lsp_unavailable(),
        }
    }

    pub fn lsp_definition(&mut self) {
        match self.lsp_position() {
            Some((c, p, l, col)) => c.definition(&p, l, col),
            None => self.lsp_unavailable(),
        }
    }

    pub fn lsp_shutdown(&mut self) {
        if let Some(l) = self.lsp.take() {
            l.client.shutdown();
        }
    }
}
