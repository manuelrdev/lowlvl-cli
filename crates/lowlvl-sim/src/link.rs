// SPDX-License-Identifier: Apache-2.0
//! Finding and launching lowlvl-cli / lowlvl-desktop next to lowlvl-sim.

use std::path::Path;
use std::process::{Command, Stdio};

use lowlvl_core::paths::find_companion as find;

fn spawn(mut cmd: Command) -> Result<(), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    lowlvl_core::process::no_console(&mut cmd);
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Start lowlvl-desktop (a GUI app) with an optional project.
pub fn launch_desktop(project: Option<&Path>) -> Result<String, String> {
    let bin = find("lowlvl-desktop")
        .ok_or("lowlvl-desktop was not found next to lowlvl-sim or on PATH")?;
    let mut cmd = Command::new(&bin);
    if let Some(p) = project {
        cmd.arg(p);
    }
    spawn(cmd)?;
    Ok(format!("started {}", bin.display()))
}

/// Start lowlvl-cli (a terminal app) in a new terminal window. No shell
/// ever parses the paths: every program gets them as separate arguments.
pub fn launch_cli(project: Option<&Path>) -> Result<String, String> {
    let bin = find("lowlvl-cli").ok_or("lowlvl-cli was not found next to lowlvl-sim or on PATH")?;
    #[cfg(windows)]
    {
        // a console program with CREATE_NEW_CONSOLE gets a window of its own
        // (no `cmd /C start`, which would re-parse `%` and `^` in paths)
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        let mut cmd = Command::new(&bin);
        cmd.args(project).creation_flags(CREATE_NEW_CONSOLE);
        cmd.spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        // Terminal.app runs the binary but cannot hand it arguments, so the
        // project is not passed; lowlvl-cli reopens its last session instead
        let _ = project;
        let mut cmd = Command::new("/usr/bin/open");
        cmd.args(["-a", "Terminal"]).arg(&bin);
        spawn(cmd)?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let terms: [(&str, &[&str]); 5] = [
            ("x-terminal-emulator", &["-e"]),
            ("gnome-terminal", &["--"]),
            ("konsole", &["-e"]),
            ("xfce4-terminal", &["-x"]),
            ("xterm", &["-e"]),
        ];
        let (term, flag) = terms
            .iter()
            .find(|(t, _)| lowlvl_sim_core::hal::which(t).is_some())
            .ok_or("no terminal emulator found to run lowlvl-cli in")?;
        let mut cmd = Command::new(term);
        cmd.args(*flag).arg(&bin).args(project);
        spawn(cmd)?;
    }
    Ok(format!("started {} in a terminal", bin.display()))
}
