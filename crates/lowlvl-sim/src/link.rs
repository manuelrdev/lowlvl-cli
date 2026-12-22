// SPDX-License-Identifier: Apache-2.0
//! Launching lowlvl-cli (in a terminal) and lowlvl-desktop.

use std::path::Path;
use std::process::{Command, Stdio};

/// Start a program and forget it: no console window, no zombie.
fn spawn(mut cmd: Command) -> Result<(), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    lowlvl_core::process::no_console(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// The `.app` a program is in.
#[cfg(any(target_os = "macos", test))]
fn bundle(bin: &Path) -> Option<&Path> {
    bin.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
}

/// `/usr/bin/open`, handing on the settings folder this simulator uses.
#[cfg(target_os = "macos")]
fn open(args: &[&str], app: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/open");
    cmd.args(args).arg(app);
    if let Some(home) = std::env::var_os("LOWLVL_HOME") {
        let mut v = std::ffi::OsString::from("LOWLVL_HOME=");
        v.push(home);
        cmd.arg("--env").arg(v);
    }
    cmd
}

/// Start lowlvl-desktop (a GUI app) with an optional project.
pub fn launch_desktop(bin: &Path, project: Option<&Path>) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    if let Some(app) = bundle(bin) {
        let mut cmd = open(&["-a"], app);
        if let Some(p) = project {
            cmd.arg("--args").arg(p);
        }
        spawn(cmd)?;
        return Ok(format!("Started {}", app.display()));
    }
    let mut cmd = Command::new(bin);
    cmd.args(project);
    spawn(cmd)?;
    Ok(format!("Started {}", bin.display()))
}

/// Start lowlvl-cli (a terminal app) in a new terminal window. No shell
/// ever parses the paths: every program gets them as separate arguments.
pub fn launch_cli(bin: &Path, project: Option<&Path>) -> Result<String, String> {
    #[cfg(windows)]
    let term = {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        // `;` separates commands for Windows Terminal
        let plain = |p: &Path| !p.to_string_lossy().contains(';');
        let mut wt = Command::new("wt.exe");
        wt.arg("new-tab").arg(bin).args(project);
        if plain(bin) && project.is_none_or(plain) && spawn(wt).is_ok() {
            "Windows Terminal"
        } else {
            // a console program with CREATE_NEW_CONSOLE gets a window of its
            // own (no `cmd /C start`, which would re-parse `%` and `^`)
            let mut cmd = Command::new(bin);
            cmd.args(project).creation_flags(CREATE_NEW_CONSOLE);
            cmd.spawn().map_err(|e| e.to_string())?;
            "a console window"
        }
    };
    #[cfg(target_os = "macos")]
    let term = {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let app = |name: &str| {
            [
                Some(Path::new("/Applications").join(name)),
                home.as_ref().map(|h| h.join("Applications").join(name)),
            ]
            .into_iter()
            .flatten()
            .find(|p| p.is_dir())
        };
        if let Some(ghostty) = app("Ghostty.app") {
            let mut cmd = open(&["-n", "-a"], &ghostty);
            cmd.args(["--args", "-e"]).arg(bin).args(project);
            spawn(cmd)?;
            "Ghostty"
        } else {
            // these two run a program they are asked to open, but cannot
            // hand it a project; lowlvl-cli reopens its last session instead
            let (app, name) = match app("iTerm.app") {
                Some(p) => (p, "iTerm2"),
                None => ("Terminal".into(), "Terminal"),
            };
            let mut cmd = open(&["-a"], &app);
            cmd.arg(bin);
            spawn(cmd)?;
            name
        }
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let term = {
        let terms: [(&str, &[&str]); 8] = [
            ("x-terminal-emulator", &["-e"]),
            ("kitty", &[]),
            ("alacritty", &["-e"]),
            ("gnome-terminal", &["--"]),
            ("konsole", &["-e"]),
            ("ghostty", &["-e"]),
            ("xfce4-terminal", &["-x"]),
            ("xterm", &["-e"]),
        ];
        let (term, flag) = terms
            .iter()
            .find(|(t, _)| lowlvl_sim_core::hal::which(t).is_some())
            .ok_or("No terminal program was found to run lowlvl-cli in")?;
        let mut cmd = Command::new(term);
        cmd.args(*flag).arg(bin).args(project);
        spawn(cmd)?;
        *term
    };
    Ok(format!("Started lowlvl-cli in {term}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_knows_its_bundle() {
        let bin = Path::new("/Applications/lowlvl-desktop.app/Contents/MacOS/lowlvl-desktop");
        assert_eq!(
            bundle(bin),
            Some(Path::new("/Applications/lowlvl-desktop.app"))
        );
        assert_eq!(bundle(Path::new("/usr/local/bin/lowlvl-desktop")), None);
    }
}
