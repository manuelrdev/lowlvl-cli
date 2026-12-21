// SPDX-License-Identifier: Apache-2.0
// A GUI app on Windows: no console window behind it, and closing a console
// can never take the IDE down with it.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! `lowlvl-desktop`: lowlvl-cli in its own native window.
//!
//! winit owns the window and raw input on every OS; the IDE runs on its own
//! thread exactly as in a terminal, drawing into a shared cell grid; this
//! thread paints only changed cells into a CPU framebuffer (softbuffer) and
//! presents only the damaged rectangles. No GPU, OpenGL, Vulkan or DirectX
//! is used, and nothing is drawn while the IDE is idle.
#![forbid(unsafe_code)]

use clap::Parser;
use lowlvl_core::config::Config;
use lowlvl_core::paths::AppPaths;
use lowlvl_desktop::backend::{Shared, SoftbufferBackend};
use lowlvl_desktop::input::{self, Mods, Named};
use lowlvl_desktop::render::{Canvas, Renderer};
use lowlvl_tui::msg::AppEvent;
use lowlvl_tui::{Pointer, Surface};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use ratatui::layout::Size;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{CursorIcon, Icon, Window, WindowId};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TARGET: &str = env!("LOWLVL_TARGET");
const FONT_PT: f32 = 15.;
const MAC: bool = cfg!(target_os = "macos");

#[derive(Debug, Parser)]
#[command(
    name = "lowlvl-desktop",
    about = "lowlvl-cli in its own native window (CPU-only rendering, no GPU needed)",
    disable_version_flag = true
)]
struct Cli {
    /// Sketch folder, project folder or source file to open
    path: Option<PathBuf>,
    /// Colour theme
    #[arg(long, value_name = "NAME")]
    theme: Option<String>,
    /// No update checks of any kind
    #[arg(long)]
    offline: bool,
    /// Open a dedicated serial plotter window for this port
    #[arg(long, value_name = "PORT", conflicts_with = "path")]
    plot: Option<String>,
    #[arg(long, default_value_t = 115200, value_parser = clap::value_parser!(u32).range(1..))]
    baud: u32,
    /// Join a running IDE's plotter session (used for detached plotters)
    #[arg(long, value_name = "SESSION", conflicts_with_all = ["path", "plot"])]
    companion_plotter: Option<PathBuf>,
    /// Font size in points (zoom with Cmd/Ctrl + = - 0)
    #[arg(long, default_value_t = FONT_PT)]
    font_size: f32,
    /// Render a captured frame (JSON cells) to a PNG with this renderer and exit
    #[arg(long, value_name = "JSON", requires = "out")]
    render_frame: Option<PathBuf>,
    #[arg(long, value_name = "PNG")]
    out: Option<PathBuf>,
    /// Columns in the captured frame
    #[arg(long, default_value_t = 152)]
    cols: u16,
    /// Pixel scale for --render-frame (2 = Retina)
    #[arg(long, default_value_t = 2.)]
    scale: f32,
    /// Initial window size in logical pixels, e.g. 1280x720
    #[arg(long, value_name = "WxH", default_value = "1280x800")]
    size: String,
    /// Print the time to the first painted frame, then quit (benchmarks)
    #[arg(long, hide = true)]
    startup_probe: bool,
    /// Print the version and exit
    #[arg(short = 'V', long)]
    version: bool,
}

#[derive(Debug)]
enum UserEvent {
    /// The IDE flushed a frame.
    Frame,
    /// Text copied in the IDE, for the system clipboard.
    Copy(String),
    /// The IDE thread finished.
    Exit(Option<String>),
}

/// The IDE side: draws into the shared grid, receives pointer shapes.
struct DesktopSurface {
    terminal: ratatui::Terminal<SoftbufferBackend>,
    pointers: Arc<Mutex<(Vec<Pointer>, u16)>>,
}

impl Surface for DesktopSurface {
    type B = SoftbufferBackend;
    fn terminal(&mut self) -> &mut ratatui::Terminal<SoftbufferBackend> {
        &mut self.terminal
    }
    fn set_mouse(&mut self, _on: bool) -> std::io::Result<()> {
        // The window always owns the mouse; the IDE ignores clicks when off.
        Ok(())
    }
    fn external(
        &mut self,
        cmd: &lowlvl_tui::app::ExternalCmd,
    ) -> std::io::Result<Result<Option<i32>, String>> {
        Ok(Err(format!(
            "{} needs a terminal: run it from lowlvl-cli",
            cmd.program.display()
        )))
    }
    fn enhanced_keys(&self) -> bool {
        true
    }
    fn wants_pointers(&self) -> bool {
        true
    }
    fn set_pointers(&mut self, shapes: Vec<Pointer>, width: u16) {
        if let Ok(mut p) = self.pointers.lock() {
            *p = (shapes, width);
        }
    }
}

struct Gfx {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    cli: Cli,
    started: Instant,
    proxy: EventLoopProxy<UserEvent>,
    gfx: Option<Gfx>,
    renderer: Renderer,
    canvas: Canvas,
    shared: Arc<Shared>,
    tx: tokio::sync::mpsc::UnboundedSender<AppEvent>,
    ide: Option<(
        tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
        lowlvl_tui::LaunchOptions,
    )>,
    pointers: Arc<Mutex<(Vec<Pointer>, u16)>>,
    mods: Mods,
    mouse: (f64, f64),
    held: Option<input::MouseButtonT>,
    last_cell: (u16, u16),
    /// Fractional wheel/trackpad motion not yet worth a scroll step.
    wheel: input::Wheel,
    grid: (u16, u16),
    zoom: f32,
    scale: f64,
    icon: CursorIcon,
    clipboard: Option<arboard::Clipboard>,
    full: bool,
    closing: Option<Instant>,
    error: Option<String>,
}

impl App {
    fn px(&self) -> f32 {
        self.cli.font_size * self.scale as f32 * self.zoom
    }

    fn send(&self, ev: Event) {
        let _ = self.tx.send(AppEvent::Term(ev));
    }

    /// New window size or font size: rebuild the canvas and tell the IDE.
    fn relayout(&mut self, font_changed: bool) {
        let px = self.px();
        let Some(g) = &mut self.gfx else { return };
        let size = g.window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        if let (Some(nw), Some(nh)) = (NonZeroU32::new(w), NonZeroU32::new(h)) {
            let _ = g.surface.resize(nw, nh);
        }
        g.window.request_redraw();
        if font_changed {
            self.renderer = Renderer::new(px);
        } else {
            self.renderer.invalidate();
        }
        self.canvas = Canvas::new(w as usize, h as usize);
        self.grid = self.renderer.grid(w as usize, h as usize);
        self.shared.set_size(
            Size::new(self.grid.0, self.grid.1),
            Size::new(w.min(u16::MAX as u32) as u16, h.min(u16::MAX as u32) as u16),
        );
        self.full = true;
        self.send(Event::Resize(self.grid.0, self.grid.1));
    }

    fn redraw(&mut self) {
        let Some(g) = &mut self.gfx else { return };
        let (damage, frame) = {
            let Ok(screen) = self.shared.screen.lock() else {
                return;
            };
            (
                self.renderer
                    .paint(&screen.buffer, screen.cursor, &mut self.canvas),
                screen.frame,
            )
        };
        if damage.is_empty() && !self.full {
            return;
        }
        let Ok(mut buf) = g.surface.buffer_mut() else {
            return;
        };
        if buf.len() != self.canvas.pixels.len() {
            return;
        }
        let w = self.canvas.width;
        let partial = buf.age() == 1 && !self.full;
        if partial {
            for &(x, y, dw, dh) in &damage {
                for row in y..(y + dh).min(self.canvas.height) {
                    let a = row * w + x;
                    let b = row * w + (x + dw).min(w);
                    buf[a..b].copy_from_slice(&self.canvas.pixels[a..b]);
                }
            }
            let rects: Vec<softbuffer::Rect> = damage
                .iter()
                .filter_map(|&(x, y, dw, dh)| {
                    Some(softbuffer::Rect {
                        x: x as u32,
                        y: y as u32,
                        width: NonZeroU32::new(dw as u32)?,
                        height: NonZeroU32::new(dh as u32)?,
                    })
                })
                .collect();
            let _ = buf.present_with_damage(&rects);
        } else {
            buf.copy_from_slice(&self.canvas.pixels);
            let _ = buf.present();
        }
        self.full = false;
        if self.cli.startup_probe && frame > 0 {
            println!(
                "first frame painted in {} ms ({}×{} cells, {}×{} px)",
                self.started.elapsed().as_millis(),
                self.grid.0,
                self.grid.1,
                self.canvas.width,
                self.canvas.height
            );
            lowlvl_engine::process_registry::global().kill_all();
            std::process::exit(0);
        }
    }

    fn set_cursor_icon(&mut self, at: (u16, u16)) {
        let shape = self
            .pointers
            .lock()
            .ok()
            .and_then(|p| {
                let (shapes, width) = &*p;
                shapes
                    .get(at.1 as usize * *width as usize + at.0 as usize)
                    .copied()
            })
            .unwrap_or_default();
        let icon = match shape {
            Pointer::Text => CursorIcon::Text,
            Pointer::ResizeHorizontal => CursorIcon::EwResize,
            Pointer::Hand => CursorIcon::Pointer,
            Pointer::Default => CursorIcon::Default,
        };
        if icon != self.icon
            && let Some(g) = &self.gfx
        {
            g.window.set_cursor(icon);
            self.icon = icon;
        }
    }

    fn start_ide(&mut self) {
        let Some((rx, opts)) = self.ide.take() else {
            return;
        };
        let shared = self.shared.clone();
        let pointers = self.pointers.clone();
        let tx = self.tx.clone();
        let proxy = self.proxy.clone();
        let plot = self.cli.plot.clone().map(|p| (p, self.cli.baud));
        let session = self.cli.companion_plotter.clone();
        let spawned = std::thread::Builder::new()
            .name("lowlvl-ide".into())
            .spawn(move || {
                let result =
                    ratatui::Terminal::new(SoftbufferBackend::new(shared)).and_then(|terminal| {
                        let mut surface = DesktopSurface { terminal, pointers };
                        lowlvl_tui::run_on(&mut surface, tx, rx, opts, plot, session)
                    });
                let _ = proxy.send_event(UserEvent::Exit(result.err().map(|e| e.to_string())));
            });
        if let Err(e) = spawned {
            self.error = Some(e.to_string());
        }
    }

    fn key(&mut self, event: &winit::event::KeyEvent) {
        let named = match &event.logical_key {
            Key::Named(n) => Some(match n {
                NamedKey::Enter => Named::Enter,
                NamedKey::Tab => Named::Tab,
                NamedKey::Backspace => Named::Backspace,
                NamedKey::Delete => Named::Delete,
                NamedKey::Escape => Named::Escape,
                NamedKey::ArrowUp => Named::Up,
                NamedKey::ArrowDown => Named::Down,
                NamedKey::ArrowLeft => Named::Left,
                NamedKey::ArrowRight => Named::Right,
                NamedKey::Home => Named::Home,
                NamedKey::End => Named::End,
                NamedKey::PageUp => Named::PageUp,
                NamedKey::PageDown => Named::PageDown,
                NamedKey::Insert => Named::Insert,
                NamedKey::Space => Named::Space,
                NamedKey::F1 => Named::F(1),
                NamedKey::F2 => Named::F(2),
                NamedKey::F3 => Named::F(3),
                NamedKey::F4 => Named::F(4),
                NamedKey::F5 => Named::F(5),
                NamedKey::F6 => Named::F(6),
                NamedKey::F7 => Named::F(7),
                NamedKey::F8 => Named::F(8),
                NamedKey::F9 => Named::F(9),
                NamedKey::F10 => Named::F(10),
                NamedKey::F11 => Named::F(11),
                NamedKey::F12 => Named::F(12),
                _ => return,
            }),
            _ => None,
        };
        let base = match event.key_without_modifiers() {
            Key::Character(s) => s.chars().next(),
            _ => None,
        };
        let text = match &event.logical_key {
            Key::Character(s) => Some(s.as_str()),
            _ => event.text.as_deref(),
        };
        // Window-level shortcuts: font zoom and the system clipboard.
        if named.is_none() && self.mods.primary(MAC) && !self.mods.alt {
            match base {
                Some('=' | '+') => {
                    self.zoom = (self.zoom * 1.1).min(3.);
                    return self.relayout(true);
                }
                Some('-') => {
                    self.zoom = (self.zoom / 1.1).max(0.5);
                    return self.relayout(true);
                }
                Some('0') => {
                    self.zoom = 1.;
                    return self.relayout(true);
                }
                Some('v') if !self.mods.shift => {
                    if let Some(text) = self.clipboard().and_then(|c| c.get_text().ok()) {
                        return self.send(Event::Paste(text));
                    }
                }
                _ => {}
            }
        }
        if let Some(k) = input::key(named, text, base, self.mods) {
            self.send(Event::Key(k));
        }
    }

    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard.as_mut()
    }

    fn cell_at(&self) -> (u16, u16) {
        input::cell(self.mouse.0, self.mouse.1, self.renderer.cell(), self.grid)
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let icon = Icon::from_rgba(include_bytes!("../assets/icon-64.rgba").to_vec(), 64, 64).ok();
        let title = if self.cli.plot.is_some() || self.cli.companion_plotter.is_some() {
            "lowlvl-desktop · Plotter"
        } else {
            "lowlvl-desktop"
        };
        let attrs = Window::default_attributes()
            .with_title(title)
            .with_inner_size({
                let (w, h) = self
                    .cli
                    .size
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
                    .unwrap_or((1280., 800.));
                LogicalSize::new(w.clamp(640., 7680.), h.clamp(360., 4320.))
            })
            .with_min_inner_size(LogicalSize::new(640., 360.))
            .with_window_icon(icon);
        let window = match el.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => {
                self.error = Some(format!("cannot open a window: {e}"));
                return el.exit();
            }
        };
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|ctx| softbuffer::Surface::new(&ctx, window.clone()));
        let surface = match surface {
            Ok(s) => s,
            Err(e) => {
                self.error = Some(format!("cannot create the CPU framebuffer: {e}"));
                return el.exit();
            }
        };
        self.scale = window.scale_factor();
        self.gfx = Some(Gfx { window, surface });
        self.relayout(true);
        self.start_ide();
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Frame => {
                if let Some(g) = &self.gfx {
                    g.window.request_redraw();
                }
                // The layout under a still pointer may have changed.
                if self.last_cell.0 != u16::MAX {
                    self.set_cursor_icon(self.last_cell);
                }
            }
            UserEvent::Copy(text) => {
                if let Some(c) = self.clipboard() {
                    let _ = c.set_text(text);
                }
            }
            UserEvent::Exit(err) => {
                if err.is_some() {
                    self.error = err;
                }
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                // Ask the IDE to quit (it may ask about unsaved files);
                // closing again within five seconds leaves at once.
                if self.closing.is_some_and(|t| t.elapsed().as_secs() < 5) {
                    lowlvl_engine::process_registry::global().kill_all();
                    el.exit();
                    return;
                }
                self.closing = Some(Instant::now());
                self.send(Event::Key(KeyEvent::new(
                    KeyCode::Char('q'),
                    KeyModifiers::CONTROL,
                )));
            }
            WindowEvent::Resized(_) => self.relayout(false),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale = scale_factor;
                self.relayout(true);
            }
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Focused(true) => self.send(Event::FocusGained),
            WindowEvent::Focused(false) => self.send(Event::FocusLost),
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.mods = Mods {
                    shift: s.shift_key(),
                    ctrl: s.control_key(),
                    alt: s.alt_key(),
                    logo: s.super_key(),
                };
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // Releases never repeat an action (same as the Windows console fix).
                if event.state == ElementState::Pressed {
                    self.key(&event);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x, position.y);
                let at = self.cell_at();
                if at != self.last_cell {
                    self.last_cell = at;
                    // A held button drags; otherwise a bare move drives hover.
                    let kind = match self.held {
                        Some(b) => MouseEventKind::Drag(input::button(b)),
                        None => MouseEventKind::Moved,
                    };
                    self.send(Event::Mouse(input::mouse(kind, at, self.mods)));
                    self.set_cursor_icon(at);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                // Column u16::MAX tells the IDE the pointer left: clear hover.
                self.last_cell = (u16::MAX, u16::MAX);
                self.send(Event::Mouse(input::mouse(
                    MouseEventKind::Moved,
                    (u16::MAX, u16::MAX),
                    self.mods,
                )));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button {
                    MouseButton::Left => 0,
                    MouseButton::Right => 1,
                    MouseButton::Middle => 2,
                    _ => return,
                };
                let at = self.cell_at();
                let kind = if state == ElementState::Pressed {
                    self.held = Some(b);
                    MouseEventKind::Down(input::button(b))
                } else {
                    self.held = None;
                    MouseEventKind::Up(input::button(b))
                };
                self.send(Event::Mouse(input::mouse(kind, at, self.mods)));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // macOS turns Shift + wheel into horizontal motion; Shift + wheel
                // is the plotter's Y zoom, so read it back as vertical.
                let shift = self.mods.shift;
                let pick = |x: f64, y: f64| if y == 0. && shift { x } else { y };
                let lines = match delta {
                    MouseScrollDelta::LineDelta(x, y) => pick(x as f64, y as f64),
                    MouseScrollDelta::PixelDelta(p) => {
                        pick(p.x, p.y) / self.renderer.cell().1.max(1) as f64
                    }
                };
                let at = self.cell_at();
                for kind in self.wheel.steps(lines) {
                    self.send(Event::Mouse(input::mouse(kind, at, self.mods)));
                }
            }
            _ => {}
        }
    }
}

fn render_frame(cli: &Cli) -> ExitCode {
    let (Some(src), Some(out)) = (&cli.render_frame, &cli.out) else {
        return ExitCode::FAILURE;
    };
    let result = std::fs::read_to_string(src)
        .map_err(|e| e.to_string())
        .and_then(|t| lowlvl_desktop::frame::from_json(&t, cli.cols))
        .and_then(|buf| {
            let canvas = lowlvl_desktop::render::render_buffer(&buf, cli.font_size * cli.scale);
            lowlvl_desktop::png::encode(&canvas)
                .map_err(|e| e.to_string())
                .map(|png| (png, canvas.width, canvas.height))
        })
        .and_then(|(png, w, h)| {
            std::fs::write(out, png)
                .map(|()| (w, h))
                .map_err(|e| e.to_string())
        });
    match result {
        Ok((w, h)) => {
            println!("{} ({w}×{h})", out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("lowlvl-desktop: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let started = Instant::now();
    let cli = Cli::parse();
    if cli.version {
        println!("lowlvl-desktop {VERSION} ({TARGET})");
        return ExitCode::SUCCESS;
    }
    if cli.render_frame.is_some() {
        return render_frame(&cli);
    }
    let paths = AppPaths::detect();
    lowlvl_engine::portable::init(paths.as_ref());
    lowlvl_tui::set_desktop();
    let theme = cli.theme.clone().or_else(|| {
        paths
            .as_ref()
            .map(|p| Config::load(&p.config_file()).config.theme)
    });
    let opts = lowlvl_tui::LaunchOptions {
        path: cli.path.clone(),
        theme,
        paths,
        target: TARGET.into(),
        offline: cli.offline,
    };
    let event_loop = match EventLoop::<UserEvent>::with_user_event().build() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("lowlvl-desktop: no display available ({e}); use lowlvl-cli in a terminal");
            return ExitCode::FAILURE;
        }
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let frame_proxy = proxy.clone();
    let shared = Shared::new(80, 24, move || {
        let _ = frame_proxy.send_event(UserEvent::Frame);
    });
    let copy_proxy = proxy.clone();
    lowlvl_tui::set_clipboard_sink(move |text| {
        let _ = copy_proxy.send_event(UserEvent::Copy(text.to_owned()));
    });
    let (tx, rx) = lowlvl_tui::channel();
    let font = cli.font_size;
    let mut app = App {
        cli,
        started,
        proxy,
        gfx: None,
        renderer: Renderer::new(font),
        canvas: Canvas::default(),
        shared,
        tx,
        ide: Some((rx, opts)),
        pointers: Arc::new(Mutex::new((Vec::new(), 0))),
        mods: Mods::default(),
        mouse: (0., 0.),
        held: None,
        last_cell: (u16::MAX, u16::MAX),
        wheel: input::Wheel::default(),
        grid: (80, 24),
        zoom: 1.,
        scale: 1.,
        icon: CursorIcon::Default,
        clipboard: None,
        full: true,
        closing: None,
        error: None,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("lowlvl-desktop: {e}");
        return ExitCode::FAILURE;
    }
    lowlvl_engine::process_registry::global().kill_all();
    match app.error {
        Some(e) => {
            eprintln!("lowlvl-desktop: {e}");
            ExitCode::FAILURE
        }
        None => ExitCode::SUCCESS,
    }
}
