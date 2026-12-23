// SPDX-License-Identifier: Apache-2.0
//! Terminal UI for lowlvl-cli.
#![forbid(unsafe_code)]

mod actions;
pub mod app;
mod board_diag;
mod boardglue;
mod brand;
mod bridge;
mod builtins;
pub mod catalog;
mod changelog;
mod companion;
mod cppjobs;
mod debugger;
pub mod desktop;
mod detach;
pub mod diag;
mod dialog;
pub mod editor;
pub mod hover;
mod identity;
pub mod input;
mod install;
mod jobs;
pub mod learn;
mod lspglue;
mod modes;
pub mod msg;
mod myboards;
mod noboard;
pub mod overlays;
pub mod packages;
pub mod rtos_ui;
mod sections;
mod serialglue;
mod simglue;
mod storage_ui;
mod studio;
pub mod style;
pub mod support;
#[cfg(test)]
mod sweep;
mod telemetry;
pub mod term;
mod terminal_env;
pub mod views;
pub mod widgets;
pub mod workspace;

pub use app::LaunchOptions;

use app::{App, ExternalCmd};
use input::InputControl;
use lowlvl_engine::toolchain::{DetectOptions, detect};
use msg::AppEvent;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

mod keybindings;
use keybindings::platform_hint;

/// Shortest gap between two frames while serial data streams in (~30 FPS).
const FRAME: Duration = Duration::from_millis(33);

/// Run the external program with the real terminal (TUI suspended).
fn run_external(cmd: &ExternalCmd) -> Result<Option<i32>, String> {
    if !cmd.program.is_absolute() {
        return Err("refusing to run a relative program path".into());
    }
    println!(
        "\n── {} {} ── (exit it to return to lowlvl-cli)\n",
        cmd.program.display(),
        cmd.args.join(" ")
    );
    let mut c = std::process::Command::new(&cmd.program);
    c.args(&cmd.args);
    if let Some(d) = &cmd.cwd {
        c.current_dir(d);
    }
    c.status()
        .map(|s| s.code())
        .map_err(|e| format!("{}: {e}", cmd.program.display()))
}

/// Detect toolchains in the background (startup, and after installs).
pub(crate) fn detect_toolchains(app: &App) {
    let tx = app.tx.clone();
    let overrides = [
        ("arduino-cli", &app.config.tools.arduino_cli),
        ("clangd", &app.config.tools.clangd),
        ("clang-format", &app.config.tools.clang_format),
        ("pio", &app.config.tools.pio),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| (k.to_string(), PathBuf::from(v)))
    .collect();
    let root = app.package_root();
    // Its own thread and runtime: the search reads every folder on PATH, and
    // the UI runs on a single-threaded runtime that must not wait for a disk.
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let tc = rt.block_on(async move {
            detect(&DetectOptions {
                overrides,
                probe_versions: true,
                extra_dirs: lowlvl_engine::cpp::portable_bins(&root),
            })
            .await
        });
        let _ = tx.send(AppEvent::Toolchains(Box::new(tc)));
    });
}

fn spawn_background(app: &App) {
    detect_toolchains(app);
    // Serial port list for the Home page and port picker (cheap, never opens ports).
    let tx = app.tx.clone();
    let enabled = app.detect_ports.clone();
    tokio::spawn(async move {
        let mut last = None;
        loop {
            if !enabled.load(std::sync::atomic::Ordering::Relaxed) {
                last = None;
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            let ports = tokio::task::spawn_blocking(lowlvl_engine::serial::list_ports)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
            if last.as_ref() != Some(&ports) {
                last = Some(ports.clone());
                if tx.send(AppEvent::Ports(ports)).is_err() {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// Where frames are drawn and how terminal-only features behave. The
/// terminal build draws through crossterm; `lowlvl-desktop` draws the same
/// views into a CPU framebuffer in its own window. Both feed input in as
/// [`AppEvent::Term`] events, so views, themes, shortcuts and state are shared.
pub trait Surface {
    type B: ratatui::backend::Backend<Error = std::io::Error>;
    fn terminal(&mut self) -> &mut ratatui::Terminal<Self::B>;
    /// Turn mouse reports on or off.
    fn set_mouse(&mut self, on: bool) -> std::io::Result<()>;
    /// Ask for mouse reports again after something may have reset them.
    fn reassert_mouse(&mut self) {}
    /// Run a program that needs a terminal (external editor, debugger).
    fn external(&mut self, cmd: &ExternalCmd) -> std::io::Result<Result<Option<i32>, String>>;
    /// Keys such as Ctrl+1..9 arrive with every modifier.
    fn enhanced_keys(&self) -> bool;
    /// Receive each frame's per-cell pointer shapes (row-major).
    fn wants_pointers(&self) -> bool {
        false
    }
    fn set_pointers(&mut self, _shapes: Vec<Pointer>, _width: u16) {}
}

/// The terminal build: crossterm on the real TTY.
struct TermSurface {
    tui: term::Tui,
    ctl: InputControl,
}

impl Surface for TermSurface {
    type B = term::Backend;
    fn terminal(&mut self) -> &mut ratatui::Terminal<Self::B> {
        &mut self.tui.terminal
    }
    fn set_mouse(&mut self, on: bool) -> std::io::Result<()> {
        if on {
            term::enable_mouse()
        } else {
            term::disable_mouse()
        }
    }
    fn reassert_mouse(&mut self) {
        if term::mouse_enabled() {
            let _ = term::enable_mouse();
        }
    }
    fn external(&mut self, cmd: &ExternalCmd) -> std::io::Result<Result<Option<i32>, String>> {
        self.ctl.paused.store(true, Ordering::SeqCst);
        // let the reader thread finish its current poll
        std::thread::sleep(Duration::from_millis(60));
        let res = self.tui.suspend(|| run_external(cmd));
        self.ctl.paused.store(false, Ordering::SeqCst);
        res
    }
    fn enhanced_keys(&self) -> bool {
        self.tui.enhanced_keys
    }
}

/// The app's event channel, for front ends that bring their own input.
pub fn channel() -> (
    tokio::sync::mpsc::UnboundedSender<AppEvent>,
    tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
) {
    App::channel()
}

/// OS pointer shape for a cell (lowlvl-desktop sets the window cursor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pointer {
    #[default]
    Default,
    Text,
    ResizeHorizontal,
    /// Over a clickable tab, button, card or row.
    Hand,
}

/// Latest frame's pointer shapes, read by the desktop window on mouse moves.
pub type PointerMap = std::sync::Arc<std::sync::Mutex<Vec<Pointer>>>;

/// Whether this process is the native window (`lowlvl-desktop`).
static DESKTOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_desktop() {
    DESKTOP.store(true, Ordering::SeqCst);
}
pub fn is_desktop() -> bool {
    DESKTOP.load(Ordering::SeqCst)
}

/// Text copied in the editor goes here too (the desktop app's system clipboard).
type ClipboardSink = Box<dyn Fn(&str) + Send + Sync>;
static CLIPBOARD: std::sync::OnceLock<ClipboardSink> = std::sync::OnceLock::new();
pub fn set_clipboard_sink(f: impl Fn(&str) + Send + Sync + 'static) {
    let _ = CLIPBOARD.set(Box::new(f));
}
pub(crate) fn copied(text: &str) {
    if let Some(f) = CLIPBOARD.get() {
        f(text);
    }
}

/// Start the TUI and block until the user quits.
/// Returns `true` when the user asked to restart into a just-installed update.
pub fn run(opts: LaunchOptions) -> std::io::Result<bool> {
    run_with_plotter(opts, None, None)
}
pub fn run_with_plotter(
    opts: LaunchOptions,
    plot: Option<(String, u32)>,
    session: Option<std::path::PathBuf>,
) -> std::io::Result<bool> {
    term::install_panic_hook();
    // Saved preference decides whether clicks are captured from the first frame.
    let mouse = opts
        .paths
        .as_ref()
        .map(|p| {
            lowlvl_core::config::Config::load(&p.config_file())
                .config
                .mouse_enabled
        })
        .unwrap_or(true);
    let (tx, rx) = App::channel();
    let tui = term::Tui::enter(mouse)?;
    let ctl = InputControl::default();
    input::spawn_reader(tx.clone(), ctl.clone())?;
    let mut surface = TermSurface {
        tui,
        ctl: ctl.clone(),
    };
    let res = run_on(&mut surface, tx, rx, opts, plot, session);
    ctl.stop.store(true, Ordering::SeqCst);
    drop(surface);
    res
}

/// Run the app on any [`Surface`] until the user quits.
pub fn run_on<S: Surface>(
    surface: &mut S,
    tx: tokio::sync::mpsc::UnboundedSender<AppEvent>,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
    opts: LaunchOptions,
    plot: Option<(String, u32)>,
    session: Option<std::path::PathBuf>,
) -> std::io::Result<bool> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        // Bounded: serial readers drop (and count) data rather than queue without limit.
        let (serial_tx, mut serial_rx) = tokio::sync::mpsc::channel(512);
        let mut app = App::new(opts, tx, serial_tx, surface.enhanced_keys());
        if let Some(path) = session {
            app.started = true;
            app.join_companion(&path)?;
        } else if let Some((port, baud)) = plot {
            app.started = true;
            app.start_plot(port, baud)?;
        } else {
            spawn_background(&app);
            app.start_sim_link();
        }
        let mut mouse_on = app.config.mouse_enabled;
        surface.set_mouse(mouse_on)?;
        let (meter_tx, mut meter_rx) = tokio::sync::watch::channel(telemetry::Reading::default());
        let mut meter: Option<tokio::task::JoinHandle<()>> = None;
        let mut stop_signal = std::pin::pin!(stop_signal());
        let mut next_plot = std::time::Instant::now();
        let mut had_job = false;
        loop {
            // Drain bursty input immediately but, while serial data or a live plot
            // streams in, draw at most one frame per FRAME (~30 FPS) so a flood
            // (e.g. framing noise at the wrong baud) cannot pin a CPU core.
            let now = std::time::Instant::now();
            let throttle = app.streaming();
            if app.dirty && (!throttle || now >= next_plot) {
                if throttle {
                    next_plot = now + FRAME;
                }
                surface.terminal().draw(|f| app.render(f))?;
                app.dirty = false;
                if surface.wants_pointers() {
                    let (w, h) = (app.screen.width, app.screen.height);
                    let shapes = (0..h)
                        .flat_map(|y| (0..w).map(move |x| (x, y)))
                        .map(|(x, y)| app.pointer_shape(x, y))
                        .collect();
                    surface.set_pointers(shapes, w);
                }
                if !app.started {
                    // Start opted-in board checks only after the first draw.
                    app.after_first_frame();
                }
            }
            let enabled = app.desk.standalone.is_none()
                && app.config.telemetry_style != lowlvl_core::config::TelemetryStyle::Off;
            if enabled && meter.is_none() {
                meter = Some(tokio::spawn(telemetry::monitor(meter_tx.clone())));
            }
            if !enabled && let Some(task) = meter.take() {
                task.abort();
            }
            let timeout = if throttle && app.dirty {
                next_plot
                    .saturating_duration_since(std::time::Instant::now())
                    .max(Duration::from_millis(1))
            } else {
                app.tick_interval()
            };
            let mut reassert = false;
            tokio::select! {
                Ok(()) = meter_rx.changed(), if enabled => {
                    app.reading = *meter_rx.borrow_and_update();
                    app.dirty = true;
                }
                ev = rx.recv() => {
                    if let Some(ev) = ev {
                        reassert |= resets_modes(&ev);
                        app.handle_event(ev);
                        // drain bursts (paste, fast output) before redrawing
                        let mut n = 0;
                        while n < 512 {
                            match rx.try_recv() {
                                Ok(ev) => {
                                    reassert |= resets_modes(&ev);
                                    app.handle_event(ev)
                                }
                                Err(_) => break,
                            }
                            n += 1;
                        }
                    }
                }
                ev = serial_rx.recv() => {
                    if let Some(ev) = ev {
                        app.handle_event(AppEvent::Serial(ev));
                        let mut n = 0;
                        while n < 256 {
                            match serial_rx.try_recv() {
                                Ok(ev) => app.handle_event(AppEvent::Serial(ev)),
                                Err(_) => break,
                            }
                            n += 1;
                        }
                    }
                }
                () = tokio::time::sleep(timeout) => {}
                () = &mut stop_signal => {
                    // SIGTERM / SIGHUP / Ctrl+C from outside: leave now (no prompts)
                    app.quit = true;
                }
            }
            app.on_tick();
            // Preferences > Mouse clicks applies at once.
            if app.config.mouse_enabled != mouse_on {
                mouse_on = app.config.mouse_enabled;
                surface.set_mouse(mouse_on)?;
            }
            // A finished tool, a resize or a focus change may have touched
            // terminal modes: claim the mouse again.
            let busy = app.job.is_some();
            if mouse_on && ((had_job && !busy) || reassert) {
                surface.reassert_mouse();
            }
            had_job = busy;
            if let Some(cmd) = app.suspend.take() {
                let res = surface.external(&cmd)?;
                app.after_external(&cmd, res);
                app.dirty = true;
            }
            if app.quit {
                break;
            }
        }
        app.lsp_shutdown();
        // close serial ports (joins their reader threads) and flush logs
        for w in app.ws.windows_mut() {
            if let workspace::Content::Serial(v) = &mut w.content {
                v.flush_log();
            }
        }
        app.desk.bridge.disconnect();
        app.serial.clear();
        if let Some(j) = app.job.take() {
            j.abort.abort();
        }
        // give clangd a moment to receive `exit`
        tokio::time::sleep(Duration::from_millis(50)).await;
        // whatever is still running (and what it started) goes now
        lowlvl_engine::process_registry::global().kill_all();
        Ok(app.restart_requested)
    })
}

/// Terminal events after which some terminals drop mouse reporting.
fn resets_modes(ev: &AppEvent) -> bool {
    use ratatui::crossterm::event::Event;
    matches!(ev, AppEvent::Term(Event::Resize(..) | Event::FocusGained))
}

/// Resolves when the OS asks us to stop: SIGTERM, SIGHUP (terminal closed) or
/// SIGINT on Unix; Ctrl+C / Ctrl+Break / closing the console on Windows. In
/// raw mode a typed Ctrl+C is a key, not a signal, so this is only the outside.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut term), Ok(mut hup), Ok(mut int)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
            signal(SignalKind::interrupt()),
        ) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = term.recv() => {}
            _ = hup.recv() => {}
            _ = int.recv() => {}
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close};
        let (Ok(mut c), Ok(mut b), Ok(mut x)) = (ctrl_c(), ctrl_break(), ctrl_close()) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = c.recv() => {}
            _ = b.recv() => {}
            _ = x.recv() => {}
        }
    }
    #[cfg(not(any(unix, windows)))]
    std::future::pending::<()>().await
}
