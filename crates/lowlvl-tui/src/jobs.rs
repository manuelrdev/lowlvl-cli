// SPDX-License-Identifier: Apache-2.0
//! Build, upload, run, debug, code-check, test and format jobs. Each job runs
//! as a tokio task that reports through `AppEvent::Job`; only one build job
//! runs at a time and `Primary+.` cancels it (killing the child process).

use crate::app::{App, ExternalCmd, RunningJob};
use crate::diag::Origin;
use crate::msg::{AppEvent, FollowUp, JobMsg, JobOutcome};
use crate::views::output::{LineKind, OutputView};
use crate::workspace::{Content, WindowKey};
use lowlvl_core::diag::{
    CPPCHECK_TEMPLATE, Diagnostic, Source, parse_clang_tidy, parse_cppcheck, parse_gcc,
};
use lowlvl_core::manifest::{Env, EnvKind};
use lowlvl_engine::arduino_cli::{ArduinoCli, CompileRequest, UploadRequest};
use lowlvl_engine::proc::{ProcEvent, ToolCommand};
use lowlvl_engine::project::{Project, ProjectKind};
use lowlvl_engine::toolchain::host::{HostBuild, HostCompiler, is_cpp};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::{self, UnboundedSender};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Verify,
    Upload,
    UploadProgrammer(String),
    Export,
    Debug,
}

/// Sends job output lines; cheap to clone into tasks.
#[derive(Clone)]
pub struct JobTx {
    pub id: u64,
    tx: UnboundedSender<AppEvent>,
}

impl JobTx {
    pub fn line(&self, text: impl Into<String>, error: bool) {
        let _ = self.tx.send(AppEvent::Job(JobMsg::Line {
            job: self.id,
            text: text.into(),
            error,
        }));
    }

    pub fn event(&self, ev: AppEvent) {
        let _ = self.tx.send(ev);
    }

    pub fn done(&self, outcome: JobOutcome) {
        let _ = self.tx.send(AppEvent::Job(JobMsg::Done {
            job: self.id,
            outcome: Box::new(outcome),
        }));
    }
}

fn exe_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Forward streamed process output to the job, collecting stderr text.
pub(crate) async fn forward(mut rx: mpsc::Receiver<ProcEvent>, jt: JobTx) -> (String, Option<i32>) {
    let mut err = String::new();
    let mut code = None;
    while let Some(ev) = rx.recv().await {
        match ev {
            ProcEvent::Stdout(l) => {
                if l.contains("This chip is ") && err.len() + l.len() < 1024 * 1024 {
                    err.push_str(&l);
                }
                jt.line(l, false)
            }
            ProcEvent::Stderr(l) => {
                if err.len() + l.len() < 1024 * 1024 {
                    err.push_str(&l);
                    err.push('\n');
                }
                jt.line(l, true);
            }
            ProcEvent::Exited(c) => code = c,
        }
    }
    (err, code)
}

#[derive(Clone)]
pub(crate) struct UploadTarget {
    root: PathBuf,
    sketch_dir: PathBuf,
    build_dir: PathBuf,
    fqbn: String,
}
impl App {
    /// For a loose-files folder: the active file, or else the most recently
    /// opened editor in that folder (so F9 works from the Build window too).
    fn plain_target(&self, root: &Path) -> Option<PathBuf> {
        let is_src = |p: &PathBuf| {
            p.starts_with(root)
                && matches!(
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(str::to_ascii_lowercase)
                        .as_deref(),
                    Some("c" | "cc" | "cpp" | "cxx" | "c++")
                )
        };
        self.ws.active().content_path().filter(is_src).or_else(|| {
            self.ws
                .windows()
                .iter()
                .rev()
                .filter_map(crate::workspace::Window::content_path)
                .find(is_src)
        })
    }

    fn current_project(&mut self) -> Option<Project> {
        // Prefer the project of the active editor.
        if let Some(path) = self.ws.active().content_path()
            && self
                .project
                .as_ref()
                .is_none_or(|p| !path.starts_with(&p.root))
            && let Ok((p, _)) = Project::detect(&path)
        {
            self.env_name = p.env(None).map(|(n, _)| n);
            self.project = Some(p);
        }
        self.project.clone()
    }

    /// Open/clear an Output window and register a running job.
    pub(crate) fn start_job(&mut self, window: &str, title: String) -> Option<JobTx> {
        if self.job.is_some() {
            self.set_status(
                crate::platform_hint("a job is already running (Primary+. or Alt+. cancels it)")
                    .into_owned(),
                true,
            );
            return None;
        }
        let editor = self.ws.active_index();
        let dock = matches!(window, "Build" | "Run" | "Tests")
            && matches!(self.ws.active().content, Content::Editor(_));
        let key = WindowKey::Output(window.into());
        let id = self.next_job;
        if self.ws.index_of(&key).is_some() {
            let _ = self.open_window(key.clone(), Content::Home);
        } else {
            self.open_window(
                key.clone(),
                Content::Output(Box::new(OutputView::new(window))),
            )?;
        }
        if let Some(o) = self.output_mut(&key) {
            o.clear();
            o.title = title;
            o.busy = true;
            o.job = Some(id);
            o.accepts_input = false;
        }
        if dock {
            self.desk.output = Some(self.ws.active().id);
            self.ws.focus(editor + 1);
        }
        Some(self.register_job(key))
    }

    pub(crate) fn register_job(&mut self, key: WindowKey) -> JobTx {
        let id = self.next_job;
        self.next_job += 1;
        // placeholder abort handle; replaced when the task is spawned
        let abort = tokio::spawn(async {}).abort_handle();
        self.job = Some(RunningJob {
            id,
            abort,
            stdin: None,
            window: key,
        });
        JobTx {
            id,
            tx: self.tx.clone(),
        }
    }

    pub(crate) fn set_job_task(&mut self, handle: tokio::task::AbortHandle) {
        if let Some(j) = &mut self.job {
            j.abort = handle;
        }
    }

    pub fn cancel_job(&mut self) {
        self.desk.example = None;
        if let Some(j) = self.job.take() {
            if matches!(&j.window,WindowKey::Output(name) if name=="Update"||name=="Doctor Removal")
            {
                self.job = Some(j);
                self.set_status("Finishing the file operation…", false);
                return;
            }
            if matches!(&j.window, WindowKey::Manager(_))
                || matches!(&j.window,WindowKey::Output(name) if name=="Manager")
            {
                for window in self.ws.windows_mut() {
                    if let Content::Manager(m) = &mut window.content {
                        m.busy = false;
                        m.message = "Install cancelled".into();
                    }
                }
            }
            j.abort.abort();
            self.restore_handoff();
            if let Some(o) = self.output_mut(&j.window) {
                o.progress.finish(false);
                o.busy = false;
                o.accepts_input = false;
                o.push("■ cancelled", LineKind::Error);
            }
            self.set_status("job cancelled", false);
        } else {
            self.set_status("nothing is running", false);
        }
    }

    fn resolve_port(&self, env: &Env) -> Option<String> {
        if let Some(port) = &self.selected_port
            && self.ports.iter().any(|p| p.name == *port)
        {
            return Some(port.clone());
        }
        if let Some(p) = env.upload_port.as_ref().filter(|p| p.as_str() != "auto") {
            return Some(p.clone());
        }
        if let Some(p) = &self.selected_port {
            return Some(p.clone());
        }
        self.default_board_port()
    }

    /// Verify / upload / export / debug for the current project.
    pub fn build(&mut self, intent: Intent) {
        if self.job.is_some() {
            self.set_status("Wait for the current job", false);
            return;
        }
        if intent == Intent::Upload && !self.run_available() {
            self.no_board(crate::noboard::BoardTool::Upload);
            return;
        }
        let tabs = self.editor_tabs();
        if tabs.len() > 1 && matches!(intent, Intent::Verify | Intent::Upload) {
            let sel = tabs
                .iter()
                .position(|i| *i == self.ws.active_index())
                .unwrap_or_default();
            self.desk.choice = Some(crate::sections::Choice::Run(
                intent,
                sel,
                self.target_rows(),
            ));
            return;
        }
        if !tabs.contains(&self.ws.active_index())
            && let Some(i) = tabs.first()
        {
            self.ws.focus(i + 1);
        }
        self.build_selected(intent)
    }
    pub(crate) fn build_selected(&mut self, intent: Intent) {
        self.switch_context();
        let home = self.package_root();
        self.desk.example = None;
        self.desk.staged = None;
        self.boards.retry = false;
        if let Some(ed) = self.active_editor().filter(|e| e.is_example_preview) {
            let file = match ed.stage_example(&home) {
                Ok(p) => p,
                Err(e) => {
                    self.set_status(e.to_string(), true);
                    return;
                }
            };
            let run = ed.example_run.clone();
            let Ok((mut pr, Some(file))) = Project::detect(&file) else {
                self.set_status("Cannot load staged example", true);
                return;
            };
            self.desk.example = run;
            pr.main_file = Some(file.clone());
            self.project = Some(pr);
            self.env_name = None;
            self.desk.source = Some(file);
            self.build_inner(intent);
            if self.job.is_none() {
                self.desk.example = None;
            }
            return;
        }
        if self.active_editor().is_some_and(|e| e.path.is_none()) {
            self.saving(false);
            return;
        }
        self.desk.source = self.ws.active().content_path();
        if let Some(path) = &self.desk.source {
            if let Ok((detected, _)) = Project::detect(path) {
                if self
                    .project
                    .as_ref()
                    .is_none_or(|p| p.root != detected.root || p.kind != detected.kind)
                {
                    self.project = Some(detected);
                }
                if let Some(project) = &mut self.project {
                    project.main_file = Some(path.clone());
                }
            } else {
                self.set_status("Cannot detect selected project", true);
                return;
            }
        }
        self.desk.staged = None;
        self.boards.retry = false;
        self.build_inner(intent)
    }
    fn target_label(&self) -> String {
        self.desk
            .source
            .as_ref()
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    fn build_inner(&mut self, intent: Intent) {
        if self.boards.probing {
            self.set_status("Identifying USB chip… retry in a moment", false);
            return;
        }
        let Some(project) = self.current_project() else {
            self.set_status("open a sketch or project first", true);
            return;
        };
        if let Err(e) = self.save_project_files() {
            self.set_status(e, true);
            return;
        }
        let Some((env_name, mut env)) = project.env(self.env_name.as_deref()) else {
            self.set_status("this project has no environment — import platformio.ini or add [env.*] to lowlvl.toml", true);
            return;
        };
        if project.kind == ProjectKind::Plain
            && let Some(path) = self.desk.source.as_ref().or(project.main_file.as_ref())
            && sketch_source(path)
        {
            env.kind = EnvKind::Arduino;
        }
        match env.kind {
            EnvKind::Arduino => {
                if let Some(f) = self.resolve_port(&env).and_then(|p| self.board_target(&p)) {
                    env.fqbn = Some(f);
                }
                self.build_arduino(&project, &env_name, &env, intent)
            }
            EnvKind::Host => self.build_host(&project, &env_name, &env, intent),
            EnvKind::Pio => self.build_pio(&project, &env_name, intent),
            EnvKind::Cmake => self.build_cmake(&project, &env, intent),
            EnvKind::West => self.build_west(&project, &env, intent),
        }
    }

    fn build_arduino(&mut self, project: &Project, env_name: &str, env: &Env, intent: Intent) {
        let Some(cli_path) = self
            .toolchains
            .as_ref()
            .and_then(|t| t.path("arduino-cli"))
            .map(Path::to_path_buf)
        else {
            self.set_status(
                "arduino-cli not found — open Environment Doctor for the install command",
                true,
            );
            return;
        };
        if matches!(intent, Intent::Upload | Intent::Debug) && !self.board_present() {
            self.no_board(crate::noboard::BoardTool::Upload);
            return;
        }
        if env.fqbn.is_none() {
            self.set_status("no board selected — choose one now", true);
            self.dispatch(lowlvl_core::keymap::Action::SelectBoardPort);
            return;
        };
        let needs_port = matches!(
            intent,
            Intent::Upload | Intent::UploadProgrammer(_) | Intent::Debug
        );
        let port = if needs_port {
            match self.resolve_port(env) {
                Some(p) => Some(p),
                None => {
                    self.set_status(
                        "no serial port found — connect the board or pick a port",
                        true,
                    );
                    self.open_port_picker();
                    return;
                }
            }
        } else {
            None
        };
        let mut sketch = project.root.clone();
        let main = project.root.join(format!("{}.ino", project.name));
        if !main.is_file()
            || self
                .desk
                .source
                .as_ref()
                .is_some_and(|p| p != &main && p.extension().is_some_and(|x| x == "ino"))
        {
            let Some(src) = self
                .desk
                .source
                .as_ref()
                .or(project.main_file.as_ref())
                .filter(|p| sketch_source(p))
            else {
                self.set_status("Open a sketch with setup() and loop()", true);
                return;
            };
            let mut stage = || -> std::io::Result<tempfile::TempDir> {
                let temp = tempfile::tempdir()?;
                sketch = temp.path().join("Sketch");
                std::fs::create_dir(&sketch)?;
                std::fs::copy(src, sketch.join("Sketch.ino"))?;
                Ok(temp)
            };
            match stage() {
                Ok(dir) => self.desk.staged = Some(dir),
                Err(e) => {
                    self.set_status(e.to_string(), true);
                    return;
                }
            }
        }
        if intent == Intent::Upload
            && let Some(p) = &port
            && self.sim_native_upload(p, &sketch)
        {
            return;
        }
        let build_dir = project.build_dir(env_name);
        let mut req = match CompileRequest::from_env(&sketch, env) {
            Ok(r) => r,
            Err(e) => {
                self.set_status(e.to_string(), true);
                return;
            }
        };
        self.desk.built = Some(UploadTarget {
            root: project.root.clone(),
            sketch_dir: sketch.clone(),
            build_dir: build_dir.clone(),
            fqbn: req.fqbn.clone(),
        });
        req.build_path = Some(build_dir.clone());
        req.export_binaries = intent == Intent::Export;
        req.optimize_for_debug = intent == Intent::Debug;
        let follow = match (&intent, &port) {
            (Intent::Upload, Some(p)) => FollowUp::Upload {
                port: p.clone(),
                programmer: env.programmer.clone(),
            },
            (Intent::UploadProgrammer(prog), Some(p)) => FollowUp::Upload {
                port: p.clone(),
                programmer: Some(prog.clone()),
            },
            (Intent::Debug, Some(p)) => {
                let cli = ArduinoCli::new(&cli_path);
                match cli.debug_args(&req.fqbn, p, &project.root, &build_dir) {
                    Ok(args) => FollowUp::Suspend {
                        program: cli_path.clone(),
                        args,
                        cwd: project.root.clone(),
                    },
                    Err(e) => {
                        self.set_status(e.to_string(), true);
                        return;
                    }
                }
            }
            _ => FollowUp::None,
        };
        let Some(jt) = self.start_job(
            "Build",
            format!("Build · {} → {}", self.target_label(), req.fqbn),
        ) else {
            return;
        };
        let libraries = self.package_root().join("libraries");
        let task = tokio::spawn(async move {
            let cli = ArduinoCli::new(&cli_path);
            jt.line(
                format!("Compiling {} for {}…", req.sketch_dir.display(), req.fqbn),
                false,
            );
            let res = cli.compile_with_libraries(&req, &libraries).await;
            match res {
                Ok(r) => {
                    for l in r.compiler_out.lines() {
                        jt.line(l, false);
                    }
                    for l in r.compiler_err.lines() {
                        jt.line(l, true);
                    }
                    jt.event(AppEvent::BuildSizes(
                        r.sections
                            .iter()
                            .map(|s| (s.name.clone(), s.size, s.max_size))
                            .collect(),
                    ));
                    let mut summary = if r.success {
                        "✔ Compilation finished".to_string()
                    } else {
                        "✖ Compilation failed".to_string()
                    };
                    for s in &r.sections {
                        if s.max_size > 0 {
                            let label = if s.name == "text" {
                                "program storage"
                            } else {
                                "dynamic memory"
                            };
                            summary.push_str(&format!(
                                " · {label} {} / {} bytes ({}%)",
                                s.size,
                                s.max_size,
                                s.size * 100 / s.max_size
                            ));
                        }
                    }
                    if let Some(e) = &r.error
                        && !r.success
                    {
                        jt.line(e.clone(), true);
                    }
                    if intent == Intent::Export && r.success {
                        jt.line(
                            format!(
                                "binaries exported to {}",
                                req.sketch_dir.join("build").display()
                            ),
                            false,
                        );
                    }
                    jt.done(JobOutcome {
                        success: r.success,
                        summary,
                        diagnostics: Some((Origin::Build, r.diagnostics.items().to_vec())),
                        follow: if r.success { follow } else { FollowUp::None },
                    });
                }
                Err(e) => jt.done(JobOutcome {
                    success: false,
                    summary: format!("✖ {e}"),
                    diagnostics: None,
                    follow: FollowUp::None,
                }),
            }
        });
        self.set_job_task(task.abort_handle());
    }

    fn build_host(&mut self, project: &Project, env_name: &str, env: &Env, intent: Intent) {
        let Some(tc) = self.toolchains.clone() else {
            self.set_status("still detecting toolchains…", true);
            return;
        };
        let pref = env.compiler.clone().unwrap_or_else(|| "auto".into());
        let Some(compiler) = HostCompiler::pick(&tc, &pref) else {
            self.set_status(
                format!("no host C/C++ compiler ({pref}) found — see Environment Doctor"),
                true,
            );
            return;
        };
        let sources: Vec<PathBuf> = if project.kind == ProjectKind::Plain {
            if let Some(src) = &self.desk.source {
                if !src.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                    matches!(
                        s.to_ascii_lowercase().as_str(),
                        "c" | "cc" | "cpp" | "cxx" | "c++"
                    )
                }) {
                    self.set_status("Select a C or C++ source tab to build", true);
                    return;
                }
                vec![src.clone()]
            } else {
                self.plain_target(&project.root).into_iter().collect()
            }
        } else {
            project.host_sources(env)
        };
        if sources.is_empty() {
            self.set_status("no C/C++ sources to build", true);
            return;
        }
        // Compile canonical paths, so the debug info names files the way the
        // editor (and its breakpoints) does. LLDB matches breakpoint files by
        // full path, and /var vs /private/var (or any symlinked folder) would
        // otherwise leave every breakpoint unresolved.
        let sources: Vec<_> = sources
            .into_iter()
            .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
            .collect();
        let build_dir = project.build_dir(env_name);
        let stem = if project.kind == ProjectKind::Plain {
            sources[0]
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "a".into())
        } else {
            project.name.clone()
        };
        let single = project.kind == ProjectKind::Plain;
        let mut flags = env.build_flags.clone();
        if single {
            // Single-file mode: -Wall -Wextra -g plus the toolbar's -O level.
            flags.extend(lowlvl_engine::cpp::single_file_flags(
                &self.config.studio.optimization,
            ));
        } else if intent == Intent::Debug {
            flags.push("-g".to_string());
        }
        if !single
            && (intent == Intent::Debug || !flags.iter().any(|s| s.starts_with("-O")))
            && matches!(
                self.config.studio.optimization.as_str(),
                "-Og" | "-O2" | "-O0" | "-Os" | "-Oz"
            )
        {
            flags.push(self.config.studio.optimization.clone());
        }
        let hb_source = sources[0].clone();
        let hb = HostBuild {
            compiler,
            sources,
            output: if single {
                lowlvl_engine::cpp::single_file_output(&self.package_root(), &hb_source)
            } else {
                build_dir.join(exe_name(&stem))
            },
            std: env.std.clone(),
            flags,
            include_dirs: project.include_dirs(),
        };
        let follow = match intent {
            Intent::Upload => FollowUp::Run(hb.output.clone()),
            Intent::Debug => FollowUp::Debug {
                exe: hb.output.clone(),
                cwd: project.root.clone(),
            },
            _ => FollowUp::None,
        };
        let Some(jt) = self.start_job(
            "Build",
            format!(
                "Build · {} · host ({:?})",
                self.target_label(),
                hb.compiler.family
            ),
        ) else {
            return;
        };
        let task = tokio::spawn(async move {
            if let Err(e) = std::fs::create_dir_all(&build_dir) {
                jt.done(JobOutcome {
                    success: false,
                    summary: format!("✖ {}: {e}", build_dir.display()),
                    diagnostics: None,
                    follow: FollowUp::None,
                });
                return;
            }
            let _ = hb.write_compile_commands(&build_dir);
            let cmd = hb.command();
            jt.line(
                format!(
                    "{} {}",
                    cmd.program().display(),
                    cmd.arg_list()
                        .iter()
                        .map(|a| a.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                false,
            );
            match hb.compile().await {
                Ok(r) => {
                    for l in r.output.stdout_lossy().lines() {
                        jt.line(l, false);
                    }
                    for l in r.output.stderr_lossy().lines() {
                        jt.line(l, true);
                    }
                    let ok = r.exe.is_some();
                    jt.done(JobOutcome {
                        success: ok,
                        summary: if ok {
                            format!("✔ Built {}", hb.output.display())
                        } else {
                            "✖ Build failed".into()
                        },
                        diagnostics: Some((Origin::Build, r.diagnostics.items().to_vec())),
                        follow: if ok { follow } else { FollowUp::None },
                    });
                }
                Err(e) => jt.done(JobOutcome {
                    success: false,
                    summary: format!("✖ {e}"),
                    diagnostics: None,
                    follow: FollowUp::None,
                }),
            }
        });
        self.set_job_task(task.abort_handle());
    }

    fn build_pio(&mut self, project: &Project, env_name: &str, intent: Intent) {
        let Some(pio) = self
            .toolchains
            .as_ref()
            .and_then(|t| t.path("pio"))
            .map(Path::to_path_buf)
        else {
            self.set_status(
                "this environment needs PlatformIO Core (`pio`), which was not found",
                true,
            );
            return;
        };
        let mut args = vec!["run".to_string(), "-e".to_string(), env_name.to_string()];
        match intent {
            Intent::Upload => args.extend(["-t".into(), "upload".into()]),
            Intent::Verify | Intent::Export => {}
            _ => {
                self.set_status(
                    "only Verify and Upload are supported for PlatformIO environments",
                    true,
                );
                return;
            }
        }
        let root = project.root.clone();
        let port = if intent == Intent::Upload {
            self.monitor_port()
        } else {
            None
        };
        let home = self.package_root();
        let Some(jt) = self.start_job(
            "Build",
            format!("pio · {} · {env_name}", self.target_label()),
        ) else {
            return;
        };
        if let Some(p) = &port {
            self.release_port(p);
            args.extend(["--upload-port".into(), p.clone()]);
        }
        let task = tokio::spawn(async move {
            let _lock = if let Some(p) = port {
                match crate::detach::reserve(&home, &p).await {
                    Ok(lock) => Some(lock),
                    Err(err) => {
                        jt.done(JobOutcome {
                            success: false,
                            summary: err.to_string(),
                            diagnostics: None,
                            follow: FollowUp::None,
                        });
                        return;
                    }
                }
            } else {
                None
            };
            let (tx, rx) = mpsc::channel(256);
            let cmd = ToolCommand::new(&pio)
                .args(&args)
                .cwd(&root)
                .timeout(Duration::from_secs(3600));
            let fwd = tokio::spawn(forward(rx, jt.clone()));
            let res = cmd.stream(tx).await;
            let (err, _) = fwd.await.unwrap_or_default();
            let diags = parse_gcc(err.as_bytes(), Source::Compiler);
            let ok = matches!(res, Ok(Some(0)));
            jt.done(JobOutcome {
                success: ok,
                summary: match res {
                    Ok(Some(0)) => "✔ pio finished".into(),
                    Ok(c) => format!("✖ pio exited with {c:?}"),
                    Err(e) => format!("✖ {e}"),
                },
                diagnostics: Some((Origin::Build, diags)),
                follow: FollowUp::None,
            });
        });
        self.set_job_task(task.abort_handle());
    }

    /// Route job output and completion.
    pub fn job_message(&mut self, msg: JobMsg) {
        let current = self.job.as_ref().map(|j| (j.id, j.window.clone()));
        match msg {
            JobMsg::Line { job, text, error } => {
                self.rtos_feed_line(&text);
                if let Some((id, WindowKey::Manager(name))) = &current
                    && *id == job
                {
                    if let Some(m) = self.manager_mut(name) {
                        m.message = text.chars().take(180).collect();
                    }
                    return;
                }
                if matches!(&current,Some((id,WindowKey::Output(name))) if *id==job && name=="Board update")
                {
                    self.board_line(text);
                    return;
                }
                if !error
                    && matches!(&current,Some((id,WindowKey::Output(name))) if *id==job&&name=="Run")
                {
                    let p = self.host_view();
                    if !p.paused {
                        p.data.push_line(&text);
                    }
                }
                if let Some((id, key)) = current
                    && id == job
                    && let Some(o) = self.output_mut(&key)
                {
                    o.push(
                        text,
                        if error {
                            LineKind::Error
                        } else {
                            LineKind::Normal
                        },
                    );
                }
            }
            JobMsg::Done { job, outcome } => {
                let Some((id, key)) = current else { return };
                if id != job {
                    return;
                }
                self.job = None;
                if matches!(&key,WindowKey::Output(name) if name=="Board update") {
                    self.restore_handoff();
                    self.board_finished(outcome.success, outcome.summary);
                    return;
                }
                if let Some(o) = self.output_mut(&key) {
                    o.progress.finish(outcome.success);
                    o.busy = false;
                    o.accepts_input = false;
                    o.push(
                        outcome.summary.clone(),
                        if outcome.success {
                            LineKind::Success
                        } else {
                            LineKind::Error
                        },
                    );
                }
                self.set_status(outcome.summary.clone(), !outcome.success);
                if let Some((origin, diags)) = outcome.diagnostics {
                    let has = diags
                        .iter()
                        .any(|d| d.severity <= lowlvl_core::diag::Severity::Warning);
                    self.diags
                        .set(origin, diags, self.config.diagnostics.toast_timeout_ms);
                    if has {
                        self.banner_armed = true;
                        if self
                            .styles()
                            .contains(&lowlvl_core::config::DiagnosticStyle::Drawer)
                        {
                            self.diags.drawer_open = true;
                        }
                    }
                }
                self.lsp_after_build();
                // give a port released for an upload back to the monitor
                self.restore_handoff();
                self.follow_up(outcome.follow);
                if self.job.is_none() {
                    self.desk.example = None;
                }
                self.maybe_check_boards();
            }
        }
    }

    fn follow_up(&mut self, f: FollowUp) {
        match f {
            FollowUp::RetryChip(port, chip, root) => {
                if !self.boards.retry
                    && self.project.as_ref().is_some_and(|p| p.root == root)
                    && self.ports.iter().any(|p| p.name == port)
                    && let Some(b) = crate::identity::resolve(
                        &chip,
                        self.desk
                            .built
                            .as_ref()
                            .is_some_and(|t| t.fqbn.contains("XIAO")),
                    )
                {
                    self.choose_board(&port, &b.fqbn, &b.name);
                    self.boards.retry = true;
                    self.set_status(
                        format!("Detected {chip} on {port} — switching target & retrying upload…"),
                        false,
                    );
                    self.build_inner(Intent::Upload)
                }
            }
            FollowUp::None => {}
            FollowUp::Upload { port, programmer } => self.upload(port, programmer),
            FollowUp::Run(exe) => self.run_program(exe),
            FollowUp::Debug { exe, cwd } => self.start_debug(exe, cwd, Vec::new()),
            FollowUp::Suspend { program, args, cwd } => {
                self.suspend = Some(ExternalCmd {
                    program,
                    args,
                    cwd: Some(cwd),
                    reload: None,
                });
            }
        }
    }

    fn upload(&mut self, port: String, programmer: Option<String>) {
        let Some(UploadTarget {
            root,
            sketch_dir,
            build_dir,
            fqbn,
        }) = self.desk.built.clone()
        else {
            return;
        };
        if self.board_target(&port).is_some_and(|f| f != fqbn) {
            self.set_status("Target changed. Verify again before uploading.", true);
            return;
        }
        if self.sim_for(&port).is_some() {
            match crate::simglue::built_hex(&build_dir) {
                Some(hex) => self.sim_flash(lowlvl_core::simlink::FirmwareFormat::Hex, hex, fqbn),
                None => self.set_status(format!("no .hex image in {}", build_dir.display()), true),
            }
            return;
        }
        let Some(cli_path) = self
            .toolchains
            .as_ref()
            .and_then(|t| t.path("arduino-cli"))
            .map(Path::to_path_buf)
        else {
            return;
        };
        let up = UploadRequest {
            sketch_dir,
            fqbn: fqbn.clone(),
            port: port.clone(),
            programmer,
            input_dir: Some(build_dir),
        };
        let args = match up.args() {
            Ok(a) => a,
            Err(e) => {
                self.set_status(e.to_string(), true);
                return;
            }
        };
        // Stream human-readable progress instead of the final JSON blob.
        let args: Vec<String> = {
            let mut v = Vec::with_capacity(args.len());
            let mut skip = false;
            for a in args {
                if skip {
                    skip = false;
                    continue;
                }
                if a == "--format" {
                    skip = true;
                    continue;
                }
                v.push(a);
            }
            v
        };
        let Some(jt) = self.start_job(
            "Build",
            format!("Upload · {} → {fqbn} · {port}", self.target_label()),
        ) else {
            return;
        };
        self.release_port(&port);
        let home = self.package_root();
        let task = tokio::spawn(async move {
            let _reservation = match crate::detach::reserve(&home, &port).await {
                Ok(lock) => lock,
                Err(err) => {
                    jt.done(JobOutcome {
                        success: false,
                        summary: err.to_string(),
                        diagnostics: None,
                        follow: FollowUp::None,
                    });
                    return;
                }
            };
            jt.line(format!("Uploading to {port}…"), false);
            let (tx, rx) = mpsc::channel(256);
            let cmd = ArduinoCli::new(&cli_path)
                .command()
                .args(&args)
                .timeout(Duration::from_secs(600));
            let fwd = tokio::spawn(forward(rx, jt.clone()));
            let res = cmd.stream(tx).await;
            let (err, _) = fwd.await.unwrap_or_default();
            let ok = matches!(res, Ok(Some(0)));
            let mut summary = if ok {
                format!("✔ Upload to {port} complete")
            } else {
                format!("✖ Upload to {port} failed")
            };
            if !ok && (err.contains("ermission denied") || err.contains("Access is denied")) {
                summary.push_str(
                    " — permission denied: see Environment Doctor for the serial-group fix",
                );
            } else if !ok && err.contains("busy") {
                summary.push_str(" — port busy: close other serial monitors");
            }
            jt.done(JobOutcome {
                success: ok,
                summary,
                diagnostics: None,
                follow: if !ok && let Some(chip) = crate::identity::mismatch(&err) {
                    FollowUp::RetryChip(port, chip, root)
                } else {
                    FollowUp::None
                },
            });
        });
        self.set_job_task(task.abort_handle());
    }

    pub fn burn_bootloader(&mut self, programmer: String) {
        let Some(project) = self.current_project() else {
            return;
        };
        let Some((_, env)) = project.env(self.env_name.as_deref()) else {
            return;
        };
        let Some(fqbn) = env.fqbn.clone() else {
            self.set_status("select a board first", true);
            return;
        };
        let Some(port) = self.resolve_port(&env) else {
            self.set_status("no port selected", true);
            return;
        };
        let Some(cli_path) = self
            .toolchains
            .as_ref()
            .and_then(|t| t.path("arduino-cli"))
            .map(Path::to_path_buf)
        else {
            return;
        };
        let cmd = match ArduinoCli::new(&cli_path).burn_bootloader_cmd(&fqbn, &port, &programmer) {
            Ok(c) => c,
            Err(e) => {
                self.set_status(e.to_string(), true);
                return;
            }
        };
        let Some(jt) = self.start_job(
            "Build",
            format!("Burn bootloader · {fqbn} via {programmer}"),
        ) else {
            return;
        };
        self.release_port(&port);
        let task = tokio::spawn(async move {
            let (tx, rx) = mpsc::channel(256);
            let fwd = tokio::spawn(forward(rx, jt.clone()));
            let res = cmd.stream(tx).await;
            let _ = fwd.await;
            let ok = matches!(res, Ok(Some(0)));
            jt.done(JobOutcome {
                success: ok,
                summary: if ok {
                    "✔ Bootloader burned".into()
                } else {
                    "✖ Burn bootloader failed".into()
                },
                diagnostics: None,
                follow: FollowUp::None,
            });
        });
        self.set_job_task(task.abort_handle());
    }

    fn host_view(&mut self) -> &mut crate::views::serial::PlotView {
        use crate::views::serial::{HOST, PlotView};
        if let Some(i) = self.ws.index_of(&WindowKey::Plot(HOST.into()))
            && let Content::Plot(view) = &mut self.ws.windows_mut()[i].content
        {
            return view;
        }
        self.host_plot
            .get_or_insert_with(|| Box::new(PlotView::new(HOST)))
    }
    fn run_program(&mut self, exe: PathBuf) {
        let Some(jt) = self.start_job("Run", format!("Run · {}", exe.display())) else {
            return;
        };
        let (tx, rx) = mpsc::channel(256);
        let cwd = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        let cwd = self.project.as_ref().map(|p| p.root.clone()).unwrap_or(cwd);
        match ToolCommand::new(&exe).cwd(&cwd).spawn_interactive(tx) {
            Ok(inter) => {
                *self.host_view() = crate::views::serial::PlotView::new(crate::views::serial::HOST);
                let (in_tx, mut in_rx) = mpsc::unbounded_channel::<Vec<u8>>();
                if let Some(mut stdin) = inter.stdin {
                    tokio::spawn(async move {
                        use tokio::io::AsyncWriteExt;
                        while let Some(bytes) = in_rx.recv().await {
                            if stdin.write_all(&bytes).await.is_err()
                                || stdin.flush().await.is_err()
                            {
                                break;
                            }
                        }
                    });
                }
                let jt2 = jt.clone();
                let child = inter.task;
                let task = tokio::spawn(async move {
                    let fwd = tokio::spawn(forward(rx, jt2.clone()));
                    let res = child.await;
                    let _ = fwd.await;
                    let summary = match res {
                        Ok(Ok(Some(c))) => format!("■ process exited with code {c}"),
                        Ok(Ok(None)) => "■ process terminated by a signal".into(),
                        Ok(Err(e)) => format!("✖ {e}"),
                        Err(_) => "■ stopped".into(),
                    };
                    let ok = summary.ends_with("code 0");
                    jt2.done(JobOutcome {
                        success: ok,
                        summary,
                        diagnostics: None,
                        follow: FollowUp::None,
                    });
                });
                self.set_job_task(task.abort_handle());
                if let Some(j) = &mut self.job {
                    j.stdin = Some(in_tx);
                }
                let key = WindowKey::Output("Run".into());
                if let Some(o) = self.output_mut(&key) {
                    o.accepts_input = true;
                }
            }
            Err(e) => jt.done(JobOutcome {
                success: false,
                summary: format!("✖ {e}"),
                diagnostics: None,
                follow: FollowUp::None,
            }),
        }
    }

    pub fn code_check(&mut self) {
        let Some(project) = self.current_project() else {
            self.set_status("open a project first", true);
            return;
        };
        let Some(tc) = self.toolchains.clone() else {
            return;
        };
        let files: Vec<PathBuf> = match project.kind {
            ProjectKind::Plain => self.plain_target(&project.root).into_iter().collect(),
            _ => lowlvl_engine::project::list_sources(&project.root)
                .into_iter()
                .filter(|p| !p.starts_with(project.root.join("test")))
                .collect(),
        };
        if files.is_empty() {
            self.set_status("no sources to check", true);
            return;
        }
        let has_ino = files
            .iter()
            .any(|f| f.extension().is_some_and(|e| e == "ino"));
        let env = project.env(self.env_name.as_deref());
        let host_db = env
            .as_ref()
            .filter(|(_, e)| e.kind == EnvKind::Host)
            .map(|(n, _)| project.build_dir(n));
        let (cmd, tidy) = if let (Some(tidy), Some(db), false) =
            (tc.path("clang-tidy"), host_db.as_ref(), has_ino)
        {
            if !db.join("compile_commands.json").is_file() {
                self.set_status(
                    "run Verify once so clang-tidy has compile_commands.json",
                    true,
                );
                return;
            }
            let mut args = vec![format!("-p={}", db.display()), "--quiet".into()];
            args.extend(files.iter().map(|f| f.display().to_string()));
            (ToolCommand::new(tidy).args(args), true)
        } else if let Some(cpp) = tc.path("cppcheck") {
            let mut args = vec![
                "--enable=warning,style,performance,portability".to_string(),
                "--inline-suppr".into(),
                "--quiet".into(),
                "--language=c++".into(),
                format!("--template={CPPCHECK_TEMPLATE}"),
            ];
            for inc in project.include_dirs() {
                args.push(format!("-I{}", inc.display()));
            }
            args.extend(files.iter().map(|f| f.display().to_string()));
            (ToolCommand::new(cpp).args(args), false)
        } else {
            self.set_status(
                "Code Check needs clang-tidy (host projects) or cppcheck — see Environment Doctor",
                true,
            );
            return;
        };
        let name = if tidy { "clang-tidy" } else { "cppcheck" };
        let Some(jt) = self.start_job(
            "Check",
            format!("Code Check · {name} · {} files", files.len()),
        ) else {
            return;
        };
        let task = tokio::spawn(async move {
            match cmd.timeout(Duration::from_secs(900)).run().await {
                Ok(out) => {
                    let text = if tidy {
                        out.stdout.clone()
                    } else {
                        out.stderr.clone()
                    };
                    for l in String::from_utf8_lossy(&text).lines() {
                        jt.line(l, false);
                    }
                    let diags: Vec<Diagnostic> = if tidy {
                        parse_clang_tidy(&text)
                    } else {
                        parse_cppcheck(&text)
                    };
                    let n = diags.len();
                    jt.done(JobOutcome {
                        success: true,
                        summary: if n == 0 {
                            format!("✔ {name}: no findings")
                        } else {
                            format!("{name}: {n} findings")
                        },
                        diagnostics: Some((Origin::Check, diags)),
                        follow: FollowUp::None,
                    });
                }
                Err(e) => jt.done(JobOutcome {
                    success: false,
                    summary: format!("✖ {e}"),
                    diagnostics: None,
                    follow: FollowUp::None,
                }),
            }
        });
        self.set_job_task(task.abort_handle());
    }

    pub fn run_tests(&mut self) {
        let Some(project) = self.current_project() else {
            self.set_status("open a project first", true);
            return;
        };
        let env = project.env(self.env_name.as_deref());
        if let Some((name, e)) = &env
            && e.kind == EnvKind::Pio
        {
            let Some(pio) = self
                .toolchains
                .as_ref()
                .and_then(|t| t.path("pio"))
                .map(Path::to_path_buf)
            else {
                self.set_status("`pio` not found", true);
                return;
            };
            let root = project.root.clone();
            let args = vec!["test".to_string(), "-e".into(), name.clone()];
            let Some(jt) = self.start_job("Tests", format!("pio test · {name}")) else {
                return;
            };
            let task = tokio::spawn(async move {
                let (tx, rx) = mpsc::channel(256);
                let fwd = tokio::spawn(forward(rx, jt.clone()));
                let res = ToolCommand::new(&pio)
                    .args(&args)
                    .cwd(&root)
                    .timeout(Duration::from_secs(3600))
                    .stream(tx)
                    .await;
                let _ = fwd.await;
                let ok = matches!(res, Ok(Some(0)));
                jt.done(JobOutcome {
                    success: ok,
                    summary: if ok {
                        "✔ tests passed".into()
                    } else {
                        "✖ tests failed".into()
                    },
                    diagnostics: None,
                    follow: FollowUp::None,
                });
            });
            self.set_job_task(task.abort_handle());
            return;
        }
        let tests = project.host_tests();
        if tests.is_empty() {
            self.set_status("no host tests found (add test/test_*.cpp)", true);
            return;
        }
        let Some(tc) = self.toolchains.clone() else {
            return;
        };
        let Some(compiler) = HostCompiler::pick(
            &tc,
            env.as_ref()
                .and_then(|(_, e)| e.compiler.as_deref())
                .unwrap_or("auto"),
        ) else {
            self.set_status("no host compiler for tests", true);
            return;
        };
        let out_dir = project.build_dir("tests");
        let includes = project.include_dirs();
        let std = env.as_ref().and_then(|(_, e)| e.std.clone());
        let Some(jt) = self.start_job("Tests", format!("Tests · {} files", tests.len())) else {
            return;
        };
        let task = tokio::spawn(async move {
            let _ = std::fs::create_dir_all(&out_dir);
            let (mut pass, mut fail) = (0, 0);
            let mut all_diags = Vec::new();
            for t in tests {
                let stem = t
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let hb = HostBuild {
                    compiler: compiler.clone(),
                    sources: vec![t.clone()],
                    output: out_dir.join(exe_name(&stem)),
                    std: std.clone().filter(|_| is_cpp(std::slice::from_ref(&t))),
                    flags: vec!["-g".into()],
                    include_dirs: includes.clone(),
                };
                match hb.compile().await {
                    Ok(r) if r.exe.is_some() => {
                        let run = ToolCommand::new(&hb.output)
                            .timeout(Duration::from_secs(60))
                            .run()
                            .await;
                        match run {
                            Ok(o) if o.success() => {
                                pass += 1;
                                jt.line(format!("PASS  {stem}"), false);
                            }
                            Ok(o) => {
                                fail += 1;
                                jt.line(format!("FAIL  {stem} (exit {:?})", o.code), true);
                                for l in o.stdout_lossy().lines().chain(o.stderr_lossy().lines()) {
                                    jt.line(format!("      {l}"), true);
                                }
                            }
                            Err(e) => {
                                fail += 1;
                                jt.line(format!("FAIL  {stem}: {e}"), true);
                            }
                        }
                    }
                    Ok(r) => {
                        fail += 1;
                        jt.line(format!("BUILD {stem} failed"), true);
                        for l in r.output.stderr_lossy().lines() {
                            jt.line(format!("      {l}"), true);
                        }
                        all_diags.extend(r.diagnostics.items().to_vec());
                    }
                    Err(e) => {
                        fail += 1;
                        jt.line(format!("ERROR {stem}: {e}"), true);
                    }
                }
            }
            jt.done(JobOutcome {
                success: fail == 0,
                summary: format!(
                    "{} {pass} passed, {fail} failed",
                    if fail == 0 { "✔" } else { "✖" }
                ),
                diagnostics: Some((Origin::Check, all_diags)),
                follow: FollowUp::None,
            });
        });
        self.set_job_task(task.abort_handle());
    }

    /// clang-format the active buffer (optionally saving afterwards).
    pub fn format_active(&mut self, then_save: bool) {
        let Some(cf) = self
            .toolchains
            .as_ref()
            .and_then(|t| t.path("clang-format"))
            .map(Path::to_path_buf)
        else {
            if then_save {
                self.save_active(true);
            } else {
                self.set_status("clang-format not found — see Environment Doctor", true);
            }
            return;
        };
        let id = self.ws.active().id;
        let Some(e) = self.active_editor() else {
            return;
        };
        let assume = match &e.path {
            Some(p) if p.extension().is_some_and(|x| x == "ino") => p.with_extension("cpp"),
            Some(p) => p.clone(),
            None => PathBuf::from("untitled.cpp"),
        };
        let (text, version) = (e.text(), e.version);
        if then_save {
            self.format_then_save.insert(id);
        }
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let cmd = ToolCommand::new(cf)
                .arg(format!("--assume-filename={}", assume.display()))
                .timeout(Duration::from_secs(20));
            let result = match cmd.run_with_input(text.into_bytes()).await {
                Ok(o) if o.success() => Ok(o.stdout_lossy()),
                Ok(o) => Err(o.stderr_lossy().trim().to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(AppEvent::Formatted {
                window: id,
                version,
                result,
            });
        });
    }
}
fn sketch_source(path: &Path) -> bool {
    if path.extension().is_some_and(|s| s == "ino") {
        return true;
    }
    path.extension().is_some_and(|s| s == "c" || s == "cpp")
        && path.metadata().is_ok_and(|m| m.len() < 1024 * 1024)
        && std::fs::read_to_string(path).is_ok_and(|s| {
            s.contains("void setup(") && s.contains("void loop(") && !s.contains("int main(")
        })
}
