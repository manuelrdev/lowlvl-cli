// SPDX-License-Identifier: Apache-2.0
// A GUI app on Windows: no console window behind it.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! `lowlvl-sim`: a Fritzing-style circuit and microcontroller simulator.
//!
//! winit owns the window and input; every pixel is drawn on the CPU with
//! tiny-skia (shapes), fontdue (text) and resvg (imported part art), then
//! presented with softbuffer. No GPU API is used. The simulation runs on its
//! own thread (`lowlvl-sim-core::runner`); the window sleeps
//! (`ControlFlow::Wait`) whenever nothing moves.
#![forbid(unsafe_code)]

mod app;
mod chrome;
mod draw_parts;
mod gfx;
mod input;
mod library;
mod link;
mod pcb;
mod schematic;
mod sheet;
mod telemetry;
mod templates;
mod theme;
mod ui;
mod views;

use app::App;
use clap::Parser;
use input::{Button, Key};
use lowlvl_core::paths::AppPaths;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};
use theme::{Performance, Settings};
use tiny_skia::{Pixmap, PixmapMut};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WKey, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TARGET: &str = env!("LOWLVL_TARGET");
const MAC: bool = cfg!(target_os = "macos");

#[derive(Debug, Parser)]
#[command(
    name = "lowlvl-sim",
    about = "Circuit and microcontroller simulator for lowlvl-cli (CPU-only rendering)",
    disable_version_flag = true
)]
struct Cli {
    /// A .lsim circuit to open, or a part (.fzpz / .lowlvl-part.json) to import
    path: Option<PathBuf>,
    /// Colour theme (any lowlvl-cli theme, or "Fritzing Classic Light")
    #[arg(long, value_name = "NAME")]
    theme: Option<String>,
    /// Legacy / low-spec mode: 1x buffer, 30 FPS, no shadows or blur
    #[arg(long)]
    legacy: bool,
    /// Window size in logical pixels, WIDTHxHEIGHT
    #[arg(long, default_value = "1360x840")]
    size: String,
    /// Render one frame to a PNG and exit (no window; for screenshots and CI)
    #[arg(long, value_name = "PNG")]
    render: Option<PathBuf>,
    /// With --render: open this example circuit instead of PATH (0-10)
    #[arg(long, value_name = "N")]
    template: Option<usize>,
    /// With --render: simulated seconds to run first
    #[arg(long, value_name = "SECONDS", default_value_t = 0.0)]
    run: f64,
    /// With --render: the tab to show (1-5)
    #[arg(long, value_name = "N", default_value_t = 1)]
    tab: usize,
    /// With --render: device pixel scale
    #[arg(long, default_value_t = 1.0)]
    scale: f32,
    /// Print frames per second and average frame time to stderr every 5 s
    #[arg(long)]
    stats: bool,
    /// Print the version and exit
    #[arg(short = 'V', long)]
    version: bool,
}

/// Frame counters for `--stats`.
struct Stats {
    since: Instant,
    frames: u32,
    busy: Duration,
}

#[derive(Debug, Clone, Copy)]
enum UserEvent {
    /// The simulation published a new view.
    Frame,
}

struct Win {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct Shell {
    app: App,
    cli: Cli,
    win: Option<Win>,
    scale: f64,
    pix: Option<Pixmap>,
    last_frame: Instant,
    /// Start of the previous drawn frame, for the smoothed frame rate.
    prev_start: Option<Instant>,
    error: Option<String>,
    cursor: CursorIcon,
    /// The window shows an older state than the app has.
    behind: bool,
    stats: Option<Stats>,
}

fn parse_size(s: &str) -> (f64, f64) {
    s.split_once('x')
        .and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
        .map(|(w, h)| (w.clamp(800.0, 7680.0), h.clamp(560.0, 4320.0)))
        .unwrap_or((1360.0, 840.0))
}

/// Tell macOS our pixels are sRGB, like the window. Otherwise it converts
/// every frame to the screen's colour space on the CPU, which cost more than
/// drawing the frame; this way the GPU does it while compositing.
#[cfg(target_os = "macos")]
fn match_colours() {
    use objc2_app_kit::{NSApplication, NSColorSpace};
    let Some(main) = objc2::MainThreadMarker::new() else {
        return;
    };
    let cs = NSColorSpace::sRGBColorSpace();
    for w in NSApplication::sharedApplication(main).windows() {
        w.setColorSpace(Some(&cs));
    }
}

impl Shell {
    /// Device pixels per logical pixel for drawing (1 in legacy mode).
    fn draw_scale(&self) -> f32 {
        match self.app.settings.performance {
            Performance::High => self.scale as f32,
            Performance::Legacy => 1.0,
        }
    }

    fn redraw(&mut self) {
        let started = Instant::now();
        let ds = self.draw_scale();
        let Some(win) = &mut self.win else { return };
        let size = win.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        self.app.size = (
            size.width as f32 / self.scale as f32,
            size.height as f32 / self.scale as f32,
        );
        // legacy: draw at logical size and upscale by whole pixels
        let factor = if ds < self.scale as f32 {
            (self.scale.round() as usize).max(1)
        } else {
            1
        };
        let (pw, ph) = (
            size.width.div_ceil(factor as u32),
            size.height.div_ceil(factor as u32),
        );
        // smoothed frames per second; a pause of half a second reads as idle
        let since = self.prev_start.map(|t| started - t);
        self.prev_start = Some(started);
        self.app.fps = match since {
            Some(d) if d < Duration::from_millis(500) && !d.is_zero() => {
                let now = 1.0 / d.as_secs_f32();
                if self.app.fps > 0.0 {
                    self.app.fps * 0.85 + now * 0.15
                } else {
                    now
                }
            }
            _ => 0.0,
        };
        let draw_scale = pw as f32 / self.app.size.0;
        if win.surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buf) = win.surface.buffer_mut() else {
            return;
        };
        if factor == 1 {
            // straight into the window's buffer: no second frame in memory
            self.pix = None;
            let bytes = bytemuck::cast_slice_mut(&mut buf);
            let Some(pix) = PixmapMut::from_bytes(bytes, pw, ph) else {
                return;
            };
            self.app.render(pix, draw_scale);
            gfx::to_softbuffer(&mut buf);
        } else {
            if self
                .pix
                .as_ref()
                .is_none_or(|p| p.width() != pw || p.height() != ph)
            {
                self.pix = Pixmap::new(pw, ph);
            }
            let Some(pix) = &mut self.pix else { return };
            self.app.render(pix.as_mut(), draw_scale);
            gfx::present(
                pix,
                &mut buf,
                size.width as usize,
                size.height as usize,
                factor,
            );
        }
        let _ = buf.present();
        // pace from the frame's start, so a frame that takes 17 ms still
        // leaves room for 60 FPS instead of adding a full interval after it
        self.last_frame = started;
        if let Some(st) = &mut self.stats {
            st.frames += 1;
            st.busy += started.elapsed();
            let span = st.since.elapsed();
            if span >= Duration::from_secs(5) {
                eprintln!(
                    "lowlvl-sim: {:.1} frames/s, {:.2} ms per frame ({}x{} px, {:?})",
                    f64::from(st.frames) / span.as_secs_f64(),
                    st.busy.as_secs_f64() * 1000.0 / f64::from(st.frames),
                    size.width,
                    size.height,
                    self.app.settings.performance,
                );
                *st = Stats {
                    since: Instant::now(),
                    frames: 0,
                    busy: Duration::ZERO,
                };
            }
        }
    }

    fn request(&self) {
        if let Some(w) = &self.win {
            w.window.request_redraw();
        }
    }

    fn update_cursor(&mut self) {
        use app::{Drag, inside};
        let a = &self.app;
        let over = |r| matches!(a.drag, Drag::None) && inside(r, a.mouse.0, a.mouse.1);
        let scope = a.tab == app::Tab::Breadboard && a.settings.scope_dock;
        let c = if matches!(a.drag, Drag::Splitter { .. }) || over(a.hits.splitter) {
            CursorIcon::EwResize
        } else if matches!(a.drag, Drag::DockSplit { .. }) || over(a.hits.dock_split) {
            CursorIcon::NsResize
        } else if matches!(a.drag, Drag::ScopeResize { .. }) || scope && over(a.hits.scope_grip) {
            CursorIcon::NwseResize
        } else if matches!(a.drag, Drag::ScopeMove { .. } | Drag::Pan { .. }) {
            CursorIcon::Grabbing
        } else if self.app.space {
            CursorIcon::Grab
        } else if self.app.hover_pin.is_some() || self.app.wiring.is_some() {
            CursorIcon::Crosshair
        } else if matches!(
            self.app.drag,
            app::Drag::Move { .. } | app::Drag::Palette { .. }
        ) {
            CursorIcon::Move
        } else if self.app.hover_part.is_some() || self.app.hover_wire.is_some() {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        };
        if c != self.cursor {
            self.cursor = c;
            if let Some(w) = &self.win {
                w.window.set_cursor(c);
            }
        }
    }

    fn frame_interval(&self) -> Duration {
        Duration::from_secs(1) / self.app.settings.performance.fps().max(1)
    }

    /// Sleep until something happens; at the latest until a frame that was
    /// held back is due, or a message has to go away.
    fn schedule(&mut self, el: &ActiveEventLoop) {
        let due = self.last_frame + self.frame_interval();
        let next = if self.behind {
            Some(due)
        } else {
            self.app.next_deadline().map(|t| t.max(due))
        };
        el.set_control_flow(match next {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }

    /// Take over the simulation's newest state and draw it if it looks
    /// different, at most once per frame interval.
    fn update(&mut self) {
        self.behind |= self.app.tick();
        if self.behind && self.last_frame.elapsed() >= self.frame_interval() {
            self.behind = false;
            self.request();
        }
    }
}

impl ApplicationHandler<UserEvent> for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        let (w, h) = parse_size(&self.cli.size);
        let attrs = Window::default_attributes()
            .with_title("lowlvl-sim")
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(800.0, 560.0));
        let window = match el.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => {
                self.error = Some(format!("cannot open a window: {e}"));
                return el.exit();
            }
        };
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|ctx| softbuffer::Surface::new(&ctx, window.clone()));
        match surface {
            Ok(surface) => {
                #[cfg(target_os = "macos")]
                match_colours();
                self.scale = window.scale_factor();
                self.win = Some(Win { window, surface });
                self.app.size = (w as f32, h as f32);
                self.app.fit();
                self.request();
            }
            Err(e) => {
                self.error = Some(format!("cannot create the CPU framebuffer: {e}"));
                el.exit();
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, _e: UserEvent) {
        self.update();
        self.schedule(el);
    }

    fn new_events(&mut self, el: &ActiveEventLoop, cause: winit::event::StartCause) {
        if matches!(cause, winit::event::StartCause::ResumeTimeReached { .. }) {
            self.update();
            self.schedule(el);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let mut redraw = true;
        match event {
            WindowEvent::CloseRequested => self.app.action(app::Action::Exit),
            WindowEvent::Resized(_) => {}
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale = scale_factor;
                self.app.static_layer = None;
            }
            WindowEvent::RedrawRequested => {
                self.app.tick();
                self.behind = false;
                self.redraw();
                redraw = false;
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                // Cmd on macOS, Ctrl elsewhere, drives shortcuts; Opt/Alt
                // turns off snapping while dragging.
                self.app.ctrl = if MAC { s.super_key() } else { s.control_key() };
                self.app.shift = s.shift_key();
                self.app.alt = s.alt_key();
                redraw = false;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                let key = match &event.logical_key {
                    WKey::Named(NamedKey::Space) => Some(Key::Space),
                    WKey::Named(NamedKey::Enter) => Some(Key::Enter),
                    WKey::Named(NamedKey::Escape) => Some(Key::Escape),
                    WKey::Named(NamedKey::Backspace) => Some(Key::Backspace),
                    WKey::Named(NamedKey::Delete) => Some(Key::Delete),
                    WKey::Named(NamedKey::Tab) => Some(Key::Tab),
                    WKey::Named(NamedKey::ArrowUp) => Some(Key::Up),
                    WKey::Named(NamedKey::ArrowDown) => Some(Key::Down),
                    WKey::Named(NamedKey::ArrowLeft) => Some(Key::Left),
                    WKey::Named(NamedKey::ArrowRight) => Some(Key::Right),
                    WKey::Named(NamedKey::F1) => Some(Key::F(1)),
                    WKey::Named(NamedKey::F5) => Some(Key::F(5)),
                    WKey::Named(NamedKey::F6) => Some(Key::F(6)),
                    WKey::Named(NamedKey::F11) => Some(Key::F(11)),
                    WKey::Character(c) => Some(Key::Char(c.to_string())),
                    _ => None,
                };
                #[cfg(target_os = "macos")]
                if pressed && self.app.ctrl && key == Some(Key::Char("h".into())) {
                    use winit::platform::macos::ActiveEventLoopExtMacOS;
                    el.hide_application();
                    return;
                }
                match (pressed, key) {
                    (true, Some(k)) => self.app.key(k),
                    (false, Some(Key::Space)) => self.app.key_up_space(),
                    _ => redraw = false,
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (
                    position.x as f32 / self.scale as f32,
                    position.y as f32 / self.scale as f32,
                );
                let before = self.app.hover_key();
                self.app.mouse_move(x, y);
                self.update_cursor();
                let now = self.app.hover_key();
                redraw = now.is_none() || now != before;
            }
            WindowEvent::CursorLeft { .. } => {
                self.app.hover_pin = None;
                self.app.hover_wire = None;
                self.app.hover_part = None;
                self.app.hover_net = None;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Right => Button::Right,
                    MouseButton::Middle => Button::Middle,
                    _ => return,
                };
                if state == ElementState::Pressed {
                    self.app.mouse_down(b);
                } else {
                    self.app.mouse_up(b);
                }
                self.update_cursor();
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(x, y) => self.app.wheel(x, y, false),
                MouseScrollDelta::PixelDelta(p) => {
                    let s = self.scale as f32;
                    self.app.wheel(p.x as f32 / s, p.y as f32 / s, true)
                }
            },
            WindowEvent::PinchGesture { delta, .. } => self.app.pinch(delta as f32),
            WindowEvent::DroppedFile(path) => self.app.dropped(&path),
            WindowEvent::Focused(false) => {
                self.app.release_all();
            }
            _ => redraw = false,
        }
        if self.app.quit {
            self.app.disconnect();
            el.exit();
            return;
        }
        if redraw {
            self.request();
        }
        self.schedule(el);
    }
}

/// `--render`: draw one frame headlessly and save it as a PNG.
fn render_png(mut app: App, cli: &Cli) -> Result<String, String> {
    let (w, h) = parse_size(&cli.size);
    app.size = (w as f32, h as f32);
    if app.theme.is_fallback {
        eprintln!("lowlvl-sim: {}", app.missing_theme(&app.settings.theme));
    }
    app.toast = None;
    if let Some(t) = cli.template {
        app.load_template(t.min(templates::EXAMPLES.len() - 1));
        app.toast = None;
    } else if let Some(path) = &cli.path {
        // not `open`: a picture must not change what "Open Last Circuit" opens
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        app.load_project(lowlvl_sim_core::project::Project::parse(&text)?, None);
        app.toast = None;
    }
    app.tab = app::Tab::ALL[cli.tab.clamp(1, 5) - 1];
    if cli.run > 0.0 {
        app.runner.send(lowlvl_sim_core::runner::Cmd::Step(cli.run));
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline
            && app
                .runner
                .view
                .lock()
                .map(|v| v.time + 1e-6 < cli.run)
                .unwrap_or(false)
        {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    if cli.run > 0.0 {
        // show it live, as it looks while running
        app.runner.send(lowlvl_sim_core::runner::Cmd::Run);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline
            && !app.runner.view.lock().map(|v| v.running).unwrap_or(true)
        {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    app.tick();
    app.telemetry.poll();
    app.fit();
    let scale = if app.settings.performance == Performance::Legacy {
        1.0
    } else {
        cli.scale.clamp(0.5, 4.0)
    };
    let mut pix =
        Pixmap::new((w as f32 * scale) as u32, (h as f32 * scale) as u32).ok_or("bad size")?;
    let t = Instant::now();
    app.render(pix.as_mut(), scale);
    let first = t.elapsed();
    let t = Instant::now();
    app.render(pix.as_mut(), scale);
    let cached = t.elapsed();
    let out = cli.render.as_ref().ok_or("no output")?;
    pix.save_png(out).map_err(|e| e.to_string())?;
    app.disconnect();
    Ok(format!(
        "{} ({}×{}, first frame {:.1} ms, cached frame {:.1} ms)",
        out.display(),
        pix.width(),
        pix.height(),
        first.as_secs_f64() * 1000.0,
        cached.as_secs_f64() * 1000.0
    ))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.version {
        println!("lowlvl-sim {VERSION} ({TARGET})");
        return ExitCode::SUCCESS;
    }
    let paths = AppPaths::detect();
    let settings_path = paths.as_ref().map(AppPaths::sim_settings_file);
    let mut settings = settings_path
        .as_deref()
        .map(Settings::load)
        .unwrap_or_default();
    if let Some(t) = &cli.theme {
        settings.theme = t.clone();
    }
    if cli.legacy {
        settings.performance = Performance::Legacy;
    }
    let parts_dir = paths.as_ref().map(AppPaths::sim_parts_dir);
    // the built-ins plus every theme downloaded in lowlvl-cli
    let themes = paths.as_ref().map(AppPaths::themes_dir);
    // a headless render never takes over the live CLI link
    let cache_dir = if cli.render.is_some() {
        None
    } else {
        paths.as_ref().map(|p| p.cache_dir.clone())
    };

    if cli.render.is_some() {
        let app = App::new(
            settings,
            None,
            parts_dir,
            cache_dir,
            themes,
            Box::new(|| {}),
        );
        return match render_png(app, &cli) {
            Ok(m) => {
                println!("{m}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("lowlvl-sim: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let mut builder = EventLoop::<UserEvent>::with_user_event();
    // the system's Quit item ends the process at once, without asking about
    // unsaved changes; Cmd+Q comes to the window instead
    #[cfg(target_os = "macos")]
    winit::platform::macos::EventLoopBuilderExtMacOS::with_default_menu(&mut builder, false);
    let event_loop = match builder.build() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("lowlvl-sim: no display available ({e})");
            return ExitCode::FAILURE;
        }
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let notify = Box::new(move || {
        let _ = proxy.send_event(UserEvent::Frame);
    });
    let mut app = App::new(
        settings,
        settings_path,
        parts_dir,
        cache_dir,
        themes,
        notify,
    );
    // always an empty, paused canvas; the last circuit is in the File menu
    if let Some(p) = cli.path.clone() {
        app.open(&p);
    }
    let stats = cli.stats.then(|| Stats {
        since: Instant::now(),
        frames: 0,
        busy: Duration::ZERO,
    });
    let mut shell = Shell {
        app,
        cli,
        stats,
        win: None,
        scale: 1.0,
        pix: None,
        last_frame: Instant::now(),
        prev_start: None,
        error: None,
        cursor: CursorIcon::Default,
        behind: false,
    };
    let result = event_loop.run_app(&mut shell);
    shell.app.disconnect();
    shell
        .app
        .runner
        .send(lowlvl_sim_core::runner::Cmd::Shutdown);
    if let Some(e) = shell.error.or_else(|| result.err().map(|e| e.to_string())) {
        eprintln!("lowlvl-sim: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
