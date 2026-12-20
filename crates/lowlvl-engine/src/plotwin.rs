// SPDX-License-Identifier: Apache-2.0
//! `--standalone-plotter`: open the Braille Plotter in its own terminal
//! window, and keep it off the port while the main window uploads.
//!
//! Serial ports are exclusive, so two processes coordinate through small
//! files in `<cache>/serial-locks/`:
//!
//! - `<port>.owner`: written (and refreshed every second) by the standalone
//!   plotter while it runs; older than [`STALE`] means it is gone.
//! - `<port>.pause`: written by the uploader. The plotter closes the port
//!   and answers with `<port>.released`.
//! - the uploader removes `.pause` when it is done; the plotter reopens.

use crate::toolchain::which_in;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

/// An owner file not refreshed for this long is ignored.
pub const STALE: Duration = Duration::from_secs(3);
/// A pause request older than the longest upload is left over from a crash.
pub const PAUSE_MAX: Duration = Duration::from_secs(660);

pub fn lock_dir(cache: &Path) -> PathBuf {
    cache.join("serial-locks")
}

/// File-name-safe form of a port name (`/dev/cu.usbmodem1101`, `COM4`).
pub fn port_key(port: &str) -> String {
    let s: String = port
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    s.trim_matches('_').chars().take(80).collect()
}

fn file(cache: &Path, port: &str, ext: &str) -> PathBuf {
    lock_dir(cache).join(format!("{}.{ext}", port_key(port)))
}

fn younger_than(path: &Path, max: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < max)
}

fn fresh(path: &Path) -> bool {
    younger_than(path, STALE)
}

/// Held by the standalone plotter for as long as it runs.
pub struct OwnerLock {
    cache: PathBuf,
    port: String,
}

impl OwnerLock {
    pub fn claim(cache: &Path, port: &str) -> std::io::Result<Self> {
        std::fs::create_dir_all(lock_dir(cache))?;
        let lock = Self {
            cache: cache.to_path_buf(),
            port: port.to_string(),
        };
        lock.heartbeat();
        Ok(lock)
    }

    pub fn port(&self) -> &str {
        &self.port
    }

    /// Refresh the owner file (call about once a second).
    pub fn heartbeat(&self) {
        let _ = std::fs::write(
            file(&self.cache, &self.port, "owner"),
            std::process::id().to_string(),
        );
    }

    /// Has an uploader asked for the port?
    pub fn pause_requested(&self) -> bool {
        younger_than(&file(&self.cache, &self.port, "pause"), PAUSE_MAX)
    }

    /// Tell the uploader the port is closed.
    pub fn released(&self) {
        let _ = std::fs::write(file(&self.cache, &self.port, "released"), b"");
    }

    pub fn clear_released(&self) {
        let _ = std::fs::remove_file(file(&self.cache, &self.port, "released"));
    }
}

impl Drop for OwnerLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(file(&self.cache, &self.port, "owner"));
        self.clear_released();
    }
}

/// Uploader side: if a standalone plotter holds `port`, ask it to let go.
/// Returns `true` when one does (wait with [`wait_released`], then [`resume`]).
pub fn pause(cache: &Path, port: &str) -> bool {
    if !fresh(&file(cache, port, "owner")) {
        return false;
    }
    let _ = std::fs::remove_file(file(cache, port, "released"));
    std::fs::write(file(cache, port, "pause"), b"").is_ok()
}

/// Wait until the plotter confirmed it closed the port (or `timeout`).
pub async fn wait_released(cache: &Path, port: &str, timeout: Duration) -> bool {
    let start = std::time::Instant::now();
    let path = file(cache, port, "released");
    while start.elapsed() < timeout {
        if path.exists() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// Let the plotter reopen the port.
pub fn resume(cache: &Path, port: &str) {
    let _ = std::fs::remove_file(file(cache, port, "pause"));
}

/// Drop every pause request (after a cancelled upload).
pub fn resume_all(cache: &Path) {
    let Ok(entries) = std::fs::read_dir(lock_dir(cache)) else {
        return;
    };
    for e in entries.flatten() {
        if e.path().extension().is_some_and(|x| x == "pause") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Single-quote for a POSIX shell script.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Linux terminals tried in order, with the flag that runs a command.
const LINUX_TERMINALS: &[(&str, &[&str])] = &[
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("wezterm", &["start", "--"]),
    ("foot", &[]),
    ("xterm", &["-e"]),
];

/// The program and arguments that open `exe args…` in a new terminal window.
/// On macOS a small `.command` script in `script_dir` is opened instead.
pub fn terminal_command(
    exe: &Path,
    args: &[String],
    script_dir: &Path,
) -> Result<(PathBuf, Vec<String>), String> {
    if cfg!(target_os = "macos") {
        std::fs::create_dir_all(script_dir).map_err(|e| e.to_string())?;
        let script = script_dir.join("standalone-plotter.command");
        let mut line = sh_quote(&exe.to_string_lossy());
        for a in args {
            line.push(' ');
            line.push_str(&sh_quote(a));
        }
        std::fs::write(&script, format!("#!/bin/sh\nexec {line}\n")).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
        return Ok((
            PathBuf::from("/usr/bin/open"),
            vec![script.to_string_lossy().into_owned()],
        ));
    }
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        // `start "<title>" <exe> <args>` opens a new console window.
        let mut v: Vec<String> = vec![
            "/C".into(),
            "start".into(),
            "lowlvl-cli plotter".into(),
            exe.to_string_lossy().into_owned(),
        ];
        v.extend(args.iter().cloned());
        return Ok((root.join("System32").join("cmd.exe"), v));
    }
    let path = std::env::var_os("PATH");
    let preferred = std::env::var("TERMINAL").ok().filter(|t| !t.is_empty());
    let candidates = preferred
        .iter()
        .map(|t| (t.as_str(), &["-e"][..]))
        .chain(LINUX_TERMINALS.iter().map(|(n, f)| (*n, *f)));
    for (name, flags) in candidates {
        if let Some(bin) = which_in(name, path.as_deref(), &[]) {
            let mut v: Vec<String> = flags.iter().map(|s| (*s).to_string()).collect();
            v.push(exe.to_string_lossy().into_owned());
            v.extend(args.iter().cloned());
            return Ok((bin, v));
        }
    }
    Err("no terminal emulator found (set $TERMINAL)".into())
}

/// Open `exe args…` in a new terminal window, without waiting for it.
pub fn open_in_new_terminal(exe: &Path, args: &[String], script_dir: &Path) -> Result<(), String> {
    let (program, argv) = terminal_command(exe, args, script_dir)?;
    Command::new(&program)
        .args(&argv)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", program.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_keys_are_file_names() {
        assert_eq!(port_key("/dev/cu.usbmodem1101"), "dev_cu_usbmodem1101");
        assert_eq!(port_key("COM4"), "COM4");
        assert_eq!(port_key(r"\\.\COM12"), "COM12");
    }

    #[tokio::test]
    async fn pause_and_release_handshake() {
        let d = tempfile::tempdir().unwrap();
        let port = "/dev/ttyACM0";
        assert!(!pause(d.path(), port), "nobody owns the port");
        let lock = OwnerLock::claim(d.path(), port).unwrap();
        assert!(!lock.pause_requested());
        assert!(pause(d.path(), port));
        assert!(lock.pause_requested());
        assert!(!wait_released(d.path(), port, Duration::from_millis(60)).await);
        lock.released();
        assert!(wait_released(d.path(), port, Duration::from_secs(1)).await);
        resume(d.path(), port);
        assert!(!lock.pause_requested());
        assert!(pause(d.path(), port));
        resume_all(d.path());
        assert!(
            !lock.pause_requested(),
            "a cancelled upload resumes the plotter"
        );
        drop(lock);
        assert!(
            !pause(d.path(), port),
            "the owner file goes away with the plotter"
        );
    }

    #[test]
    fn terminal_command_uses_argument_arrays() {
        let d = tempfile::tempdir().unwrap();
        let exe = Path::new("/opt/low lvl/lowlvl-cli");
        let args = vec![
            "--standalone-plotter".to_string(),
            "/dev/cu.it's".to_string(),
        ];
        match terminal_command(exe, &args, d.path()) {
            Ok((program, argv)) => {
                if cfg!(target_os = "macos") {
                    assert_eq!(program, Path::new("/usr/bin/open"));
                    let script = std::fs::read_to_string(&argv[0]).unwrap();
                    assert!(script.contains("exec '/opt/low lvl/lowlvl-cli' '--standalone-plotter' '/dev/cu.it'\\''s'"), "{script}");
                } else {
                    assert!(argv.contains(&"--standalone-plotter".to_string()));
                    assert!(argv.contains(&exe.to_string_lossy().into_owned()));
                }
            }
            Err(e) => assert!(e.contains("no terminal"), "{e}"),
        }
    }
}
