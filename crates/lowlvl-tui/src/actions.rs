// SPDX-License-Identifier: Apache-2.0
//! Action dispatch, overlay key handling, file/project operations,
//! preferences and theme management.

use crate::app::{App, ExternalCmd};
use crate::diag::{Origin, canon};
use crate::editor::{Editor, FindState};
use crate::input::{has_alt, has_control};
use crate::msg::{AppEvent, FollowUp, JobOutcome, ManagerMsg};
use crate::overlays::{ConfirmKind, CreatorState, Overlay, PickerKind, PromptKind};
use crate::style::Palette;
use crate::views::manager::{ItemAction, ManagerKind, ManagerView};
use crate::views::output::{LineKind, OutputView};
use crate::widgets::{InputResult, LineInput};
use crate::workspace::{Content, OpenError, WindowKey};
use lowlvl_core::config::{DiagnosticStyle, LspMode};
use lowlvl_core::keymap::Action;
use lowlvl_core::manifest::pio::{PioIni, translate};
use lowlvl_core::manifest::{LibrarySpec, MANIFEST_FILE};
use lowlvl_core::paths::slugify;
use lowlvl_core::theme::{Color, Slot, SlotStyle, Theme};
use lowlvl_engine::arduino_cli::{ArduinoCli, BOARD_PRESETS};
use lowlvl_engine::project::{self, Project, ProjectKind};
use lowlvl_engine::toolchain::which_in;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};

type ManagerUpdate = Box<dyn FnOnce(&mut ManagerView)>;

const ABOUT: &str = "lowlvl-cli — ultra-lightweight terminal IDE for Arduino and C/C++

Copyright Emanuel Ramos. Licensed under the Apache License, Version 2.0.

DISCLAIMER: This software is provided \"AS IS\", WITHOUT WARRANTY OF ANY KIND, express or
implied. The authors are not liable for bricked microcontrollers, hardware damage, electrical
hazards or data loss. Intended strictly for lawful educational, hobbyist, research and
engineering use; the authors do not endorse or support illegal activity.

Third-party tools (arduino-cli GPL-3.0, GCC toolchains GPL-3.0 with runtime exception,
clangd/clang-format/clang-tidy Apache-2.0 WITH LLVM-exception, cppcheck GPL-3.0,
PlatformIO Core Apache-2.0) are never bundled or linked: lowlvl-cli only runs them as
separate programs when you have installed them. See THIRD_PARTY_LICENSES.md.

Theme palettes: Gruvbox, Catppuccin, Dracula, Nord and Solarized are MIT-licensed by
their authors. \"Arduino\" is a trademark of Arduino SA; lowlvl-cli is not affiliated.";

pub fn expand_home(s: &str) -> PathBuf {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
        return home.join(rest);
    }
    if s == "~" {
        return std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
    }
    PathBuf::from(s)
}

/// Find the system "open" helper (Finder / Explorer / xdg-open).
pub fn opener() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(PathBuf::from("/usr/bin/open"))
    } else if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        Some(root.join("explorer.exe"))
    } else {
        which_in("xdg-open", std::env::var_os("PATH").as_deref(), &[])
    }
}

impl App {
    pub fn save_config(&mut self) {
        let Some(p) = &self.paths else { return };
        if let Err(e) = self.config.save(&p.config_file()) {
            self.set_status(format!("could not save config: {e}"), true);
        }
    }

    pub fn apply_theme(&mut self, theme: &Theme) {
        self.pal = Palette::new(theme.for_depth(self.depth));
    }

    pub fn apply_theme_name(&mut self, name: &str) {
        let (t, _) = self.registry.resolve(name);
        self.apply_theme(&t);
    }

    fn cli(&mut self) -> Option<ArduinoCli> {
        match self.toolchains.as_ref().and_then(|t| t.path("arduino-cli")) {
            Some(p) => Some(ArduinoCli::new(p)),
            None => {
                let hint = if self.toolchains.is_none() {
                    "still detecting toolchains…"
                } else {
                    "arduino-cli not found — see Environment Doctor for the install command"
                };
                self.set_status(hint, true);
                None
            }
        }
    }

    // ---- dispatch --------------------------------------------------------

    pub fn dispatch(&mut self, a: Action) {
        use Action::*;
        match a {
            FocusWindow(n) => self.workspace_tab(n),
            NextWindow => self.ws.next(),
            PrevWindow => self.ws.prev(),
            CloseWindow => self.close_active(),
            CommandPalette => self.overlays.push(Overlay::Palette {
                input: LineInput::default(),
                sel: 0,
            }),
            NewSketch => self.untitled(crate::builtins::EXAMPLES[0].3),
            OpenExample => self.examples(),
            NewProject => self.new_project_wizard(),
            ProjectMode => self.open_mode_picker(),
            RtosManager => self.open_rtos_manager(crate::rtos_ui::Panel::Catalog),
            CircuitSimulator => self.open_simulator(),
            CppToolchain => self.open_cpp_toolchain(),
            ToggleBreakpoint => self.toggle_breakpoint_here(),
            DebugContinue => self.debug_command(lowlvl_engine::debug::Command::Continue),
            DebugStepOver => self.debug_command(lowlvl_engine::debug::Command::StepOver),
            DebugStepInto => self.debug_command(lowlvl_engine::debug::Command::StepInto),
            DebugStepOut => self.debug_command(lowlvl_engine::debug::Command::StepOut),
            DebugStop => self.debug_command(lowlvl_engine::debug::Command::Stop),
            AddWatch => {
                if let Some(d) = &mut self.desk.debug {
                    d.watch_input = Some(LineInput::default());
                } else {
                    self.set_status("start a debug session first (Opt/Alt+F5)", true);
                }
            }
            NewFile => {
                let dir = self
                    .project
                    .as_ref()
                    .map(|p| p.root.clone())
                    .or_else(|| std::env::current_dir().ok())
                    .unwrap_or_default();
                let default = format!("{}/", dir.display());
                self.prompt(
                    "New File",
                    &default,
                    PromptKind::NewFile,
                    ".c .cpp .h .hpp .ino — templates included".into(),
                );
            }
            ImportPio => {
                let dir = std::env::current_dir()
                    .map(|d| format!("{}/", d.display()))
                    .unwrap_or_default();
                self.prompt(
                    "Import platformio.ini from folder",
                    &dir,
                    PromptKind::ImportPio,
                    "writes lowlvl.toml next to platformio.ini".into(),
                );
            }
            NewCloudSketch => self.open_url(
                "https://app.arduino.cc/sketches",
                "Opened Arduino Cloud in your browser (cloud sketches are not synced locally)",
            ),
            Open => {
                let start = self
                    .project
                    .as_ref()
                    .map(|p| p.root.clone())
                    .unwrap_or_else(project::sketchbook_dir);
                self.prompt(
                    "Open file or folder",
                    &format!("{}/", start.display()),
                    PromptKind::Open,
                    "~ is your home folder".into(),
                );
            }
            Save => self.save_active(false),
            SaveAs => self.saving(false),
            ArchiveSketch => match &self.project {
                Some(p) => match project::archive(p) {
                    Ok(z) => self.set_status(format!("archived to {}", z.display()), false),
                    Err(e) => self.set_status(e, true),
                },
                None => self.set_status("open a project first", true),
            },
            ShowSketchFolder => {
                if let Some(root) = self.project.as_ref().map(|p| p.root.clone()) {
                    self.open_url(&root.display().to_string(), "opened project folder");
                } else {
                    self.set_status("open a project first", true);
                }
            }
            BugReport => self.overlays.push(Overlay::Info {
                title: "Support · Local bug report".into(),
                text: crate::support::bug_report()
                    .unwrap_or_else(|err| format!("Cannot create report: {err}")),
                scroll: 0,
            }),
            CycleTelemetry => {
                self.pref_change(13, 1);
                self.set_status(
                    format!("CPU / RAM: {:?}", self.config.telemetry_style),
                    false,
                );
            }
            Preferences => self.settings(0),
            Quit => self.request_quit(),
            Undo | Redo => {
                let id = self.ws.active().id;
                if let Some(e) = self.active_editor() {
                    let ok = if a == Undo { e.undo() } else { e.redo() };
                    if ok {
                        self.lsp_changed(id);
                    }
                }
            }
            Find | Replace => {
                if let Some(e) = self.active_editor() {
                    let query = e
                        .selected_text()
                        .filter(|t| !t.contains('\n'))
                        .unwrap_or_else(|| {
                            e.find.as_ref().map(|f| f.query.clone()).unwrap_or_default()
                        });
                    let mut fs = e.find.take().unwrap_or_default();
                    fs.query = query;
                    fs.replace_mode = a == Replace;
                    fs.field = 0;
                    e.find = Some(FindState { ..fs });
                }
            }
            GotoLine => self.prompt("Go to line", "", PromptKind::GotoLine, String::new()),
            ToggleComment => {
                let id = self.ws.active().id;
                if let Some(e) = self.active_editor() {
                    e.toggle_comment();
                    self.lsp_changed(id);
                }
            }
            AutoFormat => self.format_active(false),
            ExternalEditor => self.external_editor(),
            Verify => self.build(crate::jobs::Intent::Verify),
            Upload => self.build(crate::jobs::Intent::Upload),
            UploadProgrammer => self.prompt(
                "Upload using programmer",
                "",
                PromptKind::Programmer { burn: false },
                "e.g. usbasp, avrisp, arduinoasisp, atmel_ice".into(),
            ),
            ExportBinary => self.build(crate::jobs::Intent::Export),
            BurnBootloader => self.prompt(
                "Burn bootloader with programmer",
                "",
                PromptKind::Programmer { burn: true },
                "e.g. usbasp, avrisp, arduinoasisp".into(),
            ),
            CancelJob => self.cancel_job(),
            Debug => self.build(crate::jobs::Intent::Debug),
            SerialMonitor => self.open_serial(false),
            SerialPlotter => self.open_serial(true),
            MemoryInspector => self.memory_inspector(),
            CheckUpdates => self.check_updates(false),
            Reference => self.set_status(
                "the offline Arduino & C/C++ reference arrives in Phase 5",
                false,
            ),
            LibraryManager => self.open_manager(ManagerKind::Libraries),
            BoardsManager => self.open_manager(ManagerKind::Boards),
            SelectBoardPort => self.open_board_picker(),
            SelectPort => self.open_port_picker(),
            BoardInfo => self.board_info(),
            ReloadBoards => self.reload_boards(),
            CodeCheck => self.code_check(),
            RunTests => self.run_tests(),
            Doctor => self.run_doctor(),
            GuidedLearning => self.open_lessons(),
            ThemePicker => {
                let names = self.theme_names();
                let sel = names
                    .iter()
                    .position(|n| *n == self.pal.theme.name)
                    .unwrap_or(0);
                self.overlays.push(Overlay::ThemePicker {
                    sel,
                    first_run: false,
                    custom: None,
                    previous: self.pal.theme.name.clone(),
                });
            }
            ThemeCreator => self.open_creator(self.pal.theme.clone()),
            ThemeDownload => self.prompt(
                "Download theme",
                "",
                PromptKind::ThemeDownload,
                "registry name (e.g. tokyo-night) or https:// URL to a .toml (max 64 KiB)".into(),
            ),
            KeyHelp => {
                let mut text =
                    String::from("All actions can be remapped in config.toml under [keys].\n\n");
                text.push_str(&crate::keybindings::labels(crate::sections::HELP.into()));
                for act in Action::all() {
                    text.push_str(&format!("{:<34} {}\n", act.title(), self.keymap.hint(act)));
                }
                text.push_str(crate::platform_hint("\nEditor: Primary+A select all · Primary+C/X/V copy/cut/paste · Shift+arrows select · Primary+arrows word · Tab/Shift+Tab indent\n").as_ref());
                self.overlays.push(Overlay::Info {
                    title: "Keyboard Shortcuts".into(),
                    text: crate::keybindings::labels(format!(
                        "{text}\nEsc: Back · 2×Esc: Close → Home · Alt+L: Link A ↔ B"
                    )),
                    scroll: 0,
                });
            }
            About => self.overlays.push(Overlay::Info {
                title: format!("About lowlvl-cli {}", env!("CARGO_PKG_VERSION")),
                text: format!(
                    "{ABOUT}\nTerminal: {}\n{} · {}\nHome: {}\nZero telemetry · manual updates",
                    crate::terminal_env::name(),
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                    self.package_root().display()
                ),
                scroll: 0,
            }),
            NextDiagnostic | PrevDiagnostic => {
                if self.diags.step(a == NextDiagnostic).is_some() {
                    self.jump_to_current_diag();
                    self.banner_armed = true;
                } else {
                    self.set_status("no problems", false);
                }
            }
            ToggleDiagnosticsDrawer => {
                if !self.diags.drawer_open {
                    self.diags.drawer_open = true;
                    self.diags.drawer_focused = true;
                } else if !self.diags.drawer_focused {
                    self.diags.drawer_focused = true;
                } else {
                    self.diags.drawer_open = false;
                    self.diags.drawer_focused = false;
                }
            }
            Complete => self.lsp_complete(),
            GotoDefinition => self.lsp_definition(),
            Hover => self.lsp_hover(),
        }
    }

    pub(crate) fn prompt(&mut self, title: &str, initial: &str, kind: PromptKind, hint: String) {
        self.overlays.push(Overlay::Prompt {
            title: title.into(),
            input: LineInput::new(initial),
            kind,
            hint,
        });
    }

    pub(crate) fn open_url(&mut self, target: &str, ok: &str) {
        let Some(op) = opener() else {
            self.set_status("no system opener found (install xdg-utils)", true);
            return;
        };
        let cmd = lowlvl_engine::proc::ToolCommand::new(op)
            .arg(target)
            .timeout(std::time::Duration::from_secs(10));
        tokio::spawn(async move {
            let _ = cmd.run().await;
        });
        self.set_status(ok, false);
    }

    // ---- windows & files ---------------------------------------------------

    pub fn open_window(&mut self, key: WindowKey, content: Content) -> Option<u64> {
        match self.ws.open(key, content) {
            Ok(i) => Some(self.ws.windows()[i].id),
            Err(OpenError::Full) => {
                self.set_status("No free slots — save or close a tab first", true);
                None
            }
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        let path = if path.is_absolute() {
            path
        } else {
            std::env::current_dir().unwrap_or_default().join(path)
        };
        if !path.exists() {
            self.set_status(format!("{} does not exist", path.display()), true);
            return;
        }
        if path.is_dir()
            && path.join("platformio.ini").is_file()
            && !path.join(MANIFEST_FILE).is_file()
        {
            self.overlays.push(Overlay::Confirm {
                title: "PlatformIO project".into(),
                body: "This folder has platformio.ini but no lowlvl.toml.\nImport it now? (y = translate to lowlvl.toml, n = open as-is and build with `pio`)".into(),
                kind: ConfirmKind::ImportPio(path),
            });
            return;
        }
        match Project::detect(&path) {
            Ok((proj, file)) => {
                let changed = self.project.as_ref().is_none_or(|p| p.root != proj.root);
                let root = proj.root.display().to_string();
                self.config.push_recent(&root);
                self.save_config();
                if changed {
                    self.env_name = proj.env(None).map(|(n, _)| n);
                    self.project = Some(proj);
                    self.diags.clear_origin(&Origin::Build);
                    self.diags.clear_origin(&Origin::Check);
                    self.lsp_restart();
                }
                if let Some(f) = file {
                    self.open_file(&f);
                } else {
                    self.set_status(format!("opened {root} (no sources yet)"), false);
                }
            }
            Err(e) => self.set_status(e, true),
        }
    }

    pub fn open_file(&mut self, path: &Path) {
        let path = canon(path);
        if let Some(i) = self.ws.index_of(&WindowKey::File(path.clone())) {
            self.ws.focus(i + 1);
            return;
        }
        match Editor::open(&path) {
            Ok(mut e) => {
                e.tab_width = usize::from(self.config.editor.tab_width);
                e.insert_spaces = self.config.editor.insert_spaces;
                let ro = e.read_only;
                if let Some(id) =
                    self.open_window(WindowKey::File(path.clone()), Content::Editor(Box::new(e)))
                {
                    self.lsp_open(id);
                    if ro {
                        self.set_status("opened read-only: file is not valid UTF-8", true);
                    }
                }
                if self
                    .project
                    .as_ref()
                    .is_none_or(|p| !path.starts_with(&p.root))
                {
                    // A file outside the current project switches project context.
                    if let Ok((proj, _)) = Project::detect(&path) {
                        self.env_name = proj.env(None).map(|(n, _)| n);
                        self.selected_port = None;
                        self.project = Some(proj);
                        self.lsp_restart();
                    }
                }
            }
            Err(e) => self.set_status(e, true),
        }
    }

    pub fn save_active(&mut self, skip_format: bool) {
        if self.active_editor().is_some_and(|e| e.path.is_none()) {
            self.saving(false);
            return;
        }
        let id = self.ws.active().id;
        if !skip_format
            && self.config.editor.format_on_save
            && self
                .toolchains
                .as_ref()
                .is_some_and(|t| t.get("clang-format").is_some())
        {
            self.format_active(true);
            return;
        }
        let Some(e) = self.active_editor() else {
            return;
        };
        if e.path.is_none() {
            self.dispatch(Action::SaveAs);
            return;
        }
        match e.save(None) {
            Ok(p) => {
                self.set_status(format!("saved {}", p.display()), false);
                self.lsp_saved(id);
                if let Err(e) = self.sync_header(&p) {
                    self.set_status(e, true);
                }
            }
            Err(err) => self.set_status(err, true),
        }
    }

    /// Save every dirty editor that belongs to the current project.
    pub fn save_project_files(&mut self) -> Result<(), String> {
        let root = self.project.as_ref().map(|p| p.root.clone());
        let mut errors = Vec::new();
        for w in self.ws.windows_mut() {
            if let Content::Editor(e) = &mut w.content
                && e.is_dirty()
                && e.path
                    .as_ref()
                    .is_some_and(|p| root.as_ref().is_none_or(|r| p.starts_with(r)))
                && let Err(err) = e.save(None)
            {
                errors.push(err);
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }

    fn close_active(&mut self) {
        let idx = self.ws.active_index();
        if idx == 0 {
            // Home is never closed, and closing it never quits: a strict no-op.
            return;
        }
        let w = &self.ws.windows()[idx];
        if w.content.is_dirty() {
            let id = w.id;
            let title = w.content.title();
            self.overlays.push(Overlay::Confirm {
                title: "Unsaved changes".into(),
                body: format!(
                    "Save changes to {}?\ny = save and close · n = discard and close",
                    title.trim_end_matches('●')
                ),
                kind: ConfirmKind::CloseDirty(id),
            });
            return;
        }
        self.close_index(idx);
    }

    pub(crate) fn close_index(&mut self, idx: usize) {
        self.close_window_at(idx, true);
    }
    pub(crate) fn close_window_at(&mut self, idx: usize, stay: bool) {
        let id = self.ws.windows()[idx].id;
        if let Some(job) = &self.job
            && self.ws.windows()[idx].key == job.window
        {
            self.cancel_job();
        }
        self.lsp_close(id);
        let editor = matches!(self.ws.windows()[idx].content, Content::Editor(_));
        self.ws.close(idx);
        self.release_unused_ports();
        if editor && stay {
            let tabs = self.editor_tabs();
            if let Some(i) = tabs.iter().find(|i| **i >= idx).or(tabs.last()) {
                self.ws.focus(i + 1);
                self.switch_context();
            } else {
                self.untitled(crate::builtins::EXAMPLES[0].3);
            }
        } else {
            self.ws.focus(1);
        }
    }

    fn request_quit(&mut self) {
        let dirty = self.ws.dirty_windows();
        if dirty.is_empty() {
            self.quit = true;
            return;
        }
        let names: Vec<String> = dirty
            .iter()
            .map(|&i| self.ws.windows()[i].content.title())
            .collect();
        self.overlays.push(Overlay::Confirm {
            title: "Quit with unsaved changes?".into(),
            body: format!(
                "{}\ny = save all and quit · n = quit without saving",
                names.join(", ")
            ),
            kind: ConfirmKind::QuitDirty,
        });
    }

    pub fn jump_to_current_diag(&mut self) {
        let Some(d) = self.diags.current().cloned() else {
            return;
        };
        let Some(path) = d.path.clone() else {
            self.set_status(format!("{}: {}", d.severity.label(), d.message), true);
            return;
        };
        if !path.is_file() {
            self.set_status(format!("{} is not a file on disk", path.display()), true);
            return;
        }
        self.open_file(&path);
        if let Some(span) = d.span
            && let Some(e) = self.active_editor()
        {
            e.set_cursor_line_col(
                span.line.saturating_sub(1) as usize,
                span.col.unwrap_or(1).saturating_sub(1) as usize,
            );
            let h = e.view_height.max(1);
            e.scroll_top = (span.line as usize).saturating_sub(h / 3 + 1);
        }
    }

    fn external_editor(&mut self) {
        let id = self.ws.active().id;
        let var = std::env::var(if std::env::var_os("VISUAL").is_some() {
            "VISUAL"
        } else {
            "EDITOR"
        })
        .unwrap_or_default();
        let var = if self.config.editor.external_editor.is_empty() {
            var
        } else {
            self.config.editor.external_editor.clone()
        };
        let parts = lowlvl_core::manifest::pio::split_flags(&var);
        let Some((prog, rest)) = parts.split_first() else {
            self.set_status(
                "set $EDITOR (or editor.external_editor in config.toml)",
                true,
            );
            return;
        };
        let program = if Path::new(prog).is_absolute() {
            Some(PathBuf::from(prog))
        } else {
            which_in(prog, std::env::var_os("PATH").as_deref(), &[])
        };
        let Some(program) = program else {
            self.set_status(format!("editor '{prog}' not found on PATH"), true);
            return;
        };
        let Some(e) = self.active_editor() else {
            return;
        };
        let Some(path) = e.path.clone() else {
            self.set_status("save the file first", true);
            return;
        };
        if e.is_dirty()
            && let Err(err) = e.save(None)
        {
            self.set_status(err, true);
            return;
        }
        let mut args: Vec<String> = rest.to_vec();
        args.push(path.display().to_string());
        self.suspend = Some(ExternalCmd {
            program,
            args,
            cwd: path.parent().map(Path::to_path_buf),
            reload: Some(id),
        });
    }

    pub fn after_external(&mut self, cmd: &ExternalCmd, result: Result<Option<i32>, String>) {
        match result {
            Ok(code) => self.set_status(
                format!(
                    "{} exited ({})",
                    cmd.program.display(),
                    code.map_or("signal".into(), |c| c.to_string())
                ),
                false,
            ),
            Err(e) => self.set_status(e, true),
        }
        if let Some(id) = cmd.reload
            && let Some(e) = self.editor_by_id(id)
            && let Some(p) = e.path.clone()
            && let Ok(text) = std::fs::read_to_string(&p)
        {
            let text = text.replace("\r\n", "\n");
            if text != e.text() {
                e.replace_all_text(&text);
                e.mark_saved();
                self.lsp_changed(id);
            }
        }
    }

    // ---- managers ----------------------------------------------------------

    fn open_manager(&mut self, kind: ManagerKind) {
        let name = match kind {
            ManagerKind::Boards => "boards",
            ManagerKind::Libraries => "libraries",
        };
        if self.ws.index_of(&WindowKey::Manager(name)).is_some() {
            self.open_window(WindowKey::Manager(name), Content::Home);
            return;
        }
        let cli = self.cli();
        self.open_window(
            WindowKey::Manager(name),
            Content::Manager(Box::new(ManagerView::new(kind))),
        );
        let home = self.package_root();
        let ports = self
            .ports
            .iter()
            .filter(|p| p.is_board())
            .map(|p| p.name.clone())
            .collect();
        if let Some(m) = self.manager_mut(name) {
            m.home = home.clone();
            m.ports = ports;
            if kind == ManagerKind::Boards {
                m.load_custom();
            }
            m.refresh();
        }
        if kind == ManagerKind::Boards {
            self.refresh_my_boards();
        }
        let index = (kind == ManagerKind::Libraries)
            .then(|| self.library_index())
            .flatten();
        let known = |tx: tokio::sync::mpsc::UnboundedSender<AppEvent>,
                     index: Option<std::path::PathBuf>,
                     installed: Vec<String>| {
            let Some(index) = index else { return };
            tokio::task::spawn_blocking(move || {
                use lowlvl_engine::library_index::{Query, search};
                let names = crate::catalog::STARTER
                    .iter()
                    .map(|s| s.name.to_owned())
                    .chain(installed)
                    .collect();
                if let Ok(list) = search(&index, Query::Names(names), 400) {
                    let _ = tx.send(AppEvent::Manager(ManagerMsg::Known(list)));
                }
            });
        };
        let Some(cli) = cli else {
            if let Some(m) = self.manager_mut(name) {
                m.busy = false;
                m.message = "Install arduino-cli for package operations".into();
            }
            if let Some(index) = index {
                self.background(move || {
                    use lowlvl_engine::library_index::{Query, search};
                    let names = crate::catalog::STARTER
                        .iter()
                        .map(|s| s.name.to_owned())
                        .collect();
                    ManagerMsg::Known(search(&index, Query::Names(names), 400).unwrap_or_default())
                });
            }
            return;
        };
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let msg = match kind {
                ManagerKind::Boards => {
                    let boards = cli.board_listall().await.unwrap_or_default();
                    let _ = tx.send(AppEvent::Manager(ManagerMsg::Inventory(boards, Vec::new())));
                    ManagerMsg::Platforms(cli.core_list().await.map_err(|e| e.to_string()))
                }
                ManagerKind::Libraries => {
                    let r = cli.lib_list().await.map_err(|e| e.to_string());
                    let names = r
                        .as_ref()
                        .map(|l| l.iter().map(|l| l.name.clone()).collect())
                        .unwrap_or_default();
                    known(tx.clone(), index, names);
                    ManagerMsg::Libraries(r)
                }
            };
            let _ = tx.send(AppEvent::Manager(msg));
        });
    }

    pub fn manager_key(&mut self, k: &KeyEvent) {
        let alt = has_alt(k);
        let Content::Manager(m) = &mut self.ws.active_mut().content else {
            return;
        };
        let kind = m.kind;
        if !m.details
            && matches!(
                k.code,
                KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown
            )
        {
            m.offset = 0;
        }
        let lib = kind == ManagerKind::Libraries;
        if let Some(n) = m.form {
            match k.code {
                KeyCode::Esc => m.form = None,
                KeyCode::Tab | KeyCode::Down if !lib => m.form = Some((n + 1) % 8),
                KeyCode::Up if !lib => m.form = Some((n + 7) % 8),
                KeyCode::Enter => match m.submit() {
                    Ok(Some(action)) => {
                        m.form = None;
                        self.ask_install(action);
                    }
                    Ok(None) => {}
                    Err(e) => m.message = e,
                },
                _ => {
                    m.input().handle(k);
                }
            }
            return;
        }
        if m.typing
            && !matches!(
                k.code,
                KeyCode::Enter | KeyCode::Down | KeyCode::Up | KeyCode::Tab
            )
        {
            if m.query.handle(k) == InputResult::Changed {
                m.refresh();
                m.last_query.clear();
                if lib {
                    m.schedule_search();
                }
            }
            return;
        }
        m.typing = false;
        if !lib {
            let my = m.my_view();
            match k.code {
                KeyCode::Char('a' | 'A') if !alt => {
                    if m.searching {
                        m.exit_search();
                        m.mine = true;
                    } else {
                        m.mine = !m.mine;
                    }
                    m.sel = 0;
                    m.offset = 0;
                    m.details = false;
                    m.refresh();
                    return;
                }
                KeyCode::Char('c' | 'C') if !alt => {
                    self.open_storage(&[]);
                    return;
                }
                KeyCode::Char('m' | 'M') if !alt && !my => {
                    self.add_browsed_board();
                    return;
                }
                KeyCode::Char('d' | 'D') if my && !m.busy => {
                    let item = m.selected().cloned();
                    self.remove_my_board(item);
                    return;
                }
                KeyCode::Char('s' | 'S') | KeyCode::Enter if my => {
                    let item = m.selected().cloned();
                    self.select_my_board(item);
                    return;
                }
                _ => {}
            }
        }
        if lib
            && (matches!(
                k.code,
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right
            ) || k.code == KeyCode::Char('2'))
        {
            self.show_packages();
            return;
        }
        if lib && k.code == KeyCode::Char('3') {
            self.open_rtos_manager(crate::rtos_ui::Panel::Catalog);
            return;
        }
        if lib && matches!(k.code, KeyCode::PageUp | KeyCode::PageDown) {
            m.offset = if k.code == KeyCode::PageUp {
                m.offset.saturating_sub(5)
            } else {
                m.offset + 5
            };
            return;
        }
        if lib && k.code == KeyCode::Char('1') {
            return;
        }
        if m.details && lib && matches!(k.code, KeyCode::Up | KeyCode::Down) {
            m.offset = if k.code == KeyCode::Up {
                m.offset.saturating_sub(1)
            } else {
                (m.offset + 1).min(500)
            };
            return;
        }
        if m.details && !lib && matches!(k.code, KeyCode::Up | KeyCode::Down) {
            m.offset = if k.code == KeyCode::Up {
                m.offset.saturating_sub(1)
            } else {
                (m.offset + 1).min(m.names().len().saturating_sub(1))
            };
            return;
        }
        match k.code {
            KeyCode::Right | KeyCode::Tab => m.details = true,
            KeyCode::Left => m.details = false,
            KeyCode::Char('/') => {
                m.typing = true;
                if !lib && !m.searching {
                    m.searching = true;
                    m.refresh();
                    let dir = m.home.join("arduino-data");
                    let tx = self.tx.clone();
                    tokio::task::spawn_blocking(move || {
                        let _ = tx.send(AppEvent::Catalog(crate::views::manager::catalog(&dir)));
                    });
                }
            }
            KeyCode::Char('g' | 'G' | '+') => m.begin_import(),
            KeyCode::Char('f' | 'F') if lib => {
                m.source = (m.source + 1) % 4;
                m.refresh();
            }
            KeyCode::Char('p' | 'P') if !lib => m.port = (m.port + 1) % m.ports.len().max(1),
            KeyCode::Char('t' | 'T') if !lib => {
                m.all_ports = !m.all_ports;
                m.port = 0;
                m.ports = self
                    .ports
                    .iter()
                    .filter(|p| m.all_ports || p.is_board())
                    .map(|p| p.name.clone())
                    .collect();
            }
            KeyCode::Char('s' | 'S') | KeyCode::Enter
                if !lib && (m.details || k.code != KeyCode::Enter) =>
            {
                let fqbn = m.included().get(m.offset).map(|b| b.fqbn.clone());
                let Some(id) = fqbn else {
                    m.message = "Install a core before choosing a board".into();
                    return;
                };
                let Some(p) = self.project.as_mut() else {
                    m.message = "Open a project first".into();
                    return;
                };
                let env = self.env_name.clone().unwrap_or_else(|| "default".into());
                match p.set_board(&env, &id) {
                    Ok(_) => {
                        self.env_name = Some(env);
                        self.selected_port = m.ports.get(m.port).cloned();
                        m.message = format!("Selected {id}");
                        let label = m.included()[m.offset].name.clone();
                        if let Some(port) = self.selected_port.clone() {
                            self.choose_board(&port, &id, &label)
                        }
                        self.pin_board(&label, &id, "pinned", String::new());
                    }
                    Err(e) => m.message = e,
                }
            }
            KeyCode::Char('i' | 'I') if !m.busy => {
                if let Some(i) = m.selected() {
                    let action = i.action.clone();
                    self.ask_install(action);
                }
            }
            KeyCode::Char('d' | 'D') if !m.busy => {
                if let Some(i) = m.selected().filter(|i| i.installed.is_some()) {
                    let name = if lib {
                        i.label.split("  ").next().unwrap_or("").to_owned()
                    } else {
                        i.detail.clone()
                    };
                    if let ItemAction::Github(url) = i.action.clone() {
                        if let Err(e) = m.archive_clone(&url) {
                            m.message = e;
                        }
                        return;
                    }
                    self.manager_install(ItemAction::Remove(name));
                }
            }

            KeyCode::Up => m.sel = m.sel.saturating_sub(1),
            KeyCode::Down => m.sel = (m.sel + 1).min(m.items.len().saturating_sub(1)),
            KeyCode::PageUp => m.sel = m.sel.saturating_sub(10),
            KeyCode::PageDown => m.sel = (m.sel + 10).min(m.items.len().saturating_sub(1)),
            KeyCode::Char(ch) if ((ch == 'h' && alt) || matches!(ch, 'a' | 'A')) && lib => {
                let name = m
                    .selected()
                    .map(|i| i.label.split("  ").next().unwrap_or("").to_string())
                    .unwrap_or_default();
                if name.is_empty() {
                    return;
                }
                let header = m
                    .selected()
                    .and_then(|i| i.detail.lines().find(|l| l.starts_with("#include")))
                    .map(|l| format!("{l}\n"))
                    .unwrap_or_else(|| format!("#include <{}.h>\n", name.replace(' ', "_")));
                if let Some(idx) = self.ws.recent_editor() {
                    let id = self.ws.windows()[idx].id;
                    if let Some(e) = self.editor_by_id(id) {
                        e.set_cursor_line_col(0, 0);
                        e.insert_text(&header);
                    }
                    self.lsp_changed(id);
                    self.set_status(format!("inserted {}", header.trim()), false);
                }
            }
            KeyCode::Esc => {
                m.query.set("");
                m.show_installed();
            }
            KeyCode::Enter => {
                let q = m.query.text.trim().to_string();
                if m.busy {
                    return;
                }
                if !q.is_empty() && q != m.last_query && (!lib || m.items.is_empty()) {
                    m.last_query = q.clone();
                    m.search_due = None;
                    m.busy = true;
                    m.message = format!("Searching registry for '{q}'…");
                    self.manager_search(kind, q);
                } else if let Some(item) = m.selected().cloned() {
                    self.ask_install(item.action);
                } else {
                    m.begin_import();
                }
            }
            _ => {
                let r = m.query.handle(k);
                if r == InputResult::Changed {
                    m.typing = true;
                    m.refresh();
                    if lib {
                        m.schedule_search();
                    }
                }
                if r == InputResult::Changed && m.query.text.is_empty() {
                    m.last_query.clear();
                    m.show_installed();
                }
            }
        }
    }

    /// arduino-cli's cached Arduino Library Registry index, if one exists.
    pub(crate) fn library_index(&self) -> Option<std::path::PathBuf> {
        use lowlvl_engine::library_index::index_path;
        let home = std::env::home_dir().unwrap_or_default();
        let standard = if cfg!(target_os = "macos") {
            home.join("Library/Arduino15")
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_default()
                .join("Arduino15")
        } else {
            home.join(".arduino15")
        };
        let mut dirs = vec![self.package_root().join("arduino-data")];
        if !cfg!(test) {
            dirs.push(standard);
        }
        dirs.iter().find_map(|d| index_path(d))
    }

    /// Run blocking work off the UI thread (inline when there is no runtime, in tests).
    pub(crate) fn background(&mut self, job: impl FnOnce() -> ManagerMsg + Send + 'static) {
        if tokio::runtime::Handle::try_current().is_ok() {
            let tx = self.tx.clone();
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(AppEvent::Manager(job()));
            });
        } else {
            let msg = job();
            self.handle_event(AppEvent::Manager(msg));
        }
    }

    /// Start a debounced registry search once typing pauses.
    pub(crate) fn poll_library_search(&mut self) {
        let Some(m) = self.manager_mut("libraries") else {
            return;
        };
        if !m.search_due.is_some_and(|t| std::time::Instant::now() >= t) {
            return;
        }
        m.search_due = None;
        let q = m.query.text.trim().to_string();
        if q.chars().count() < 2 || q == m.last_query {
            return;
        }
        m.last_query = q.clone();
        m.busy = true;
        m.message = format!("Searching registry for '{q}'…");
        self.dirty = true;
        self.manager_search(ManagerKind::Libraries, q);
    }

    fn manager_search(&mut self, kind: ManagerKind, q: String) {
        if kind == ManagerKind::Libraries
            && let Some(index) = self.library_index()
        {
            self.background(move || {
                use lowlvl_engine::library_index::{Query, search};
                let r = search(&index, Query::Text(q.clone()), 100);
                ManagerMsg::LibrarySearch(q, r)
            });
            return;
        }
        let Some(cli) = self.cli() else {
            if let Some(m) = self.manager_mut("libraries") {
                m.busy = false;
                m.message = "Install arduino-cli to search the Arduino Library Registry".into();
            }
            return;
        };
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let msg = match kind {
                ManagerKind::Boards => {
                    let urls: Vec<&str> =
                        BOARD_PRESETS.iter().filter_map(|p| p.index_url).collect();
                    ManagerMsg::PlatformSearch(
                        cli.core_search(&q, &urls).await.map_err(|e| e.to_string()),
                    )
                }
                ManagerKind::Libraries => {
                    let r = cli
                        .lib_search(&q)
                        .await
                        .map_err(|e| e.to_string())
                        .map(|l| {
                            l.into_iter()
                                .map(|l| lowlvl_engine::library_index::LibraryMeta {
                                    name: l.name,
                                    version: l.version,
                                    sentence: l.sentence.lines().next().unwrap_or("").into(),
                                    ..Default::default()
                                })
                                .collect()
                        });
                    ManagerMsg::LibrarySearch(q, r)
                }
            };
            let _ = tx.send(AppEvent::Manager(msg));
        });
    }

    pub(crate) fn manager_install(&mut self, action: ItemAction) {
        if self.boards.inflight.is_some() {
            self.set_status("Wait for board detection to finish", false);
            return;
        }
        if self.offline && !matches!(action, ItemAction::Remove(_)) {
            self.set_status("Offline mode. Installation disabled.", true);
            return;
        }
        let Some(cli) = self.cli() else { return };
        if self.job.is_some() {
            return;
        }
        let library = matches!(&self.ws.active().content,Content::Manager(m) if m.kind==ManagerKind::Libraries);
        let home = self.package_root();
        let verb = match &action {
            ItemAction::Remove(_) => "Remove",
            ItemAction::Restore(_) => "Restore",
            ItemAction::Index(_, id) if id.is_empty() => "Index",
            _ => "Install",
        };
        let what = match &action {
            ItemAction::Github(v)
            | ItemAction::Remove(v)
            | ItemAction::Index(v, _)
            | ItemAction::Restore(v) => v.clone(),
            ItemAction::InstallPreset(i) => BOARD_PRESETS[*i].label.to_string(),
            ItemAction::InstallPlatform(p) => p.clone(),
            ItemAction::InstallLibrary(l) => l.clone(),
            ItemAction::None => {
                self.set_status("already installed", false);
                return;
            }
        };
        let job = self.register_job(WindowKey::Manager(if library {
            "libraries"
        } else {
            "boards"
        }));
        for name in ["boards", "libraries"] {
            if let Some(m) = self.manager_mut(name) {
                m.busy = true;
                m.message = format!("{verb} · {what}… (this can take a few minutes)");
            }
        }
        let tx = self.tx.clone();
        // Installer archives are never needed again once a core or library is in.
        let clean_after = match &action {
            ItemAction::InstallPreset(_)
            | ItemAction::InstallPlatform(_)
            | ItemAction::InstallLibrary(_) => true,
            ItemAction::Index(_, id) => !id.is_empty(),
            _ => false,
        };
        let restored = match &action {
            ItemAction::Restore(p) => Some((self.pruned_path(), p.clone())),
            _ => None,
        };
        let task = tokio::spawn(async move {
            let mut staged = None;
            let clean = cli.cache_clean_command();
            let commands = match action {
                ItemAction::Restore(p) => cli.restore_commands(&p),
                ItemAction::Remove(name) => Ok(vec![cli.command().args([
                    if library { "lib" } else { "core" },
                    "uninstall",
                    "--",
                    &name,
                ])]),
                ItemAction::Index(url, id) if id.is_empty() => Ok(vec![cli.command().args([
                    "core",
                    "update-index",
                    "--additional-urls",
                    &url,
                ])]),
                ItemAction::Index(url, id) => cli.platform_commands(&id, Some(&url)),
                ItemAction::Github(url) => {
                    let path = home.join("libraries");
                    match (
                        crate::views::manager::github(&url),
                        which_in("git", std::env::var_os("PATH").as_deref(), &[]),
                        std::fs::create_dir_all(&path),
                    ) {
                        (Ok(repo), Some(git), Ok(())) if !path.join(repo).exists() => {
                            tempfile::tempdir_in(&path)
                                .map_err(|e| {
                                    lowlvl_engine::arduino_cli::CliError::Invalid(e.to_string())
                                })
                                .map(|dir| {
                                    let cmd = lowlvl_engine::proc::ToolCommand::new(git)
                                        .args(["clone", "--depth", "1", "--", &url])
                                        .arg(dir.path().join("src"))
                                        .env("GIT_TERMINAL_PROMPT", "0");
                                    staged = Some((dir, path.join(repo)));
                                    vec![cmd]
                                })
                        }
                        _ => Err(lowlvl_engine::arduino_cli::CliError::Invalid(
                            "Check Git, repository URL and destination (existing files are kept)"
                                .into(),
                        )),
                    }
                }
                ItemAction::InstallPreset(i) => {
                    cli.platform_commands(BOARD_PRESETS[i].platform, BOARD_PRESETS[i].index_url)
                }
                ItemAction::InstallPlatform(p) => {
                    // Third-party platforms need their index URL to resolve.
                    let url = lowlvl_engine::boards::index_url_for(&p).or_else(|| {
                        BOARD_PRESETS
                            .iter()
                            .find(|x| p.starts_with(x.platform.split(':').next().unwrap_or("")))
                            .and_then(|x| x.index_url)
                    });
                    cli.platform_commands(&p, url)
                }
                ItemAction::InstallLibrary(l) => match LibrarySpec::parse(&l) {
                    Ok(spec) => Ok(vec![cli.library_command(&spec)]),
                    Err(e) => Err(lowlvl_engine::arduino_cli::CliError::Invalid(e)),
                },
                ItemAction::None => Ok(vec![]),
            };
            let res = async {
                for cmd in commands.map_err(|e| e.to_string())? {
                    let (send, recv) = tokio::sync::mpsc::channel(256);
                    let forward = tokio::spawn(crate::jobs::forward(recv, job.clone()));
                    let result = cmd.stream(send).await;
                    let _ = forward.await;
                    if result.map_err(|e| e.to_string())? != Some(0) {
                        return Err(format!("Failed: {verb} · {what}"));
                    }
                }
                if let Some((temp, dest)) = staged {
                    if dest.exists() {
                        return Err("Library destination already exists".into());
                    }
                    std::fs::rename(temp.path().join("src"), dest).map_err(|e| e.to_string())?;
                }
                if clean_after {
                    // Not fatal: the install itself succeeded.
                    let (send, recv) = tokio::sync::mpsc::channel(256);
                    let forward = tokio::spawn(crate::jobs::forward(recv, job.clone()));
                    let _ = clean.stream(send).await;
                    let _ = forward.await;
                }
                if let Some((path, p)) = &restored {
                    lowlvl_engine::storage::forget_pruned(path, p);
                }
                Ok::<(), String>(())
            }
            .await;
            job.done(JobOutcome {
                success: res.is_ok(),
                summary: res
                    .clone()
                    .map(|()| format!("{verb} · {what}"))
                    .unwrap_or_else(|e| e),
                diagnostics: None,
                follow: FollowUp::None,
            });
            let _ = tx.send(AppEvent::Manager(ManagerMsg::Installed(
                res.map(|()| format!("{verb} · {what}"))
                    .map_err(|e| e.to_string()),
            )));
            if !library {
                let boards = cli.board_listall().await.unwrap_or_default();
                let _ = tx.send(AppEvent::Manager(ManagerMsg::Inventory(boards, Vec::new())));
            }
            let _ = tx.send(AppEvent::Manager(ManagerMsg::Platforms(
                cli.core_list().await.map_err(|e| e.to_string()),
            )));
            let _ = tx.send(AppEvent::Manager(ManagerMsg::Libraries(
                cli.lib_list().await.map_err(|e| e.to_string()),
            )));
        });
        self.set_job_task(task.abort_handle());
    }

    fn open_board_picker(&mut self) {
        if self.project.is_none() {
            self.set_status("open a sketch or project first", true);
            return;
        }
        if self.pending_board_picker.is_some() {
            return;
        }
        let Some(cli) = self.cli() else { return };
        let tx = self.tx.clone();
        let id = self.ws.fresh_id();
        self.pending_board_picker = Some(id);
        self.set_status("loading board list…", false);
        tokio::spawn(async move {
            let result = cli.board_listall().await.map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::Manager(ManagerMsg::Boards(id, result)));
        });
    }

    pub fn open_port_picker(&mut self) {
        let mut items: Vec<(String, String, String)> = self
            .ports
            .iter()
            .map(|p| (p.describe(), p.kind.to_string(), p.name.clone()))
            .collect();
        items.push((
            "auto (first matching board)".into(),
            String::new(),
            "auto".into(),
        ));
        self.overlays.push(Overlay::Picker {
            title: "Select Port".into(),
            input: LineInput::default(),
            items,
            sel: 0,
            kind: PickerKind::Port,
        });
    }

    fn board_info(&mut self) {
        let Some(fqbn) = self
            .project
            .as_ref()
            .and_then(|p| p.env(self.env_name.as_deref()))
            .and_then(|(_, e)| e.fqbn)
        else {
            self.set_status("no board selected (Select Board & Port)", true);
            return;
        };
        let Some(cli) = self.cli() else { return };
        let key = WindowKey::Output("Board Info".into());
        let mut view = OutputView::new(format!("Board Info · {fqbn}"));
        view.busy = true;
        self.open_window(key.clone(), Content::Output(Box::new(view)));
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let text = match cli.board_details(&fqbn, false).await {
                Ok(t) => t,
                Err(e) => format!("error: {e}"),
            };
            let progs = cli.board_details(&fqbn, true).await.unwrap_or_default();
            let _ = tx.send(AppEvent::Output {
                window: "Board Info".into(),
                text: format!("{text}\n{progs}"),
                done: true,
            });
        });
    }

    fn reload_boards(&mut self) {
        let Some(cli) = self.cli() else { return };
        self.pending_board_picker = None;
        self.set_status("updating board & library indexes…", false);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let r = cli.update_index().await;
            let _ = tx.send(AppEvent::Status {
                text: match &r {
                    Ok(()) => "board & library indexes updated".into(),
                    Err(e) => e.to_string(),
                },
                error: r.is_err(),
            });
        });
    }

    fn run_doctor(&mut self) {
        let key = WindowKey::Doctor;
        if self.ws.index_of(&key).is_none() {
            let mut view = crate::views::doctor::DoctorView::new();
            if let Some(root) = self
                .paths
                .as_ref()
                .and_then(|paths| paths.portable_root.as_ref())
                && let Ok(manifest) = lowlvl_engine::doctor::load_install_manifest(root)
            {
                view.managed = manifest.dependencies.keys().cloned().collect();
            }
            self.open_window(key, Content::Doctor(Box::new(view)));
        } else if let Some(i) = self.ws.index_of(&key)
            && let Content::Doctor(view) = &mut self.ws.windows_mut()[i].content
        {
            view.report = None;
            view.managed = self
                .paths
                .as_ref()
                .and_then(|paths| paths.portable_root.as_ref())
                .and_then(|root| lowlvl_engine::doctor::load_install_manifest(root).ok())
                .map(|manifest| manifest.dependencies.into_keys().collect())
                .unwrap_or_default();
        }
        let tx = self.tx.clone();
        let opts = lowlvl_engine::doctor::DoctorOptions {
            paths: self.paths.clone(),
            version: env!("CARGO_PKG_VERSION").into(),
            target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        };
        tokio::spawn(async move {
            let r = lowlvl_engine::doctor::run(&opts).await;
            let _ = tx.send(AppEvent::Doctor(Box::new(r)));
        });
    }

    pub(crate) fn doctor_install_selected(&mut self) {
        let Some((os, check, has_arduino_cli, is_dependency)) = (|| {
            let Content::Doctor(view) = &self.ws.active().content else {
                return None;
            };
            let report = view.report.as_ref()?;
            Some((
                report.os,
                view.selected_check()?.clone(),
                report.toolchains.get("arduino-cli").is_some(),
                crate::views::doctor::is_dependency(report, view.selected_check()?),
            ))
        })() else {
            return;
        };
        if !is_dependency {
            self.set_status(
                "this diagnostic does not represent an installable dependency",
                false,
            );
            return;
        }
        if check.id == "cores" && !has_arduino_cli {
            self.set_status("install arduino-cli before installing a board core", true);
            return;
        }
        let Some(plan) = lowlvl_engine::doctor::install_plan(os, &check.id) else {
            self.set_status(
                check
                    .fix
                    .map(|fix| format!("No safe automatic installer. {fix}"))
                    .unwrap_or_else(|| format!("No automatic installer for {}", check.title)),
                false,
            );
            return;
        };
        let privilege_note = if plan.steps.iter().any(|step| step.program == "sudo") {
            "\nThis uses `sudo -n` only: it will not prompt for or collect a password. If authorization is unavailable, the command fails without installing."
        } else {
            ""
        };
        self.overlays.push(Overlay::Confirm {
            title: format!("Install or repair {}?", plan.tool),
            body: format!(
                "Run this exact command?\n{}\n{}{}",
                plan.display_command(),
                "Output will stream in the Doctor install window.",
                privilege_note
            ),
            kind: ConfirmKind::DoctorInstall(Box::new(plan)),
        });
    }

    pub(crate) fn doctor_uninstall_selected(&mut self) {
        let Some((check, is_dependency)) = (|| {
            let Content::Doctor(view) = &self.ws.active().content else {
                return None;
            };
            let report = view.report.as_ref()?;
            let check = view.selected_check()?.clone();
            let is_dependency = crate::views::doctor::is_dependency(report, &check);
            Some((check, is_dependency))
        })() else {
            return;
        };
        if !is_dependency {
            self.set_status(
                "this diagnostic does not represent an uninstallable dependency",
                false,
            );
            return;
        }
        let Some(root) = self
            .paths
            .as_ref()
            .and_then(|paths| paths.portable_root.as_ref())
        else {
            self.set_status(
                format!(
                    "{} is system managed; no owned files are tracked",
                    check.title
                ),
                false,
            );
            return;
        };
        let manifest = match lowlvl_engine::doctor::load_install_manifest(root) {
            Ok(manifest) => manifest,
            Err(error) => {
                self.set_status(format!("cannot read install manifest: {error}"), true);
                return;
            }
        };
        let Some(record) = manifest.dependencies.get(&check.id) else {
            self.set_status(
                format!(
                    "{} is system managed; no owned files are tracked",
                    check.title
                ),
                false,
            );
            return;
        };
        let shared = lowlvl_engine::doctor::shared_dependents(&manifest, &check.id);
        let mut body = format!(
            "Remove only manifest-owned files for {}?\nFiles: {}",
            check.title,
            if record.files.is_empty() {
                "(none)".to_string()
            } else {
                record
                    .files
                    .iter()
                    .map(|file| file.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
        if !shared.is_empty() {
            body.push_str(&format!(
                "\n\nShared dependency warning: {} also relies on this package or files. Those shared files will be retained.",
                shared.join(", ")
            ));
        }
        body.push_str("\n\nconfig/, themes/ and sketches/ are protected.");
        self.overlays.push(Overlay::Confirm {
            title: format!("Uninstall {}?", check.title),
            body,
            kind: ConfirmKind::DoctorUninstall(check.id),
        });
    }

    fn install_doctor_dependency(&mut self, plan: lowlvl_engine::doctor::InstallPlan) {
        let Some(job) = self.start_job("Doctor Install", format!("Install · {}", plan.tool))
        else {
            return;
        };
        let options = lowlvl_engine::doctor::DoctorOptions {
            paths: self.paths.clone(),
            version: env!("CARGO_PKG_VERSION").into(),
            target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        };
        let task = tokio::spawn(async move {
            let mut success = true;
            let mut failure = String::new();
            let home = std::env::home_dir();
            let mut dirs = lowlvl_engine::toolchain::extra_search_dirs(home.as_deref(), &|key| {
                std::env::var_os(key).map(PathBuf::from)
            });
            if let Some(root) = options
                .paths
                .as_ref()
                .and_then(|p| p.portable_root.as_ref())
            {
                dirs.insert(0, root.join("bin"));
            }
            for step in &plan.steps {
                job.line(format!("$ {} {}", step.program, step.args.join(" ")), false);
                let (program, args) = match step.resolve(std::env::var_os("PATH").as_deref(), &dirs)
                {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        success = false;
                        failure = error;
                        break;
                    }
                };
                let (tx, rx) = tokio::sync::mpsc::channel(256);
                let forward = tokio::spawn(crate::jobs::forward(rx, job.clone()));
                let result = lowlvl_engine::proc::ToolCommand::new(program)
                    .args(&args)
                    .timeout(std::time::Duration::from_secs(1800))
                    .stream(tx)
                    .await;
                let (stderr, _) = forward.await.unwrap_or_default();
                if !result.as_ref().is_ok_and(|code| *code == Some(0)) {
                    success = false;
                    let reason = match &result {
                        Ok(Some(code)) => format!("exit code {code}"),
                        Ok(None) => "process did not return an exit code".into(),
                        Err(error) => error.to_string(),
                    };
                    failure = format!(
                        "{reason}{}",
                        if stderr.trim().is_empty() {
                            String::new()
                        } else {
                            format!(": {}", stderr.trim())
                        }
                    );
                    break;
                }
            }
            job.done(JobOutcome {
                success,
                summary: if success {
                    format!("✔ {} installed", plan.tool)
                } else {
                    format!("✖ {} installation failed: {failure}", plan.tool)
                },
                diagnostics: None,
                follow: FollowUp::None,
            });
            let report = lowlvl_engine::doctor::run(&options).await;
            job.event(AppEvent::Doctor(Box::new(report)));
        });
        self.set_job_task(task.abort_handle());
    }

    fn uninstall_doctor_dependency(&mut self, target: String) {
        let Some(root) = self
            .paths
            .as_ref()
            .and_then(|paths| paths.portable_root.clone())
        else {
            self.set_status("uninstall requires a Developer-folder installation", true);
            return;
        };
        let mut manifest = match lowlvl_engine::doctor::load_install_manifest(&root) {
            Ok(manifest) => manifest,
            Err(error) => {
                self.set_status(format!("cannot read install manifest: {error}"), true);
                return;
            }
        };
        let manifest_path = lowlvl_engine::doctor::install_manifest_path(&root);
        let Some(job) = self.start_job("Doctor Removal", format!("Remove · {target}")) else {
            return;
        };
        let options = lowlvl_engine::doctor::DoctorOptions {
            paths: self.paths.clone(),
            version: env!("CARGO_PKG_VERSION").into(),
            target: self.target.clone(),
        };
        tokio::spawn(async move {
            job.line(format!("Removing tracked files for {target}…"), false);
            let result = tokio::task::spawn_blocking(move || {
                lowlvl_engine::doctor::uninstall_managed(
                    &root,
                    &manifest_path,
                    &mut manifest,
                    &target,
                    true,
                )
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()));
            let success = result.is_ok();
            let summary = match result {
                Ok(report) => {
                    for file in &report.removed {
                        job.line(format!("Removed {}", file.display()), false);
                    }
                    format!("Removed {} tracked files", report.removed.len())
                }
                Err(error) => format!("Uninstall failed: {error}"),
            };
            job.done(JobOutcome {
                success,
                summary,
                diagnostics: None,
                follow: FollowUp::None,
            });
            job.event(AppEvent::Doctor(Box::new(
                lowlvl_engine::doctor::run(&options).await,
            )));
        });
    }

    // ---- themes ----------------------------------------------------------

    fn open_creator(&mut self, base: Theme) {
        let mut theme = base.clone();
        // materialise inherited values so every slot is editable
        for slot in Slot::ALL {
            if theme.own_style(*slot).is_none() {
                theme.set_style(*slot, base.style(*slot));
            }
        }
        let name = if base.name.ends_with("(custom)") {
            base.name.clone()
        } else {
            format!("{} (custom)", base.name)
        };
        theme.name = name.clone();
        self.apply_theme(&theme);
        self.overlays.push(Overlay::Creator(Box::new(CreatorState {
            theme,
            name: LineInput::new(name),
            sel: 0,
            editing: None,
            error: None,
        })));
    }

    fn finish_creator(&mut self, st: &CreatorState) -> Result<String, String> {
        let mut theme = st.theme.clone();
        theme.name = st.name.text.trim().to_string();
        let src = theme.to_toml();
        Theme::from_toml(&src).map_err(|e| e.to_string())?;
        let dir = self
            .paths
            .as_ref()
            .map(lowlvl_core::paths::AppPaths::themes_dir)
            .ok_or("no config directory")?;
        let file = format!("{}.toml", slugify(&theme.name));
        let path = lowlvl_engine::net::save_theme(&dir, &file, &src)?;
        self.registry = lowlvl_core::theme::ThemeRegistry::load(Some(&dir));
        self.config.theme = theme.name.clone();
        self.save_config();
        self.apply_theme_name(&theme.name);
        self.sim_send_theme();
        Ok(path.display().to_string())
    }

    // ---- preferences -------------------------------------------------------

    pub fn pref_rows(&self) -> Vec<(String, String)> {
        let c = &self.config;
        let on = |b: bool| {
            if b {
                "[x]".to_string()
            } else {
                "[ ]".to_string()
            }
        };
        let has = |s: DiagnosticStyle| c.diagnostics.styles.contains(&s);
        vec![
            ("Theme".into(), c.theme.clone()),
            (
                "Errors: bottom alert banner".into(),
                on(has(DiagnosticStyle::Banner)),
            ),
            (
                "Errors: inline text + gutter icons".into(),
                on(has(DiagnosticStyle::Inline)),
            ),
            (
                "Errors: floating toast card".into(),
                on(has(DiagnosticStyle::Toast)),
            ),
            (
                "Errors: diagnostics drawer".into(),
                on(has(DiagnosticStyle::Drawer)),
            ),
            (
                "clangd live diagnostics".into(),
                format!("{:?}", c.diagnostics.lsp).to_lowercase(),
            ),
            ("Tab width".into(), c.editor.tab_width.to_string()),
            ("Indent with spaces".into(), on(c.editor.insert_spaces)),
            ("Auto Format on save".into(), on(c.editor.format_on_save)),
            ("Check for lowlvl-cli updates".into(), "Manual".to_owned()),
            (
                "Board update".into(),
                on(c.updates.auto_check_board_updates),
            ),
            (
                "Board update check every".into(),
                format!("{} h", c.updates.board_update_check_cooldown_hours),
            ),
            (
                "Default serial baud".into(),
                c.serial.default_baud.to_string(),
            ),
            (
                "CPU / RAM telemetry".into(),
                format!("{:?}", c.telemetry_style).to_lowercase(),
            ),
            ("Keyboard shortcuts…".into(), "Enter ›".into()),
        ]
    }

    pub(crate) fn pref_change(&mut self, row: usize, dir: i32) {
        let toggle = |styles: &mut Vec<DiagnosticStyle>, s: DiagnosticStyle| {
            if let Some(i) = styles.iter().position(|x| *x == s) {
                styles.remove(i);
            } else {
                styles.push(s);
            }
        };
        let c = &mut self.config;
        match row {
            0 => {
                self.dispatch(Action::ThemePicker);
                return;
            }
            1 => toggle(&mut c.diagnostics.styles, DiagnosticStyle::Banner),
            2 => toggle(&mut c.diagnostics.styles, DiagnosticStyle::Inline),
            3 => toggle(&mut c.diagnostics.styles, DiagnosticStyle::Toast),
            4 => {
                toggle(&mut c.diagnostics.styles, DiagnosticStyle::Drawer);
                self.diags.drawer_open = c.diagnostics.styles.contains(&DiagnosticStyle::Drawer);
                self.diags.drawer_focused = false;
            }
            5 => {
                c.diagnostics.lsp = match (c.diagnostics.lsp, dir < 0) {
                    (LspMode::Auto, false) | (LspMode::Off, true) => LspMode::On,
                    (LspMode::On, false) | (LspMode::Auto, true) => LspMode::Off,
                    _ => LspMode::Auto,
                };
                self.save_config();
                self.lsp_restart();
                return;
            }
            6 => {
                c.editor.tab_width = (i32::from(c.editor.tab_width) + if dir < 0 { -1 } else { 1 })
                    .clamp(2, 16) as u8
            }
            7 => c.editor.insert_spaces = !c.editor.insert_spaces,
            8 => c.editor.format_on_save = !c.editor.format_on_save,
            9 => {
                self.check_updates(false);
                return;
            }
            10 => {
                c.updates.auto_check_board_updates = !c.updates.auto_check_board_updates;
                self.board_settings_changed();
            }
            11 => {
                const HOURS: [u32; 6] = [1, 6, 12, 24, 72, 168];
                let i = HOURS
                    .iter()
                    .position(|h| *h == c.updates.board_update_check_cooldown_hours)
                    .unwrap_or(2) as i32;
                c.updates.board_update_check_cooldown_hours = HOURS
                    [(i + if dir < 0 { -1 } else { 1 }).rem_euclid(HOURS.len() as i32) as usize];
                self.board_settings_changed();
            }
            12 => {
                const BAUDS: [u32; 9] = [
                    9600, 19200, 38400, 57600, 74880, 115_200, 230_400, 460_800, 921_600,
                ];
                let i = BAUDS
                    .iter()
                    .position(|b| *b == c.serial.default_baud)
                    .unwrap_or(5) as i32;
                c.serial.default_baud = BAUDS
                    [(i + if dir < 0 { -1 } else { 1 }).rem_euclid(BAUDS.len() as i32) as usize];
            }
            13 => c.telemetry_style = c.telemetry_style.cycle(dir < 0),
            _ => {
                self.dispatch(Action::KeyHelp);
                return;
            }
        }
        let (tw, sp) = (
            usize::from(self.config.editor.tab_width),
            self.config.editor.insert_spaces,
        );
        for w in self.ws.windows_mut() {
            if let Content::Editor(e) = &mut w.content {
                e.tab_width = tw;
                e.insert_spaces = sp;
            }
        }
        self.save_config();
    }

    // ---- overlay keys ------------------------------------------------------

    /// Handle a key for overlay `ov`. Returns the overlay to keep, or `None`.
    pub fn overlay_key(&mut self, ov: Overlay, k: &KeyEvent) -> Option<Overlay> {
        let up = matches!(k.code, KeyCode::Up)
            || (k.code == KeyCode::Char('k') && k.modifiers.is_empty());
        let down = matches!(k.code, KeyCode::Down)
            || (k.code == KeyCode::Char('j') && k.modifiers.is_empty());
        match ov {
            Overlay::Palette { mut input, mut sel } => {
                let n = self.palette_items(&input.text).len();
                match k.code {
                    KeyCode::Up => sel = sel.saturating_sub(1),
                    KeyCode::Down => sel = (sel + 1).min(n.saturating_sub(1)),
                    _ => match input.handle(k) {
                        InputResult::Cancel => return None,
                        InputResult::Submit => {
                            if let Some((a, _)) = self.palette_items(&input.text).get(sel).copied()
                            {
                                self.dispatch(a);
                            }
                            return None;
                        }
                        InputResult::Changed => sel = 0,
                        _ => {}
                    },
                }
                Some(Overlay::Palette { input, sel })
            }
            Overlay::ThemePicker {
                mut sel,
                first_run,
                previous,
                mut custom,
            } => {
                let names = self.theme_names();
                let name = &names[sel];
                let base = self.registry.resolve(name).0;
                match k.code {
                    KeyCode::Esc => {
                        if first_run {
                            self.config.theme = lowlvl_core::theme::NATIVE_THEME.into();
                            self.config.first_run_completed = true;
                            self.save_config();
                        }
                        self.apply_theme_name(if first_run {
                            lowlvl_core::theme::NATIVE_THEME
                        } else {
                            &previous
                        });
                        return None;
                    }
                    KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                        if custom.take().is_some() {
                            self.apply_theme(&base);
                        } else {
                            let draft = crate::overlays::CustomColors::from_theme(&base);
                            if let Ok(t) = draft.generate(&base) {
                                self.apply_theme(&t);
                            }
                            custom = Some(Box::new(draft));
                        }
                    }
                    KeyCode::Enter => {
                        let result = if let Some(draft) = custom.as_mut() {
                            draft.generate(&base).and_then(|theme| {
                                let dir = self
                                    .paths
                                    .as_ref()
                                    .ok_or("No configuration folder")?
                                    .themes_dir();
                                lowlvl_engine::net::save_custom_theme(&dir, &theme)?;
                                self.registry = lowlvl_core::theme::ThemeRegistry::load(Some(&dir));
                                Ok(theme.name)
                            })
                        } else {
                            Ok(name.clone())
                        };
                        match result {
                            Ok(chosen) => {
                                self.apply_theme_name(&chosen);
                                self.config.theme = chosen;
                                self.config.first_run_completed = true;
                                self.save_config();
                                self.sim_send_theme();
                                return None;
                            }
                            Err(e) => {
                                if let Some(d) = custom.as_mut() {
                                    d.error = Some(e);
                                }
                            }
                        }
                    }
                    _ if custom.is_some() => {
                        if let Some(d) = custom.as_mut() {
                            match k.code {
                                KeyCode::Up => d.row = d.row.saturating_sub(1),
                                KeyCode::Down => d.row = (d.row + 1).min(2),
                                KeyCode::Char('u') if has_control(k) => d.fields[d.row].set(""),
                                _ => {
                                    let input = &mut d.fields[d.row];
                                    if let KeyCode::Char('#') = k.code {
                                        input.set("");
                                    }
                                    if input.text.len() < 32 || !matches!(k.code, KeyCode::Char(_))
                                    {
                                        input.handle(k);
                                    }
                                }
                            }
                            match d.generate(&base) {
                                Ok(theme) => {
                                    d.error = None;
                                    self.apply_theme(&theme);
                                }
                                Err(e) => d.error = Some(e),
                            }
                        }
                    }
                    KeyCode::Char('c') => {
                        self.open_creator(base);
                        return None;
                    }
                    KeyCode::Char('d') => self.dispatch(Action::ThemeDownload),
                    _ => {
                        if up {
                            sel = sel.saturating_sub(1);
                        } else if down {
                            sel = (sel + 1).min(names.len() - 1);
                        }
                        self.apply_theme_name(&names[sel]);
                    }
                }
                Some(Overlay::ThemePicker {
                    sel,
                    first_run,
                    previous,
                    custom,
                })
            }
            Overlay::Prompt {
                title,
                mut input,
                kind,
                hint,
            } => match input.handle(k) {
                InputResult::Cancel => None,
                InputResult::Submit => {
                    self.prompt_submit(kind, input.text.trim().to_string());
                    None
                }
                _ => Some(Overlay::Prompt {
                    title,
                    input,
                    kind,
                    hint,
                }),
            },
            Overlay::BoardUpdate { check, mut sel } => {
                use crate::boardglue::Phase;
                if self.boards.phase == Phase::Complete {
                    return (!matches!(k.code, KeyCode::Esc | KeyCode::Enter))
                        .then_some(Overlay::BoardUpdate { check, sel });
                }
                if self.boards.phase == Phase::Running {
                    match k.code {
                        KeyCode::Esc
                            if check.updates.iter().all(|u| {
                                matches!(u.kind, lowlvl_engine::boards::UpdateKind::Core { .. })
                            }) =>
                        {
                            self.boards.phase = Phase::Ask;
                            self.cancel_job();
                            return None;
                        }
                        KeyCode::PageUp | KeyCode::Up => {
                            self.boards.scroll = (self.boards.scroll + 1).min(95)
                        }
                        KeyCode::PageDown | KeyCode::Down => {
                            self.boards.scroll = self.boards.scroll.saturating_sub(1)
                        }
                        KeyCode::End => self.boards.scroll = 0,
                        _ => {}
                    }
                }
                if self.boards.phase == Phase::Failed {
                    match k.code {
                        KeyCode::Enter => {
                            if let Some(path) =
                                self.boards.failure.as_ref().and_then(|f| f.path.clone())
                            {
                                self.open_file(&path);
                            };
                            self.reset_board_attempt();
                            return None;
                        }
                        // Retry from the failed step with a clean slate.
                        KeyCode::Char('r' | 'R') => {
                            self.board_answer(&check, true);
                            return Some(Overlay::BoardUpdate { check, sel });
                        }
                        KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                            self.reset_board_attempt();
                            return None;
                        }
                        _ => return Some(Overlay::BoardUpdate { check, sel }),
                    }
                }
                if self.boards.phase == Phase::Rosetta {
                    if matches!(k.code, KeyCode::Esc | KeyCode::Char('n' | 'N')) {
                        self.reset_board_attempt();
                        return None;
                    }
                    if matches!(k.code, KeyCode::Char('r' | 'R'))
                        && !self.board_answer(&check, true)
                    {
                        return None;
                    }
                    return Some(Overlay::BoardUpdate { check, sel });
                }
                let answer = match k.code {
                    KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => {
                        sel = 1 - sel;
                        None
                    }
                    KeyCode::Enter => Some(sel == 0),
                    KeyCode::Char('y' | 'Y') => Some(true),
                    KeyCode::Char('n' | 'N') | KeyCode::Esc => Some(false),
                    _ => None,
                };
                if let Some(yes) = answer
                    && !self.board_answer(&check, yes)
                {
                    return None;
                }
                Some(Overlay::BoardUpdate { check, sel })
            }
            Overlay::NoBoard { want, note } => self.no_board_key(want, note, k),
            Overlay::Install { title, body, then } => self.install_key(title, body, then, k),
            Overlay::Changelog { scroll } => self.changelog_key(scroll, k),
            Overlay::Storage => self.storage_key(k),
            Overlay::Confirm { title, body, kind } => match k.code {
                KeyCode::Char('y' | 'Y') => {
                    self.confirm(kind, true);
                    None
                }
                KeyCode::Char('n' | 'N') => {
                    self.confirm(kind, false);
                    None
                }
                KeyCode::Esc => {
                    if matches!(kind, ConfirmKind::QuitDirty) {
                        self.restart_requested = false;
                    }
                    None
                }
                _ => Some(Overlay::Confirm { title, body, kind }),
            },
            Overlay::Picker {
                title,
                mut input,
                items,
                mut sel,
                kind,
            } => {
                let filtered = Self::picker_filter(&items, &input.text);
                match k.code {
                    KeyCode::Up => sel = sel.saturating_sub(1),
                    KeyCode::Down => sel = (sel + 1).min(filtered.len().saturating_sub(1)),
                    KeyCode::PageUp => sel = sel.saturating_sub(10),
                    KeyCode::PageDown => sel = (sel + 10).min(filtered.len().saturating_sub(1)),
                    _ => match input.handle(k) {
                        InputResult::Cancel => return None,
                        InputResult::Submit => {
                            if let Some(&i) = filtered.get(sel) {
                                let value = items[i].2.clone();
                                self.picker_submit(kind, value);
                            }
                            return None;
                        }
                        InputResult::Changed => sel = 0,
                        _ => {}
                    },
                }
                Some(Overlay::Picker {
                    title,
                    input,
                    items,
                    sel,
                    kind,
                })
            }
            Overlay::Prefs { sel } => self.settings_key(k, sel),
            Overlay::Packages => self.package_key(k),
            Overlay::Rtos => self.rtos_key(k),
            Overlay::Creator(mut st) => {
                let ctrl = has_control(k);
                if let Some(mut ed) = st.editing.take() {
                    match ed.handle(k) {
                        InputResult::Cancel => {}
                        InputResult::Submit => {
                            if st.sel == 0 {
                                st.name = LineInput::new(ed.text.trim());
                            } else {
                                let slot = Slot::ALL[st.sel - 1];
                                match Color::parse_str(&ed.text).or_else(|_| {
                                    ed.text
                                        .trim()
                                        .parse::<i64>()
                                        .map_err(|e| e.to_string())
                                        .and_then(Color::from_index)
                                }) {
                                    Ok(c) => {
                                        let mut s: SlotStyle = st.theme.style(slot);
                                        s.color = Some(c);
                                        st.theme.set_style(slot, s);
                                        st.error = None;
                                        self.apply_theme(&st.theme);
                                    }
                                    Err(e) => st.error = Some(e),
                                }
                            }
                        }
                        _ => st.editing = Some(ed),
                    }
                    return Some(Overlay::Creator(st));
                }
                let total = Slot::ALL.len() + 1;
                match k.code {
                    KeyCode::Esc => {
                        let t = self.config.theme.clone();
                        self.apply_theme_name(&t);
                        return None;
                    }
                    KeyCode::Char('s') if ctrl => match self.finish_creator(&st) {
                        Ok(p) => {
                            self.set_status(format!("saved theme to {p}"), false);
                            return None;
                        }
                        Err(e) => st.error = Some(e),
                    },
                    _ if up => st.sel = st.sel.saturating_sub(1),
                    _ if down => st.sel = (st.sel + 1).min(total - 1),
                    KeyCode::PageUp => st.sel = st.sel.saturating_sub(10),
                    KeyCode::PageDown => st.sel = (st.sel + 10).min(total - 1),
                    KeyCode::Enter => {
                        let current = if st.sel == 0 {
                            st.name.text.clone()
                        } else {
                            st.theme
                                .style(Slot::ALL[st.sel - 1])
                                .color
                                .map(|c| c.to_string().trim_matches('"').to_string())
                                .unwrap_or_default()
                        };
                        st.editing = Some(LineInput::new(current));
                    }
                    _ => {}
                }
                Some(Overlay::Creator(st))
            }
            Overlay::Completion {
                items,
                mut sel,
                prefix,
            } => match k.code {
                KeyCode::Esc => None,
                KeyCode::Up => {
                    sel = sel.saturating_sub(1);
                    Some(Overlay::Completion { items, sel, prefix })
                }
                KeyCode::Down => {
                    sel = (sel + 1).min(items.len().saturating_sub(1));
                    Some(Overlay::Completion { items, sel, prefix })
                }
                KeyCode::Enter | KeyCode::Tab => {
                    if let Some(item) = items.get(sel) {
                        let id = self.ws.active().id;
                        let n = prefix.chars().count();
                        if let Some(e) = self.active_editor() {
                            for _ in 0..n {
                                e.move_left(true, false);
                            }
                            e.insert_text(&item.insert);
                        }
                        self.lsp_changed(id);
                    }
                    None
                }
                _ => {
                    // keep typing: close and let the editor handle the key
                    self.editor_key_passthrough(k);
                    None
                }
            },
            Overlay::Info {
                title,
                text,
                mut scroll,
            } => match k.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => None,
                _ => {
                    if up {
                        scroll = scroll.saturating_sub(1);
                    } else if down {
                        scroll = scroll.saturating_add(1);
                    } else if k.code == KeyCode::PageDown {
                        scroll = scroll.saturating_add(10);
                    } else if k.code == KeyCode::PageUp {
                        scroll = scroll.saturating_sub(10);
                    }
                    Some(Overlay::Info {
                        title,
                        text,
                        scroll,
                    })
                }
            },
        }
    }

    fn editor_key_passthrough(&mut self, k: &KeyEvent) {
        if matches!(self.ws.active().content, Content::Editor(_)) {
            let id = self.ws.active().id;
            if let Some(c) = crate::input::typed_char(k)
                && let Some(e) = self.active_editor()
            {
                e.insert_char(c);
                self.lsp_changed(id);
            } else if k.code == KeyCode::Backspace
                && let Some(e) = self.active_editor()
            {
                e.backspace();
                self.lsp_changed(id);
            }
        }
    }

    fn prompt_submit(&mut self, kind: PromptKind, text: String) {
        if text.is_empty() && !matches!(kind, PromptKind::Programmer { .. }) {
            return;
        }
        match kind {
            PromptKind::NewProject => {
                match project::create_cpp_project(&project::sketchbook_dir(), &text) {
                    Ok(main) => self.open_path(main),
                    Err(e) => self.set_status(e, true),
                }
            }
            PromptKind::NewCmake { std } => self.create_cmake(&text, &std),
            PromptKind::NewRtos { os, board } => self.create_rtos(&text, os, &board),
            PromptKind::NewFile => {
                let p = expand_home(&text);
                match project::create_file(&p) {
                    Ok(()) => self.open_path(p),
                    Err(e) => self.set_status(e, true),
                }
            }
            PromptKind::Open => self.open_path(expand_home(&text)),
            PromptKind::GotoLine => match text.parse::<usize>() {
                Ok(n) => {
                    if let Some(e) = self.active_editor() {
                        e.goto_line(n);
                    }
                }
                Err(_) => self.set_status("enter a line number", true),
            },
            PromptKind::ImportPio => self.import_pio(expand_home(&text)),
            PromptKind::ThemeDownload => {
                self.set_status(format!("downloading theme '{text}'…"), false);
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = lowlvl_engine::net::fetch_theme(&text).await;
                    let _ = tx.send(AppEvent::ThemeFetched(r));
                });
            }
            PromptKind::Programmer { burn } => {
                if text.is_empty()
                    || text.starts_with('-')
                    || !text
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                {
                    self.set_status("enter a programmer id such as usbasp", true);
                    return;
                }
                if burn {
                    self.overlays.push(Overlay::Confirm {
                        title: "Burn bootloader?".into(),
                        body: format!("This erases the board's flash and rewrites fuses/bootloader using '{text}'.\nA wrong board or programmer can brick the chip. Continue?"),
                        kind: ConfirmKind::BurnBootloader { programmer: text },
                    });
                } else {
                    self.build(crate::jobs::Intent::UploadProgrammer(text));
                }
            }
        }
    }

    fn import_pio(&mut self, dir: PathBuf) {
        let ini = dir.join("platformio.ini");
        let res = std::fs::read_to_string(&ini)
            .map_err(|e| format!("{}: {e}", ini.display()))
            .and_then(|src| PioIni::parse(&src))
            .and_then(|parsed| {
                let name = dir
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "project".into());
                translate(&parsed, &name)
            });
        match res {
            Ok(imp) => {
                let out = dir.join(MANIFEST_FILE);
                if out.exists() {
                    self.set_status(format!("{} already exists", out.display()), true);
                    return;
                }
                match imp
                    .manifest
                    .to_toml()
                    .map(|t| std::fs::write(&out, format!("# Imported from platformio.ini\n{t}")))
                {
                    Ok(Ok(())) => {
                        let note = if imp.warnings.is_empty() {
                            String::new()
                        } else {
                            format!(" ({} notes — see Output)", imp.warnings.len())
                        };
                        if !imp.warnings.is_empty() {
                            let mut v = OutputView::new("Import notes");
                            for w in &imp.warnings {
                                v.push(w.clone(), LineKind::Info);
                            }
                            self.open_window(
                                WindowKey::Output("Import".into()),
                                Content::Output(Box::new(v)),
                            );
                        }
                        self.open_path(dir);
                        self.set_status(
                            format!("imported platformio.ini → lowlvl.toml{note}"),
                            false,
                        );
                    }
                    Ok(Err(e)) => self.set_status(e.to_string(), true),
                    Err(e) => self.set_status(e, true),
                }
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn confirm(&mut self, kind: ConfirmKind, yes: bool) {
        match kind {
            ConfirmKind::UninstallPlatform(p) => {
                if yes {
                    self.manager_install(ItemAction::Remove(p));
                }
            }
            ConfirmKind::CloseDirty(id) => {
                if yes && let Some(e) = self.editor_by_id(id) {
                    if e.path.is_none() {
                        self.set_status("use Save As first", true);
                        return;
                    }
                    if let Err(err) = e.save(None) {
                        self.set_status(err, true);
                        return;
                    }
                }
                if let Some(i) = self.ws.windows().iter().position(|w| w.id == id) {
                    self.close_index(i);
                }
            }
            ConfirmKind::QuitDirty => {
                if yes {
                    let mut failed = false;
                    for w in self.ws.windows_mut() {
                        if let Content::Editor(e) = &mut w.content
                            && e.is_dirty()
                            && e.save(None).is_err()
                        {
                            failed = true;
                        }
                    }
                    if failed {
                        self.set_status(
                            "some files could not be saved (untitled?) — not quitting",
                            true,
                        );
                        self.restart_requested = false;
                        return;
                    }
                }
                self.quit = true;
            }
            ConfirmKind::BurnBootloader { programmer } => {
                if yes {
                    self.burn_bootloader(programmer);
                }
            }
            ConfirmKind::InstallUpdate(rel) => {
                if yes {
                    self.install_update(*rel);
                }
            }
            ConfirmKind::DoctorInstall(plan) => {
                if yes {
                    self.install_doctor_dependency(*plan);
                }
            }
            ConfirmKind::DoctorUninstall(target) => {
                if yes {
                    self.uninstall_doctor_dependency(target);
                }
            }
            ConfirmKind::ImportPio(dir) => {
                if yes {
                    self.import_pio(dir);
                } else if let Ok((proj, file)) = Project::detect(&dir) {
                    self.env_name = None;
                    self.project = Some(proj);
                    if let Some(f) = file {
                        self.open_file(&f);
                    }
                }
            }
        }
    }

    fn picker_submit(&mut self, kind: PickerKind, value: String) {
        match kind {
            PickerKind::Mode => self.apply_mode(&value),
            PickerKind::Lesson => self.start_lesson(&value),
            PickerKind::NewKind
            | PickerKind::NewStd
            | PickerKind::NewRtos
            | PickerKind::NewBoard(_) => self.wizard_pick(kind, value),
            PickerKind::Board => {
                let env_name = match (&self.project, &self.env_name) {
                    (Some(p), Some(n))
                        if p.manifest.as_ref().is_some_and(|m| m.env.contains_key(n)) =>
                    {
                        n.clone()
                    }
                    _ => value
                        .rsplit(':')
                        .next()
                        .unwrap_or("default")
                        .chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                                c
                            } else {
                                '_'
                            }
                        })
                        .collect(),
                };
                let Some(p) = self.project.as_mut() else {
                    return;
                };
                match p.set_board(&env_name, &value) {
                    Ok(path) => {
                        self.env_name = Some(env_name);
                        if let Some(port) = self.connected_board().map(|p| p.name.clone()) {
                            self.choose_board(&port, &value, &value)
                        }
                        self.set_status(
                            format!("board {value} saved to {}", path.display()),
                            false,
                        );
                        self.lsp_restart();
                        self.open_port_picker();
                    }
                    Err(e) => self.set_status(e, true),
                }
            }
            PickerKind::Port => {
                self.selected_port = (value != "auto").then_some(value.clone());
                self.set_status(format!("port: {value}"), false);
                if let Some(plot) = self.pending_serial.take() {
                    if value == "auto" {
                        self.open_serial(plot);
                    } else {
                        self.open_serial_on(&value, plot);
                    }
                }
            }
            PickerKind::Baud(port) => self.set_baud(&port, &value),
            PickerKind::Env => {
                self.env_name = Some(value.clone());
                self.set_status(format!("environment: {value}"), false);
                self.lsp_restart();
            }
        }
    }

    // ---- background results ------------------------------------------------

    pub fn handle_background(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Toolchains(tc) => {
                self.toolchains = Some(*tc);
                self.maybe_check_boards();
                if let Some(p) = self.launch_path.take() {
                    self.open_path(p);
                } else {
                    self.lsp_restart();
                }
            }
            AppEvent::Storage(m) => self.storage_msg(m),
            AppEvent::Ports(p) => {
                if !self.config.studio.detect {
                    return;
                }
                self.boards.retain_unchanged(&self.ports, &p);
                self.ports = p;
                self.ports_changed();
                self.board_ports_changed();
            }
            AppEvent::BoardFailure { job, failure } => {
                if self.job.as_ref().is_some_and(|j| j.id == job) {
                    self.boards.failure = Some(failure);
                }
            }
            AppEvent::Catalog(c) => {
                if let Some(m) = self.manager_mut("boards")
                    && m.searching
                {
                    m.catalog = c;
                    m.refresh();
                }
            }
            AppEvent::BoardIdentified { id, name, fqbn } => self.board_identified(id, name, fqbn),
            AppEvent::BoardChecked {
                id,
                manual,
                check,
                result,
            } => self.board_checked(id, manual, check, result),
            AppEvent::Serial(ev) => self.serial_event(ev),
            AppEvent::Sim(ev) => self.sim_event(ev),
            AppEvent::Debug(ev) => self.debug_event(ev),
            AppEvent::Rtos(msg) => self.rtos_message(msg),
            AppEvent::PortBack { old, new } => self.port_back(&old, new),
            AppEvent::Decoded { port, lines } => self.decoded(&port, lines),
            AppEvent::BuildSizes(s) => self.build_sizes = s,
            AppEvent::Memory(r) => self.memory_ready(r),
            AppEvent::Update(m) => self.update_message(m),
            AppEvent::Job(msg) => self.job_message(msg),
            AppEvent::Lsp(ev) => self.lsp_event(ev),
            AppEvent::Doctor(report) => {
                if let Some(i) = self.ws.index_of(&WindowKey::Doctor)
                    && let Content::Doctor(view) = &mut self.ws.windows_mut()[i].content
                {
                    let first_dependency = report
                        .checks
                        .iter()
                        .position(|check| crate::views::doctor::is_dependency(&report, check));
                    let is_first_report = view.report.is_none();
                    view.report = Some(*report);
                    if is_first_report {
                        view.selected = first_dependency.unwrap_or(0);
                    } else {
                        view.selected = view.selected.min(
                            view.report
                                .as_ref()
                                .map_or(0, |report| report.checks.len())
                                .saturating_sub(1),
                        );
                    }
                }
            }
            AppEvent::Manager(m) => self.manager_message(m),
            AppEvent::ThemeFetched(r) => match r {
                Ok((file, text)) => {
                    let dir = self
                        .paths
                        .as_ref()
                        .map(lowlvl_core::paths::AppPaths::themes_dir);
                    match dir
                        .ok_or_else(|| "no config directory".to_string())
                        .and_then(|d| {
                            lowlvl_engine::net::save_theme(&d, &file, &text).map(|p| (d, p))
                        }) {
                        Ok((d, p)) => {
                            self.registry = lowlvl_core::theme::ThemeRegistry::load(Some(&d));
                            if let Ok((t, _)) = Theme::from_toml(&text) {
                                self.set_status(
                                    format!("installed theme '{}' ({})", t.name, p.display()),
                                    false,
                                );
                                let names = self.theme_names();
                                let sel = names.iter().position(|n| *n == t.name).unwrap_or(0);
                                self.apply_theme(&t);
                                self.overlays
                                    .retain(|o| !matches!(o, Overlay::ThemePicker { .. }));
                                self.overlays.push(Overlay::ThemePicker {
                                    sel,
                                    first_run: false,
                                    custom: None,
                                    previous: self.config.theme.clone(),
                                });
                            }
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
                Err(e) => self.set_status(format!("theme download failed: {e}"), true),
            },
            AppEvent::Formatted {
                window,
                version,
                result,
            } => {
                let save = self.format_then_save.remove(&window);
                match result {
                    Ok(text) => {
                        let mut applied = false;
                        if let Some(e) = self.editor_by_id(window)
                            && e.version == version
                        {
                            if text != e.text() {
                                e.replace_all_text(&text);
                                applied = true;
                            }
                        } else {
                            self.set_status("buffer changed while formatting; skipped", true);
                            return;
                        }
                        if applied {
                            self.lsp_changed(window);
                        }
                        if save {
                            if self.ws.active().id == window {
                                self.save_active(true);
                            }
                        } else {
                            self.set_status(
                                if applied {
                                    "formatted"
                                } else {
                                    "already formatted"
                                },
                                false,
                            );
                        }
                    }
                    Err(e) => {
                        self.set_status(format!("clang-format: {e}"), true);
                        if save && self.ws.active().id == window {
                            self.save_active(true);
                        }
                    }
                }
            }
            AppEvent::LspDbReady(r) => self.lsp_db_ready(r),
            AppEvent::Output { window, text, done } => {
                if let Some(o) = self.output_mut(&WindowKey::Output(window)) {
                    o.push(text, LineKind::Normal);
                    if done {
                        o.busy = false;
                    }
                }
            }
            AppEvent::Status { text, error } => self.set_status(text, error),
            AppEvent::Term(_) => {}
        }
    }

    fn manager_message(&mut self, msg: ManagerMsg) {
        match msg {
            ManagerMsg::Inventory(boards, catalog) => {
                if let Some(m) = self.manager_mut("boards") {
                    if m.searching && !catalog.is_empty() {
                        m.catalog = catalog;
                    }
                    m.boards = boards
                        .into_iter()
                        .map(|mut b| {
                            if let Some((name, _)) = crate::identity::XIAO
                                .iter()
                                .find(|(_, f)| b.fqbn.eq_ignore_ascii_case(f))
                            {
                                b.name = (*name).into()
                            }
                            b
                        })
                        .collect();
                    m.load_custom();
                    m.refresh();
                }
            }
            ManagerMsg::Boards(id, result) => {
                if self.pending_board_picker != Some(id) {
                    return;
                }
                self.pending_board_picker = None;
                match result {
                    Ok(boards) if boards.is_empty() => {
                        self.set_status("No boards found. Install a core in Boards Manager.", true)
                    }
                    Ok(boards) => {
                        // The popup is the only owner. Esc and Enter drop the whole list.
                        let items = boards
                            .into_iter()
                            .map(|b| (b.name, b.fqbn.clone(), b.fqbn))
                            .collect();
                        self.overlays.push(Overlay::Picker {
                            title: "Select Board".into(),
                            input: LineInput::default(),
                            items,
                            sel: 0,
                            kind: PickerKind::Board,
                        });
                    }
                    Err(e) => self.set_status(format!("board list: {e}"), true),
                }
            }
            ManagerMsg::DetectedPorts(_) => {}
            ManagerMsg::Installed(r) => {
                let (text, err) = match r {
                    Ok(t) => (t, false),
                    Err(e) => (e, true),
                };
                for name in ["boards", "libraries"] {
                    if let Some(m) = self.manager_mut(name) {
                        m.busy = false;
                        m.message = text.clone();
                    }
                }
                self.pending_board_picker = None;
                self.set_status(text, err);
                if std::mem::take(&mut self.desk.prune_offer) && !err {
                    self.open_storage(&[lowlvl_engine::storage::Category::UnusedChips]);
                }
            }
            other => {
                let (name, apply): (&'static str, ManagerUpdate) = match other {
                    ManagerMsg::Platforms(r) => (
                        "boards",
                        Box::new(move |m: &mut ManagerView| match r {
                            Ok(l) => {
                                m.installed_platforms = l;
                                if m.last_query.is_empty() {
                                    m.show_installed();
                                }
                                m.message =
                                    format!("{} platforms installed", m.installed_platforms.len());
                            }
                            Err(e) => m.message = e,
                        }),
                    ),
                    ManagerMsg::PlatformSearch(r) => (
                        "boards",
                        Box::new(move |m: &mut ManagerView| match r {
                            Ok(l) => {
                                if m.last_query.is_empty() {
                                    return;
                                }
                                m.message = format!("{} results", l.len());
                                m.set_platform_results(l);
                                if m.items.is_empty() {
                                    m.refresh();
                                    if m.items.is_empty() {
                                        m.begin_import();
                                    }
                                }
                            }
                            Err(e) => m.message = e,
                        }),
                    ),
                    ManagerMsg::Libraries(r) => (
                        "libraries",
                        Box::new(move |m: &mut ManagerView| match r {
                            Ok(l) => {
                                m.installed_libs = l;
                                if m.last_query.is_empty() {
                                    m.show_installed();
                                }
                                m.message =
                                    format!("{} libraries installed", m.installed_libs.len());
                            }
                            Err(e) => m.message = e,
                        }),
                    ),
                    ManagerMsg::LibrarySearch(q, r) => (
                        "libraries",
                        Box::new(move |m: &mut ManagerView| match r {
                            // A newer query replaced this one while it ran.
                            _ if m.last_query != q || m.query.text.trim() != q => {}
                            Ok(l) => {
                                m.message = format!(
                                    "{} registry matches for '{q}' · lookup only, nothing downloaded",
                                    l.len()
                                );
                                m.set_library_results(l);
                            }
                            Err(e) => m.message = e,
                        }),
                    ),
                    ManagerMsg::Known(list) => (
                        "libraries",
                        Box::new(move |m: &mut ManagerView| {
                            m.known = list.into_iter().map(|l| (l.name.clone(), l)).collect();
                            if m.last_query.is_empty() {
                                let sel = m.sel;
                                m.refresh();
                                m.sel = sel.min(m.items.len().saturating_sub(1));
                            }
                        }),
                    ),
                    _ => return,
                };
                if let Some(m) = self.manager_mut(name) {
                    m.busy = false;
                    apply(m);
                }
            }
        }
    }

    /// Recent-project helper used by tests and Home.
    pub fn project_kind_label(kind: ProjectKind) -> &'static str {
        match kind {
            ProjectKind::Sketch => "Arduino",
            ProjectKind::Manifest => "lowlvl.toml",
            ProjectKind::PlatformIo => "PlatformIO",
            ProjectKind::Plain => "C/C++",
        }
    }
}
