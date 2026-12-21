// SPDX-License-Identifier: Apache-2.0
//! Build, run and debug for C/C++ (CMake) and RTOS (CMake, `west`)
//! projects, and the step runner behind the C/C++ and RTOS installers.

use crate::app::App;
use crate::diag::Origin;
use crate::jobs::{Intent, JobTx};
use crate::msg::{FollowUp, JobOutcome};
use lowlvl_core::diag::{Source, parse_gcc};
use lowlvl_core::manifest::Env;
use lowlvl_core::project_mode::{RtosKind, is_simulator_target};
use lowlvl_engine::proc::{ProcEvent, ToolCommand};
use lowlvl_engine::project::Project;
use lowlvl_engine::rtos::Step;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;

/// Forward a tool's output to the job and keep both streams (Ninja and
/// Make print compiler errors on stdout) for the diagnostics parser.
async fn forward_all(mut rx: mpsc::Receiver<ProcEvent>, jt: JobTx) -> String {
    let mut all = String::new();
    while let Some(ev) = rx.recv().await {
        let (l, err) = match ev {
            ProcEvent::Stdout(l) => (l, false),
            ProcEvent::Stderr(l) => (l, true),
            ProcEvent::Exited(_) => continue,
        };
        if all.len() + l.len() < 2 << 20 {
            all.push_str(&l);
            all.push('\n');
        }
        jt.line(l, err);
    }
    all
}

/// Run one command, streaming into the job; returns (ok, combined output).
async fn step(jt: &JobTx, cmd: ToolCommand) -> (bool, String) {
    jt.line(
        format!(
            "$ {} {}",
            cmd.program().display(),
            cmd.arg_list()
                .iter()
                .map(|a| a.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
        ),
        false,
    );
    let (tx, rx) = mpsc::channel(256);
    let fwd = tokio::spawn(forward_all(rx, jt.clone()));
    let res = cmd.stream(tx).await;
    let out = fwd.await.unwrap_or_default();
    match res {
        Ok(Some(0)) => (true, out),
        Ok(c) => {
            jt.line(
                format!(
                    "exited with {}",
                    c.map_or("a signal".into(), |c| c.to_string())
                ),
                true,
            );
            (false, out)
        }
        Err(e) => {
            jt.line(e.to_string(), true);
            (false, out)
        }
    }
}

fn path_with(dirs: &[PathBuf]) -> std::ffi::OsString {
    let old = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(dirs.iter().cloned().chain(std::env::split_paths(&old))).unwrap_or(old)
}

impl App {
    fn sdk_probe(&self, os: RtosKind) -> Option<lowlvl_core::rtos::sdk::Sdk> {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
        let lh = self.package_root();
        let env = |k: &str| std::env::var(k).ok();
        lowlvl_core::rtos::sdk::Probe {
            home: &home,
            lowlvl_home: &lh,
            env: &env,
        }
        .detect(os)
    }

    /// `cmake` env: CMake presets, host or cross (QNX qcc, VxWorks wr-cc).
    pub(crate) fn build_cmake(&mut self, project: &Project, env: &Env, intent: Intent) {
        let Some(tc) = self.toolchains.clone() else {
            self.set_status("still detecting toolchains…", true);
            return;
        };
        let Some(cmake) = tc.path("cmake").map(Path::to_path_buf) else {
            self.set_status("CMake not found: install it from Preferences → C/C++ Toolchain (or `lowlvl-cli setup-cpp`)", true);
            self.dispatch(lowlvl_core::keymap::Action::CppToolchain);
            return;
        };
        let root = project.root.clone();
        let preset = env.preset.clone().unwrap_or_else(|| "debug".into());
        let lists = std::fs::read_to_string(root.join("CMakeLists.txt")).unwrap_or_default();
        let target = env
            .target
            .clone()
            .or_else(|| lowlvl_engine::cpp::cmake_targets(&lists).into_iter().next())
            .unwrap_or_else(|| project.name.clone());
        let rtos = project.manifest.as_ref().and_then(|m| m.project.rtos);
        let cross = env.toolchain_file.is_some();
        let sim = env.board.as_deref().is_none_or(is_simulator_target);
        let mut envs: Vec<(String, std::ffi::OsString)> = Vec::new();
        let mut dirs = lowlvl_engine::cpp::portable_bins(&self.package_root());
        if let Some(n) = tc.path("ninja").and_then(Path::parent) {
            dirs.push(n.to_path_buf());
        }
        if let Some(os) = rtos {
            match self.sdk_probe(os) {
                Some(sdk) => {
                    for (k, v) in lowlvl_engine::rtos::sdk_env(&sdk) {
                        if k == "PATH" {
                            if let Some(bin) = sdk.compiler.as_ref().and_then(|c| c.parent()) {
                                dirs.insert(0, bin.to_path_buf());
                            }
                        } else {
                            envs.push((k, v.into()));
                        }
                    }
                }
                None if matches!(os, RtosKind::Freertos) => {
                    self.set_status(
                        "FreeRTOS kernel not installed: RTOS Manager → Setup → FreeRTOS [Y]",
                        true,
                    );
                    self.open_rtos_manager(crate::rtos_ui::Panel::Setup);
                    return;
                }
                None if cross => {
                    self.set_status(
                        format!("{} SDK not found: RTOS Manager → Setup explains the free licence and where to install it", os.short()),
                        true,
                    );
                    self.open_rtos_manager(crate::rtos_ui::Panel::Setup);
                    return;
                }
                None => {}
            }
        }
        envs.push(("PATH".into(), path_with(&dirs)));
        let ninja = tc.path("ninja").is_some()
            || dirs.iter().any(|d| {
                d.join(format!("ninja{}", std::env::consts::EXE_SUFFIX))
                    .is_file()
            });
        let mut configure = lowlvl_engine::cpp::cmake_configure_args(&root, &preset, ninja);
        if let Some(t) = &env.toolchain_file {
            configure.push(format!("-DCMAKE_TOOLCHAIN_FILE={}", root.join(t).display()));
        }
        let build_args = lowlvl_engine::cpp::cmake_build_args(&preset, Some(&target));
        let needs_configure = !lowlvl_engine::cpp::cmake_build_dir(&root, &preset)
            .join("CMakeCache.txt")
            .is_file();
        let ssh = project
            .manifest
            .as_ref()
            .and_then(|m| m.project.ssh_target.clone());
        let board = env.board.clone();
        let Some(jt) = self.start_job("Build", format!("CMake · {} · {preset}", project.name))
        else {
            return;
        };
        let task = tokio::spawn(async move {
            let cmd = |args: &[String]| {
                let mut c = ToolCommand::new(&cmake)
                    .args(args)
                    .cwd(&root)
                    .timeout(Duration::from_secs(3600));
                for (k, v) in &envs {
                    c = c.env(k, v);
                }
                c
            };
            if needs_configure {
                let (ok, out) = step(&jt, cmd(&configure)).await;
                if !ok {
                    let diags = parse_gcc(out.as_bytes(), Source::Compiler);
                    jt.done(JobOutcome {
                        success: false,
                        summary: "✖ CMake configure failed".into(),
                        diagnostics: Some((Origin::Build, diags)),
                        follow: FollowUp::None,
                    });
                    return;
                }
            }
            let (ok, out) = step(&jt, cmd(&build_args)).await;
            let diags = parse_gcc(out.as_bytes(), Source::Compiler);
            let exe = lowlvl_engine::cpp::cmake_executable(&root, &preset, &target).or_else(|| {
                // `hello.vxe` / `hello.out` targets keep their own name.
                let p = lowlvl_engine::cpp::cmake_build_dir(&root, &preset).join(&target);
                p.is_file().then_some(p)
            });
            let follow = match (ok, intent, &exe) {
                (true, Intent::Upload, Some(exe)) if !cross && sim => FollowUp::Run(exe.clone()),
                (true, Intent::Debug, Some(exe)) if !cross => FollowUp::Debug {
                    exe: exe.clone(),
                    cwd: root.clone(),
                },
                (true, Intent::Upload | Intent::Debug, Some(exe)) if cross => {
                    if let (Some(os), Some(b)) = (
                        rtos,
                        board
                            .as_deref()
                            .and_then(|b| lowlvl_core::rtos::Catalog::bundled().get(b)),
                    ) {
                        jt.line(
                            "Next, on the target (RTOS Manager → Targets has the details):",
                            false,
                        );
                        let name = exe
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        for c in lowlvl_engine::rtos::target_commands(os, b, &name, ssh.as_deref())
                        {
                            jt.line(format!("  {c}"), false);
                        }
                    }
                    FollowUp::None
                }
                _ => FollowUp::None,
            };
            jt.done(JobOutcome {
                success: ok,
                summary: if ok {
                    format!(
                        "✔ Built {}",
                        exe.as_ref()
                            .map_or(target.clone(), |e| e.display().to_string())
                    )
                } else {
                    "✖ Build failed".into()
                },
                diagnostics: Some((Origin::Build, diags)),
                follow,
            });
        });
        self.set_job_task(task.abort_handle());
    }

    /// `west` env: Zephyr applications.
    pub(crate) fn build_west(&mut self, project: &Project, env: &Env, intent: Intent) {
        let home = self.package_root();
        let west = lowlvl_engine::rtos::zephyr_west(&home).or_else(|| {
            lowlvl_engine::toolchain::which_in("west", std::env::var_os("PATH").as_deref(), &[])
        });
        let Some(west) = west else {
            self.set_status(
                "Zephyr is not installed: RTOS Manager → Setup → Zephyr [Y]",
                true,
            );
            self.open_rtos_manager(crate::rtos_ui::Panel::Setup);
            return;
        };
        let Some(board) = env.board.clone() else {
            self.set_status("[env] needs `board` for west builds", true);
            return;
        };
        let sim = is_simulator_target(&board);
        if !sim && matches!(intent, Intent::Upload | Intent::Debug) && !self.board_present() {
            self.no_board(crate::noboard::BoardTool::Upload);
            return;
        }
        let root = project.root.clone();
        let mut envs: Vec<(String, std::ffi::OsString)> = Vec::new();
        if let Some(z) = self.sdk_probe(RtosKind::Zephyr) {
            envs.push(("ZEPHYR_BASE".into(), z.root.into_os_string()));
        }
        let sdk = lowlvl_core::rtos::sdk::zephyr_workspace(&home).join(format!(
            "zephyr-sdk-{}",
            lowlvl_engine::rtos::ZEPHYR_SDK_VERSION
        ));
        if sdk.is_dir() {
            envs.push(("ZEPHYR_SDK_INSTALL_DIR".into(), sdk.into_os_string()));
        }
        if let Some(bin) = west.parent() {
            envs.push(("PATH".into(), path_with(&[bin.to_path_buf()])));
        }
        let build = vec![
            "build".to_string(),
            "-b".into(),
            board.clone(),
            "-d".into(),
            "build".into(),
            "-p".into(),
            "auto".into(),
            ".".into(),
        ];
        let Some(jt) = self.start_job("Build", format!("west · {} · {board}", project.name))
        else {
            return;
        };
        let task = tokio::spawn(async move {
            let cmd = |args: &[String]| {
                let mut c = ToolCommand::new(&west)
                    .args(args)
                    .cwd(&root)
                    .timeout(Duration::from_secs(3600));
                for (k, v) in &envs {
                    c = c.env(k, v);
                }
                c
            };
            let (ok, out) = step(&jt, cmd(&build)).await;
            let diags = parse_gcc(out.as_bytes(), Source::Compiler);
            let exe = root.join("build").join("zephyr").join("zephyr.exe");
            let mut ok_all = ok;
            let follow = match (ok, intent) {
                (true, Intent::Upload) if sim && exe.is_file() => FollowUp::Run(exe),
                (true, Intent::Debug) if sim && exe.is_file() => FollowUp::Debug {
                    exe,
                    cwd: root.clone(),
                },
                (true, Intent::Upload) => {
                    let (flashed, _) =
                        step(&jt, cmd(&["flash".into(), "-d".into(), "build".into()])).await;
                    ok_all = flashed;
                    FollowUp::None
                }
                (true, Intent::Debug) => FollowUp::Suspend {
                    program: west.clone(),
                    args: vec!["debug".into(), "-d".into(), "build".into()],
                    cwd: root.clone(),
                },
                _ => FollowUp::None,
            };
            jt.done(JobOutcome {
                success: ok_all,
                summary: if ok_all {
                    format!("✔ west build · {board}")
                } else {
                    "✖ west failed".into()
                },
                diagnostics: Some((Origin::Build, diags)),
                follow,
            });
        });
        self.set_job_task(task.abort_handle());
    }

    /// Run installer steps one after another in the output panel.
    pub(crate) fn run_steps(&mut self, title: &str, steps: Vec<Step>, then: Option<AfterSteps>) {
        if steps.is_empty() {
            return;
        }
        let extra = lowlvl_engine::cpp::portable_bins(&self.package_root());
        let Some(jt) = self.start_job("Install", title.to_string()) else {
            return;
        };
        let title = title.to_string();
        let tx = self.tx.clone();
        let task = tokio::spawn(async move {
            let n = steps.len();
            for (i, s) in steps.into_iter().enumerate() {
                jt.line(format!("[{}/{n}] {}", i + 1, s.label), false);
                let program = if s.program.is_absolute() {
                    Some(s.program.clone())
                } else {
                    lowlvl_engine::toolchain::which_in(
                        &s.program.to_string_lossy(),
                        std::env::var_os("PATH").as_deref(),
                        &extra,
                    )
                };
                let Some(program) = program else {
                    jt.done(JobOutcome {
                        success: false,
                        summary: format!("✖ {} not found", s.program.display()),
                        diagnostics: None,
                        follow: FollowUp::None,
                    });
                    return;
                };
                let mut cmd = ToolCommand::new(program)
                    .args(&s.args)
                    .timeout(Duration::from_secs(3 * 3600));
                if let Some(d) = &s.cwd {
                    let _ = std::fs::create_dir_all(d);
                    cmd = cmd.cwd(d);
                }
                let (ok, _) = step(&jt, cmd).await;
                if !ok {
                    jt.done(JobOutcome {
                        success: false,
                        summary: format!("✖ {title}: step {} failed", i + 1),
                        diagnostics: None,
                        follow: FollowUp::None,
                    });
                    return;
                }
            }
            if let Some(after) = then {
                let _ = tx.send(crate::msg::AppEvent::Rtos(
                    crate::rtos_ui::RtosMsg::StepsDone(after),
                ));
            }
            jt.done(JobOutcome {
                success: true,
                summary: format!("✔ {title}"),
                diagnostics: None,
                follow: FollowUp::None,
            });
        });
        self.set_job_task(task.abort_handle());
    }
}

/// What to refresh after an install job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterSteps {
    Toolchains,
    Rtos,
}
