// SPDX-License-Identifier: Apache-2.0
//! Every child process lowlvl-cli starts, so none outlives it.
//!
//! [`crate::proc::ToolCommand`] registers each child it spawns and gets a
//! [`ProcGuard`] back. On Unix the child leads its own process group, so the
//! compilers and uploaders that arduino-cli starts belong to it too. Dropping
//! a guard whose child has not been waited for (a cancelled build, a timeout,
//! the app quitting) kills that whole tree; [`ProcessRegistry::kill_all`]
//! does the same for every child at once, on quit and on SIGTERM/SIGHUP.
//!
//! Killing uses the system's own `kill` (Unix, sent to the process group) or
//! `taskkill /T /F` (Windows) by absolute path with an argument array, so no
//! `unsafe` is needed and no shell is involved. `tokio`'s `kill_on_drop` stays
//! on as the first line of defence for the direct child.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracked {
    pub pid: u32,
    pub label: String,
}

/// The children that are running right now.
#[derive(Debug, Default)]
pub struct ProcessRegistry {
    next: AtomicU64,
    live: Mutex<BTreeMap<u64, Tracked>>,
}

/// The process-wide registry [`crate::proc::ToolCommand`] uses.
pub fn global() -> &'static ProcessRegistry {
    static REG: OnceLock<ProcessRegistry> = OnceLock::new();
    REG.get_or_init(ProcessRegistry::default)
}

impl ProcessRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Track `pid` until the returned guard is dropped.
    pub fn register(&self, pid: u32, label: impl Into<String>) -> ProcGuard<'_> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let entry = Tracked {
            pid,
            label: label.into(),
        };
        self.lock().insert(id, entry);
        ProcGuard {
            reg: self,
            id,
            pid,
            armed: true,
        }
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn snapshot(&self) -> Vec<Tracked> {
        self.lock().values().cloned().collect()
    }

    /// Kill every tracked child and its descendants. Returns how many were
    /// tracked. Their guards no longer try again when dropped.
    pub fn kill_all(&self) -> usize {
        let all: Vec<Tracked> = std::mem::take(&mut *self.lock()).into_values().collect();
        for t in &all {
            kill_tree(t.pid);
        }
        all.len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Tracked>> {
        // a panic while holding the lock leaves a still-valid map
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Keeps a child registered. Drop it after the child's handle so the tree is
/// killed first (declare it after the child: locals drop in reverse order).
#[derive(Debug)]
pub struct ProcGuard<'a> {
    reg: &'a ProcessRegistry,
    id: u64,
    pid: u32,
    armed: bool,
}

impl ProcGuard<'_> {
    /// The child was waited for and exited: nothing left to kill.
    pub fn exited(mut self) {
        self.armed = false;
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }
}

impl Drop for ProcGuard<'_> {
    fn drop(&mut self) {
        let still_tracked = self.reg.lock().remove(&self.id).is_some();
        if self.armed && still_tracked {
            kill_tree(self.pid);
        }
    }
}

/// Make `cmd`'s child the leader of a new process group (Unix), so that
/// [`kill_tree`] reaches everything it starts.
pub fn own_group(cmd: &mut tokio::process::Command) {
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(not(unix))]
    let _ = cmd;
}

/// Kill `pid` and everything it started. Best effort and quiet: the process
/// may already be gone.
pub fn kill_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(unix)]
    {
        let Some(kill) = ["/bin/kill", "/usr/bin/kill"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.is_file())
        else {
            return;
        };
        let group = format!("-{pid}");
        // TERM lets uploaders release the port; KILL makes sure.
        quiet(Command::new(kill).args(["-TERM", "--", &group]));
        std::thread::sleep(std::time::Duration::from_millis(30));
        quiet(Command::new(kill).args(["-KILL", "--", &group]));
    }
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let taskkill = Path::new(&root).join("System32").join("taskkill.exe");
        let pid = pid.to_string();
        quiet(Command::new(taskkill).args(["/T", "/F", "/PID", &pid]));
    }
}

fn quiet(cmd: &mut Command) {
    use crate::proc::BackgroundCommand;
    let _ = cmd
        .no_console()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn alive(pid: u32) -> bool {
        Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn wait_dead(pid: u32) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(3) {
            if !alive(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// A shell (own group) that starts a grandchild and prints its pid.
    fn tree() -> (std::process::Child, u32) {
        use std::io::BufRead;
        use std::os::unix::process::CommandExt;
        let mut child = Command::new("/bin/sh")
            .args(["-c", "sleep 30 & echo $!; wait"])
            .process_group(0)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        (child, line.trim().parse().unwrap())
    }

    #[test]
    fn kill_all_ends_children_and_grandchildren() {
        let reg = ProcessRegistry::new();
        let (mut child, grandchild) = tree();
        let guard = reg.register(child.id(), "sh");
        assert_eq!(reg.len(), 1);
        assert!(alive(grandchild));
        assert_eq!(reg.kill_all(), 1);
        assert!(reg.is_empty());
        let _ = child.wait();
        assert!(wait_dead(grandchild), "grandchild {grandchild} survived");
        drop(guard); // already killed: no second attempt, no panic
    }

    #[test]
    fn dropping_an_armed_guard_kills_the_tree_but_exited_does_not() {
        let reg = ProcessRegistry::new();
        let (mut child, grandchild) = tree();
        drop(reg.register(child.id(), "sh"));
        let _ = child.wait();
        assert!(wait_dead(grandchild));
        assert!(reg.is_empty());

        let mut done = Command::new("/usr/bin/true").spawn().unwrap();
        let g = reg.register(done.id(), "true");
        let _ = done.wait();
        g.exited();
        assert!(reg.is_empty());
    }
}
