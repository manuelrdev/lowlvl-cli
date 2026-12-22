// SPDX-License-Identifier: Apache-2.0
//! The simulation thread. The GUI (and the lowlvl-cli link) send [`Cmd`]s;
//! the thread advances the [`Sim`] in real time, publishes a [`View`] for
//! drawing and emits [`Event`]s for the link. It blocks while paused, so an
//! idle simulator uses no CPU.

use crate::avr::load;
use crate::part::{McuDef, PartDef};
use crate::project::{NetId, PinRef, Project};
use crate::sim::{Fault, Firmware, PartState, Sim};
use lowlvl_core::simlink::{BoardInfo, FirmwareFormat};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Samples kept per scope channel.
pub const SCOPE_SAMPLES: usize = 2000;

pub enum Cmd {
    SetProject(Project),
    AddDef(PartDef),
    Run,
    Pause,
    Reset,
    Speed(f32),
    /// Advance exactly this many seconds (Simulation → Step).
    Step(f64),
    Press(u32, bool),
    SerialIn(Vec<u8>),
    SetBaud(u32),
    Flash {
        format: FirmwareFormat,
        path: PathBuf,
        fqbn: String,
    },
    /// A flash image already in memory (the built-in demo firmware).
    FlashImage {
        image: Vec<u8>,
        fqbn: String,
    },
    Active(Option<u32>),
    /// Frame-rate cap while running (25–60).
    MaxFps(u32),
    Shutdown,
    /// A virtual-HAL build finished.
    Built(Result<(PathBuf, String), String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Serial(Vec<u8>),
    Probe {
        t_ms: f64,
        channels: [Option<f32>; 4],
    },
    State {
        running: bool,
        speed: f32,
        fps: f32,
        faults: Vec<String>,
    },
    Flashed {
        ok: bool,
        message: String,
    },
    Board(Option<BoardInfo>),
}

/// Everything the GUI draws, refreshed by the simulation thread.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub running: bool,
    pub time: f64,
    pub speed: f32,
    pub fps: f32,
    pub states: HashMap<u32, PartState>,
    pub net_volts: Vec<f32>,
    pub net_of: HashMap<PinRef, NetId>,
    pub pin_amps: HashMap<PinRef, f32>,
    pub faults: Vec<Fault>,
    pub serial: String,
    pub scope: [VecDeque<(f64, f32)>; 4],
    pub board: Option<BoardInfo>,
    pub engine: &'static str,
    pub status: Option<(bool, String)>,
    pub building: bool,
    /// Bumped on every publish so the GUI knows when to repaint.
    pub generation: u64,
}

pub struct Runner {
    pub tx: Sender<Cmd>,
    pub view: Arc<Mutex<View>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn board_info(sim: &Sim) -> Option<BoardInfo> {
    let (_, def) = sim.active_board()?;
    let mcu = def.mcu.as_ref()?;
    Some(BoardInfo {
        board_name: def.title.clone(),
        fqbn: mcu.fqbn.clone(),
        engine: mcu.engine.clone(),
        voltage: mcu.voltage,
    })
}

fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > max {
        return Err(format!(
            "{} is larger than {} KiB",
            path.display(),
            max / 1024
        ));
    }
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

impl Runner {
    /// Start the simulation thread. `events` receives link events; `notify`
    /// is called after each published frame (wakes the GUI).
    pub fn spawn(
        defs: Vec<PartDef>,
        build_dir: PathBuf,
        events: Sender<Event>,
        notify: Box<dyn Fn() + Send>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let view = Arc::new(Mutex::new(View {
            speed: 1.0,
            engine: "idle",
            ..Default::default()
        }));
        let v = view.clone();
        let self_tx = tx.clone();
        let thread = std::thread::Builder::new()
            .name("lowlvl-sim".into())
            .spawn(move || run(defs, build_dir, rx, self_tx, v, events, notify))
            .ok();
        Self { tx, view, thread }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Loop {
    sim: Sim,
    build_dir: PathBuf,
    self_tx: Sender<Cmd>,
    events: Sender<Event>,
    max_fps: u32,
    status: Option<(bool, String)>,
    building: bool,
    scope: [VecDeque<(f64, f32)>; 4],
    serial: String,
    board: Option<BoardInfo>,
    last_state: Option<(bool, f32, Vec<String>)>,
}

fn run(
    defs: Vec<PartDef>,
    build_dir: PathBuf,
    rx: Receiver<Cmd>,
    self_tx: Sender<Cmd>,
    view: Arc<Mutex<View>>,
    events: Sender<Event>,
    notify: Box<dyn Fn() + Send>,
) {
    let mut l = Loop {
        sim: Sim::new(defs),
        build_dir,
        self_tx,
        events,
        max_fps: 60,
        status: None,
        building: false,
        scope: Default::default(),
        serial: String::new(),
        board: None,
        last_state: None,
    };
    let mut last = Instant::now();
    let mut frames = 0u32;
    let mut fps_at = Instant::now();
    let mut fps = 0.0f32;
    let mut generation = 0u64;
    loop {
        let frame = Duration::from_secs_f64(1.0 / l.max_fps.clamp(1, 120) as f64);
        let cmd = if l.sim.running {
            match rx.recv_timeout(frame.saturating_sub(last.elapsed())) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        };
        let mut changed = false;
        if let Some(c) = cmd {
            if matches!(c, Cmd::Shutdown) {
                return;
            }
            l.handle(c);
            changed = true;
            while let Ok(c) = rx.try_recv() {
                if matches!(c, Cmd::Shutdown) {
                    return;
                }
                l.handle(c);
            }
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64();
        if l.sim.running && dt >= frame.as_secs_f64() * 0.9 {
            last = now;
            l.sim.advance(dt.min(0.1) * l.sim.speed as f64);
            l.sample();
            frames += 1;
            changed = true;
        } else if !l.sim.running {
            last = now;
        }
        if fps_at.elapsed() >= Duration::from_secs(1) {
            fps = frames as f32 / fps_at.elapsed().as_secs_f32();
            frames = 0;
            fps_at = Instant::now();
        }
        if changed {
            l.emit_link(fps);
            generation += 1;
            if let Ok(mut v) = view.lock() {
                l.publish(&mut v, fps, generation);
            }
            notify();
        }
    }
}

impl Loop {
    fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::SetProject(p) => self.sim.set_project(p),
            Cmd::AddDef(d) => self.sim.add_def(d),
            Cmd::Run => {
                if self.sim.has_firmware() || !self.sim.project.parts.is_empty() {
                    self.sim.running = true;
                }
            }
            Cmd::Pause => self.sim.running = false,
            Cmd::Reset => {
                self.sim.reset();
                self.scope = Default::default();
                self.serial.clear();
            }
            Cmd::Speed(s) => self.sim.speed = s.clamp(0.01, 1.0),
            Cmd::Step(dt) => {
                // `advance` covers at most 0.25 s a call; sample after each chunk
                let was = self.sim.running;
                self.sim.running = true;
                let end = self.sim.time + dt.clamp(0.0, 600.0);
                while self.sim.time < end - 1e-9 {
                    self.sim.advance(end - self.sim.time);
                    self.sample();
                }
                self.sim.running = was;
            }
            Cmd::Press(u, d) => self.sim.press(u, d),
            Cmd::SerialIn(b) => self.sim.serial_input(&b),
            Cmd::SetBaud(b) => self.sim.baud = b,
            Cmd::Active(u) => {
                self.sim.active = u;
                let p = self.sim.project.clone();
                self.sim.set_project(p);
            }
            Cmd::MaxFps(f) => self.max_fps = f.clamp(10, 120),
            Cmd::Flash { format, path, fqbn } => self.flash(format, &path, &fqbn),
            Cmd::FlashImage { image, fqbn } => {
                self.select_board(&fqbn);
                match self.sim.load(Firmware::Image(image)) {
                    Ok(m) => self.flashed(true, m),
                    Err(e) => self.flashed(false, e),
                }
            }
            Cmd::Built(r) => {
                self.building = false;
                match r.and_then(|(exe, _)| self.sim.load(Firmware::Native(exe))) {
                    Ok(m) => self.flashed(true, m),
                    Err(e) => self.flashed(false, e),
                }
            }
            Cmd::Shutdown => {}
        }
    }

    /// Make a placed board with this FQBN the active one, if there is one.
    fn select_board(&mut self, fqbn: &str) {
        if !fqbn.is_empty()
            && self
                .sim
                .active_board()
                .and_then(|(_, d)| d.mcu.as_ref())
                .is_none_or(|m| m.fqbn != fqbn)
        {
            let uid = self.sim.project.parts.iter().find_map(|p| {
                let d = self.sim.def(&p.part)?;
                (d.mcu.as_ref()?.fqbn == fqbn).then_some(p.uid)
            });
            if uid.is_some() {
                self.sim.active = uid;
                let p = self.sim.project.clone();
                self.sim.set_project(p);
            }
        }
    }

    fn flash(&mut self, format: FirmwareFormat, path: &Path, fqbn: &str) {
        self.select_board(fqbn);
        let result = match format {
            FirmwareFormat::Hex => read_capped(path, 1 << 20).and_then(|b| {
                load::parse_hex(&String::from_utf8_lossy(&b))
                    .and_then(|img| self.sim.load(Firmware::Image(img)))
            }),
            FirmwareFormat::Elf => read_capped(path, 8 << 20).and_then(|b| {
                load::parse_elf(&b).and_then(|img| self.sim.load(Firmware::Image(img)))
            }),
            FirmwareFormat::NativeHal => {
                let Some(mcu) = self.sim.active_board().and_then(|(_, d)| d.mcu.clone()) else {
                    self.flashed(false, "place a microcontroller board first".into());
                    return;
                };
                self.start_build(path.to_path_buf(), mcu);
                return;
            }
        };
        match result {
            Ok(m) => self.flashed(true, m),
            Err(e) => self.flashed(false, e),
        }
    }

    fn start_build(&mut self, sketch: PathBuf, mcu: McuDef) {
        self.building = true;
        self.status = Some((
            true,
            format!("compiling {} for the virtual HAL…", sketch.display()),
        ));
        let out = self
            .build_dir
            .join(format!("{:08x}", fnv(&sketch.display().to_string())));
        let tx = self.self_tx.clone();
        let _ = std::thread::Builder::new()
            .name("hal build".into())
            .spawn(move || {
                let _ = tx.send(Cmd::Built(crate::hal::build(&sketch, &out, &mcu)));
            });
    }

    fn flashed(&mut self, ok: bool, message: String) {
        self.status = Some((ok, message.clone()));
        let _ = self.events.send(Event::Flashed { ok, message });
    }

    fn sample(&mut self) {
        for (t, probes) in self.sim.take_probes() {
            for (ch, v) in probes.iter().enumerate() {
                if let Some(v) = v {
                    let q = &mut self.scope[ch];
                    if q.len() == SCOPE_SAMPLES {
                        q.pop_front();
                    }
                    q.push_back((t, *v));
                }
            }
            let _ = self.events.send(Event::Probe {
                t_ms: t * 1000.0,
                channels: probes,
            });
        }
        let out = self.sim.take_serial();
        if !out.is_empty() {
            self.serial.push_str(&String::from_utf8_lossy(&out));
            if self.serial.len() > 64 * 1024 {
                let cut = self.serial.len() - 48 * 1024;
                let cut = (cut..self.serial.len())
                    .find(|i| self.serial.is_char_boundary(*i))
                    .unwrap_or(0);
                self.serial.drain(..cut);
            }
            let _ = self.events.send(Event::Serial(out));
        }
    }

    fn emit_link(&mut self, fps: f32) {
        let board = board_info(&self.sim);
        if board != self.board {
            self.board = board.clone();
            let _ = self.events.send(Event::Board(board));
        }
        let faults: Vec<String> = self.sim.faults.iter().map(|f| f.message.clone()).collect();
        let state = (self.sim.running, self.sim.speed, faults.clone());
        if self.last_state.as_ref() != Some(&state) {
            self.last_state = Some(state);
            let _ = self.events.send(Event::State {
                running: self.sim.running,
                speed: self.sim.speed,
                fps,
                faults,
            });
        }
    }

    fn publish(&self, v: &mut View, fps: f32, generation: u64) {
        v.running = self.sim.running;
        v.time = self.sim.time;
        v.speed = self.sim.speed;
        v.fps = fps;
        v.states = self.sim.states.clone();
        v.net_volts = self.sim.net_volts.clone();
        v.net_of = self.sim.netlist.net_of.clone();
        v.pin_amps = self.sim.pin_amps.clone();
        v.faults = self.sim.faults.clone();
        v.serial = self.serial.clone();
        v.scope = self.scope.clone();
        v.board = self.board.clone();
        v.engine = self.sim.engine_name();
        v.status = self.status.clone();
        v.building = self.building;
        v.generation = generation;
    }
}

fn fnv(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::catalog;
    use crate::project::Placed;

    #[test]
    fn runner_flashes_hex_and_streams_serial() {
        let dir = tempfile::tempdir().unwrap();
        let hex = dir.path().join("blink.hex");
        std::fs::write(&hex, include_str!("../testdata/blink-serial.hex")).unwrap();
        let (etx, erx) = mpsc::channel();
        let r = Runner::spawn(catalog(), dir.path().join("build"), etx, Box::new(|| {}));
        let mut p = Project::default();
        let uid = p.uid();
        p.parts.push(Placed {
            uid,
            part: "arduino-uno-r3".into(),
            x: 0.0,
            y: 0.0,
            rot: 0,
            flip: false,
            locked: false,
            props: Default::default(),
        });
        r.send(Cmd::SetProject(p));
        r.send(Cmd::Flash {
            format: FirmwareFormat::Hex,
            path: hex,
            fqbn: "arduino:avr:uno".into(),
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        let (mut flashed, mut serial, mut board) = (false, String::new(), None);
        while Instant::now() < deadline && !(flashed && serial.contains("blink 1")) {
            match erx.recv_timeout(Duration::from_millis(100)) {
                Ok(Event::Flashed { ok, message }) => {
                    assert!(ok, "{message}");
                    flashed = true;
                }
                Ok(Event::Serial(b)) => serial.push_str(&String::from_utf8_lossy(&b)),
                Ok(Event::Board(b)) => board = b,
                _ => {}
            }
        }
        assert!(flashed);
        assert!(serial.contains("lowlvl-sim ready"), "{serial}");
        assert_eq!(board.unwrap().board_name, "Arduino UNO R3");
        let v = r.view.lock().unwrap().clone();
        assert!(v.running && v.engine == "avr8");
    }
}
