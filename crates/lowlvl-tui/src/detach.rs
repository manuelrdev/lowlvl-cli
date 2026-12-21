// SPDX-License-Identifier: Apache-2.0
//! An upload owns the pause lock until its child exits. A reader holds the
//! second lock until the serial thread has joined. Crashes release both locks.
use crate::{
    app::App,
    views::serial::PlotView,
    workspace::{Content, WindowKey},
};
use std::{
    fs::File,
    io,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
struct Locks {
    pause: File,
    reader: File,
}
impl Locks {
    fn new(home: &Path, port: &str) -> io::Result<Self> {
        let dir = home.join("cache/port-locks");
        std::fs::create_dir_all(&dir)?;
        let name: String = port
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let open = |ext: &str| {
            File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(dir.join(format!("{name}.{ext}")))
        };
        Ok(Self {
            pause: open("pause")?,
            reader: open("reader")?,
        })
    }
    fn paused(&self) -> bool {
        if self.pause.try_lock_shared().is_err() {
            return true;
        }
        self.pause.unlock().is_err()
    }
}
pub(crate) struct Reservation(Locks);
impl Drop for Reservation {
    fn drop(&mut self) {
        let _ = self.0.reader.unlock();
        let _ = self.0.pause.unlock();
    }
}
pub(crate) async fn reserve(home: &Path, port: &str) -> io::Result<Reservation> {
    let locks = Locks::new(home, port)?;
    locks.pause.try_lock()?;
    for _ in 0..100 {
        if locks.reader.try_lock().is_ok() {
            return Ok(Reservation(locks));
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "Plotter did not release the port",
    ))
}
pub(crate) struct Watcher {
    port: String,
    baud: u32,
    locks: Locks,
    held: bool,
    next: Instant,
    pub paused: bool,
}
impl App {
    pub(crate) fn start_plot(&mut self, port: String, baud: u32) -> io::Result<()> {
        let locks = Locks::new(&self.package_root(), &port)?;
        self.overlays.clear();
        self.open_window(
            WindowKey::Plot(port.clone()),
            Content::Plot(Box::new(PlotView::new(&port))),
        );
        self.desk.standalone = Some(Watcher {
            port,
            baud,
            locks,
            held: false,
            next: Instant::now(),
            paused: false,
        });
        if self.desk.peer.is_none() {
            self.watch_plot();
        }
        Ok(())
    }
    pub(crate) fn watch_plot(&mut self) {
        let Some(w) = self.desk.standalone.as_ref() else {
            return;
        };
        if Instant::now() < w.next {
            return;
        }
        let mut w = self.desk.standalone.take().unwrap();
        w.next = Instant::now() + Duration::from_millis(80);
        w.paused = w.locks.paused();
        if w.paused && w.held {
            self.disconnect(&w.port, false, "");
            let _ = w.locks.reader.unlock();
            w.held = false;
        } else if !w.paused && !self.serial.contains_key(&w.port) {
            w.held = w.held || w.locks.reader.try_lock().is_ok();
            if w.held && !w.locks.paused() && !self.connect(&w.port, w.baud) {
                w.next += Duration::from_millis(420);
            }
        }
        self.desk.standalone = Some(w);
        self.dirty = true;
    }
    pub(crate) fn detach_plot(&mut self) {
        let port = match &self.ws.active().content {
            Content::Plot(v) => Some(v.port.clone()),
            _ => self.monitor_port(),
        };
        let Some(port) = port.filter(|p| p != crate::views::serial::HOST && p != "RTT") else {
            self.set_status(
                "Select a serial port to detach. Use inline split for host output.",
                true,
            );
            return;
        };
        let baud = self
            .serial
            .get(&port)
            .map_or_else(|| self.effective_baud(), |c| c.session.baud);
        if !self.serial.contains_key(&port) && !self.connect(&port, baud) {
            return;
        }
        let path = match self.host_companion(&port, baud) {
            Ok(path) => path,
            Err(e) => {
                self.set_status(e.to_string(), true);
                return;
            }
        };
        let args = [
            std::env::current_exe().and_then(|p| {
                p.into_os_string()
                    .into_string()
                    .map_err(|_| io::Error::other("Invalid executable path"))
            }),
            Ok("--companion-plotter".into()),
            Ok(path.to_string_lossy().into_owned()),
            Ok("--theme".into()),
            Ok(self.pal.theme.name.clone()),
        ];
        let result = args
            .into_iter()
            .collect::<io::Result<Vec<_>>>()
            .and_then(|args| {
                // lowlvl-desktop: the plotter gets its own native window.
                if crate::is_desktop() {
                    return spawn(Command::new(&args[0]).args(&args[1..]));
                }
                if ["SSH_TTY", "SSH_CONNECTION"]
                    .iter()
                    .any(|k| std::env::var_os(k).is_some())
                {
                    return Err(io::Error::other("SSH session"));
                }
                launch(&args)
            });
        match result {
            Ok(()) => {
                self.desk.inline = None;
                self.set_status(
                    if crate::is_desktop() {
                        "Plotter opened in a new window"
                    } else {
                        "Plotter launched in another terminal"
                    },
                    false,
                );
            }
            Err(err) => self.set_status(
                format!(
                    "{err}. Choose Split Plotter Here with {}+P → 1",
                    crate::keybindings::ALT_LABEL
                ),
                true,
            ),
        }
    }
}
fn spawn(c: &mut Command) -> io::Result<()> {
    // A launcher must never read our keys or draw over the TUI.
    let mut child = c
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
#[cfg(target_os = "macos")]
fn launch(args: &[String]) -> io::Result<()> {
    let terminal = std::env::var("TERM_PROGRAM").unwrap_or_default();
    if terminal.eq_ignore_ascii_case("ghostty")
        || std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
    {
        return spawn(
            Command::new("/usr/bin/open")
                .args(["-na", "Ghostty", "--args", "-e"])
                .args(args),
        );
    }
    let script = if terminal == "iTerm.app" {
        r#"tell application "iTerm2"
activate
create window with default profile
tell current session of current window to write text cmd
end tell"#
    } else {
        r#"tell application "Terminal"
activate
do script cmd
end tell"#
    };
    spawn(
        Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(format!(
                "on run argv
set cmd to \"\"
repeat with a in argv
set cmd to cmd & quoted form of (contents of a) & \" \"
end repeat
{script}
end run"
            ))
            .arg("--")
            .args(args),
    )
}
#[cfg(windows)]
fn launch(args: &[String]) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    if std::env::var_os("WT_SESSION").is_some()
        && !args.iter().any(|a| a.contains(';'))
        && spawn(Command::new("wt.exe").args(["-w", "new"]).args(args)).is_ok()
    {
        return Ok(());
    }
    spawn(Command::new(&args[0]).creation_flags(0x10).args(&args[1..]))
}
#[cfg(all(unix, not(target_os = "macos")))]
fn launch(args: &[String]) -> io::Result<()> {
    if ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|k| std::env::var_os(k).is_some_and(|s| !s.is_empty()))
    {
        for (app, flags) in [
            ("ghostty", &["-e"][..]),
            ("kitty", &[]),
            ("wezterm", &["start", "--"]),
            ("alacritty", &["-e"]),
            ("gnome-terminal", &["--"]),
            ("konsole", &["-e"]),
            ("x-terminal-emulator", &["-e"]),
        ] {
            if spawn(Command::new(app).args(flags).args(args)).is_ok() {
                return Ok(());
            }
        }
    }
    Err(io::Error::other("No local GUI terminal"))
}

#[tokio::test]
async fn pause_handoff() {
    let d = tempfile::tempdir().unwrap();
    let reader = Locks::new(d.path(), "/dev/ttyUSB0").unwrap();
    reader.reader.try_lock().unwrap();
    let watch = async {
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(reader.paused());
        reader.reader.unlock().unwrap();
    };
    let (guard, _) = tokio::join!(reserve(d.path(), "/dev/ttyUSB0"), watch);
    let guard = guard.unwrap();
    assert!(reader.paused());
    drop(guard);
    assert!(!reader.paused());
}
