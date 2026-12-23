// SPDX-License-Identifier: Apache-2.0
//! The simulation thread. The GUI (and the lowlvl-cli link) send [`Cmd`]s;
//! the thread advances the [`Sim`] in real time, publishes a [`View`] for
//! drawing and emits [`Event`]s for the link. It blocks while paused, so an
//! idle simulator uses no CPU.

use crate::avr::load;
use crate::part::{McuDef, PartDef};
use crate::project::{Netlist, PinRef, Project};
use crate::scope::{CHANNELS, Capture, Panel, Settings};
use crate::sim::{Fault, Firmware, PartState, Sim};
use lowlvl_core::simlink::{BoardInfo, FirmwareFormat};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The scope is redrawn at most this often.
const SCOPE_REFRESH: Duration = Duration::from_millis(55);

pub enum Cmd {
    /// The open project was edited.
    SetProject(Project),
    /// Another project was opened: unload the firmware and start over.
    Open(Project),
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
    /// Put firmware on the board without starting it (an example circuit).
    Load(Firmware),
    Scope(Settings),
    ScopeClear,
    Active(u32),
    /// Frame-rate cap while running (10–60).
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
    pub netlist: Arc<Netlist>,
    pub pin_amps: HashMap<PinRef, f32>,
    pub faults: Vec<Fault>,
    pub serial: Arc<String>,
    /// Serial bytes the board has sent since the start (`serial` is capped).
    pub serial_total: u64,
    pub scope: Arc<Capture>,
    /// The probes' newest readings.
    pub probes: [Option<f32>; CHANNELS],
    pub scope_set: Settings,
    /// A single sweep is armed and has not seen its edge.
    pub scope_waiting: bool,
    pub board: Option<BoardInfo>,
    /// The placed part that is the simulated board.
    pub board_uid: Option<u32>,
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

/// Read a regular file of at most `max` bytes (never a device or a pipe,
/// which may not end).
fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    if !std::fs::metadata(path).map_err(err)?.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut bytes))
        .map_err(err)?;
    if bytes.len() as u64 > max {
        return Err(format!(
            "{} is larger than {} KiB",
            path.display(),
            max / 1024
        ));
    }
    Ok(bytes)
}

/// Same board, whatever its menu options (`arduino:avr:nano:cpu=atmega328old`).
fn same_board(a: &str, b: &str) -> bool {
    a.split(':').take(3).eq(b.split(':').take(3))
}

/// Append serial bytes to `text` as UTF-8. The start of a character whose
/// rest has not arrived yet stays in `pending`.
fn push_utf8(text: &mut String, pending: &mut Vec<u8>, bytes: &[u8]) {
    pending.extend_from_slice(bytes);
    let mut done = 0;
    for chunk in pending.utf8_chunks() {
        text.push_str(chunk.valid());
        done += chunk.valid().len();
        let bad = chunk.invalid();
        let unfinished = done + bad.len() == pending.len()
            && std::str::from_utf8(bad).is_err_and(|e| e.error_len().is_none());
        if !bad.is_empty() && !unfinished {
            text.push(char::REPLACEMENT_CHARACTER);
            done += bad.len();
        }
    }
    pending.drain(..done);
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
    /// The board the running build is for.
    build_fqbn: String,
    /// The newest sketch flashed while another was still compiling.
    queued: Option<(PathBuf, McuDef)>,
    panel: Panel,
    scope_at: Instant,
    serial: String,
    /// What the view shows of it.
    serial_shown: Arc<String>,
    serial_pending: Vec<u8>,
    serial_total: u64,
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
        max_fps: 30,
        status: None,
        building: false,
        build_fqbn: String::new(),
        queued: None,
        panel: Panel::default(),
        scope_at: Instant::now(),
        serial: String::new(),
        serial_shown: Arc::default(),
        serial_pending: Vec::new(),
        serial_total: 0,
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
        let was_running = l.sim.running;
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
        if l.sim.running != was_running {
            // simulated time starts now, not when the last command came in
            last = now;
            (frames, fps, fps_at) = (0, 0.0, now);
        }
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
            l.refresh_scope();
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
            Cmd::Open(p) => {
                self.sim.open(p);
                self.status = None;
                // a sketch still compiling belongs to the old project
                self.queued = None;
                self.build_fqbn.clear();
                self.clear_output();
            }
            Cmd::AddDef(d) => self.sim.add_def(d),
            Cmd::Run => {
                if self.sim.has_firmware() || !self.sim.project.parts.is_empty() {
                    self.sim.running = true;
                }
            }
            Cmd::Pause => self.sim.running = false,
            Cmd::Reset => {
                self.sim.reset();
                self.clear_output();
            }
            Cmd::Speed(s) => self.sim.speed = s.clamp(0.01, 1.0),
            Cmd::Step(dt) => {
                // `advance` covers at most 0.25 s a call; sample after each chunk
                let was = self.sim.running;
                self.sim.running = true;
                let end = self.sim.time + dt.clamp(0.0, 600.0);
                while self.sim.running && self.sim.time < end - 1e-9 {
                    self.sim.advance(end - self.sim.time);
                    self.sample();
                }
                // a fault on the way has stopped the simulation
                self.sim.running &= was;
            }
            Cmd::Press(u, d) => self.sim.press(u, d),
            Cmd::SerialIn(b) => self.sim.serial_input(&b),
            Cmd::SetBaud(b) => self.sim.baud = b,
            Cmd::Active(u) => self.sim.set_active(u),
            Cmd::MaxFps(f) => self.max_fps = f.clamp(10, 120),
            Cmd::Flash { format, path, fqbn } => self.flash(format, &path, &fqbn),
            Cmd::FlashImage { image, fqbn } => {
                self.select_board(&fqbn);
                match self.sim.load(Firmware::Image(image)) {
                    Ok(m) => self.flashed(true, m),
                    Err(e) => self.flashed(false, e),
                }
            }
            Cmd::Load(fw) => {
                if let Err(e) = self.sim.load(fw) {
                    self.flashed(false, e);
                }
                self.sim.running = false;
            }
            Cmd::Scope(set) => {
                self.panel.apply(set);
                self.panel.refresh();
            }
            Cmd::ScopeClear => self.panel.clear(),
            Cmd::Built(r) => {
                self.building = false;
                if let Some((sketch, mcu)) = self.queued.take() {
                    self.start_build(sketch, mcu);
                    return;
                }
                let fits = self
                    .sim
                    .active_board()
                    .and_then(|(_, d)| d.mcu.as_ref())
                    .is_some_and(|m| m.fqbn == self.build_fqbn);
                match r.and_then(|(exe, _)| {
                    if !fits {
                        return Err(
                            "the board changed while the sketch compiled; flash it again".into(),
                        );
                    }
                    self.sim.load(Firmware::Native(exe))
                }) {
                    Ok(m) => self.flashed(true, m),
                    Err(e) => self.flashed(false, e),
                }
            }
            Cmd::Shutdown => {}
        }
    }

    fn clear_output(&mut self) {
        self.panel.clear();
        self.serial.clear();
        self.serial_pending.clear();
    }

    /// Make a placed board with this FQBN the active one, if there is one.
    fn select_board(&mut self, fqbn: &str) {
        if !fqbn.is_empty()
            && self
                .sim
                .active_board()
                .and_then(|(_, d)| d.mcu.as_ref())
                .is_none_or(|m| !same_board(&m.fqbn, fqbn))
        {
            let uid = self.sim.project.parts.iter().find_map(|p| {
                let d = self.sim.def(&p.part)?;
                same_board(&d.mcu.as_ref()?.fqbn, fqbn).then_some(p.uid)
            });
            if let Some(uid) = uid {
                self.sim.set_active(uid);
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

    /// Compile in the background. One build at a time: they share a folder,
    /// and only the newest sketch matters.
    fn start_build(&mut self, sketch: PathBuf, mcu: McuDef) {
        if self.building {
            self.queued = Some((sketch, mcu));
            return;
        }
        self.build_fqbn = mcu.fqbn.clone();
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
        for s in self.sim.take_probes() {
            self.panel.scope.push(&s);
            if !s.edge {
                let _ = self.events.send(Event::Probe {
                    t_ms: s.t * 1000.0,
                    channels: s.volts,
                });
            }
        }
        let out = self.sim.take_serial();
        if !out.is_empty() {
            self.serial_total += out.len() as u64;
            push_utf8(&mut self.serial, &mut self.serial_pending, &out);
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

    fn refresh_scope(&mut self) {
        if !self.sim.running || self.scope_at.elapsed() >= SCOPE_REFRESH {
            self.scope_at = Instant::now();
            self.panel.refresh();
        }
        if *self.serial_shown != self.serial {
            self.serial_shown = Arc::new(self.serial.clone());
        }
    }

    fn emit_link(&mut self, fps: f32) {
        let board = board_info(&self.sim);
        if board != self.board {
            self.board = board.clone();
            let _ = self.events.send(Event::Board(board));
        }
        let faults: Vec<String> = self.sim.faults.iter().map(|f| f.to_string()).collect();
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
        v.netlist = self.sim.netlist.clone();
        v.pin_amps = self.sim.pin_amps.clone();
        v.faults = self.sim.faults.clone();
        v.serial = self.serial_shown.clone();
        v.serial_total = self.serial_total;
        v.scope = self.panel.shown.clone();
        v.probes = std::array::from_fn(|c| self.panel.scope.latest_of(c));
        v.scope_set = self.panel.set;
        v.scope_waiting = self.panel.waiting;
        v.board = self.board.clone();
        v.board_uid = self.sim.active_board().map(|(p, _)| p.uid);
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
    fn serial_text_survives_split_characters() {
        let (mut text, mut pending) = (String::new(), Vec::new());
        let bytes = "21 °C · ✓".as_bytes();
        for b in bytes.chunks(1) {
            push_utf8(&mut text, &mut pending, b);
        }
        assert_eq!((text.as_str(), pending.len()), ("21 °C · ✓", 0));
        text.clear();
        push_utf8(&mut text, &mut pending, b"a\xFFb\xC2");
        assert_eq!(
            (text.as_str(), pending.as_slice()),
            ("a\u{FFFD}b", &b"\xC2"[..])
        );
        push_utf8(&mut text, &mut pending, b"c");
        assert_eq!(text, "a\u{FFFD}b\u{FFFD}c");
    }

    #[test]
    fn board_options_do_not_make_another_board() {
        assert!(same_board(
            "arduino:avr:nano:cpu=atmega328old",
            "arduino:avr:nano"
        ));
        assert!(!same_board("arduino:avr:nano", "arduino:avr:uno"));
    }

    /// Wait until the view satisfies `f`.
    fn wait_view(r: &Runner, what: &str, f: impl Fn(&View) -> bool) -> View {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let v = r.view.lock().unwrap().clone();
            if f(&v) {
                return v;
            }
            assert!(Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn uno_project() -> Project {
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
            ..Default::default()
        });
        p
    }

    #[test]
    fn stepping_into_a_fault_stops_instead_of_hanging() {
        let dir = tempfile::tempdir().unwrap();
        let (etx, _erx) = mpsc::channel();
        let r = Runner::spawn(catalog(), dir.path().into(), etx, Box::new(|| {}));
        r.send(Cmd::SetProject(uno_project()));
        r.send(Cmd::FlashImage {
            // an opcode the ATmega328P does not have
            image: vec![0x01, 0x00],
            fqbn: String::new(),
        });
        r.send(Cmd::Pause);
        r.send(Cmd::Step(1.0));
        let v = wait_view(&r, "the fault", |v| !v.faults.is_empty());
        assert!(!v.running, "{:?}", v.faults);
    }

    #[test]
    fn running_after_a_long_pause_starts_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let (etx, _erx) = mpsc::channel();
        // Read each frame on the simulation thread. Polling from here can miss
        // the first one on a busy computer.
        let view = Arc::new(std::sync::OnceLock::<Arc<Mutex<View>>>::new());
        let first = Arc::new(Mutex::new(None));
        let (seen, time) = (view.clone(), first.clone());
        let notify = move || {
            if let Some(v) = seen.get().map(|v| v.lock().unwrap())
                && v.running
            {
                time.lock().unwrap().get_or_insert(v.time);
            }
        };
        let r = Runner::spawn(catalog(), dir.path().into(), etx, Box::new(notify));
        assert!(view.set(r.view.clone()).is_ok());
        r.send(Cmd::SetProject(uno_project()));
        r.send(Cmd::Speed(0.01));
        wait_view(&r, "the project", |v| v.generation > 0);
        std::thread::sleep(Duration::from_millis(300));
        r.send(Cmd::Run);
        wait_view(&r, "simulated time", |v| v.time > 0.0);
        assert_eq!(*first.lock().unwrap(), Some(0.0), "the pause was simulated");
    }

    #[test]
    fn opening_another_project_unloads_the_firmware() {
        let dir = tempfile::tempdir().unwrap();
        let (etx, _erx) = mpsc::channel();
        let r = Runner::spawn(catalog(), dir.path().into(), etx, Box::new(|| {}));
        r.send(Cmd::SetProject(uno_project()));
        r.send(Cmd::FlashImage {
            image: load::parse_hex(include_str!("../testdata/blink-serial.hex")).unwrap(),
            fqbn: String::new(),
        });
        wait_view(&r, "serial output", |v| v.serial.contains("ready"));
        // the same board in another project does not inherit the program
        r.send(Cmd::Open(uno_project()));
        let v = wait_view(&r, "the new project", |v| !v.running);
        assert_eq!((v.serial.as_str(), v.time), ("", 0.0));
        assert!(v.status.is_none());
        r.send(Cmd::Run);
        r.send(Cmd::Step(0.3));
        let v = wait_view(&r, "a step", |v| v.time >= 0.3);
        assert_eq!(v.serial.as_str(), "");
    }

    #[test]
    fn runner_flashes_hex_and_streams_serial() {
        let dir = tempfile::tempdir().unwrap();
        let hex = dir.path().join("blink.hex");
        std::fs::write(&hex, include_str!("../testdata/blink-serial.hex")).unwrap();
        let (etx, erx) = mpsc::channel();
        let r = Runner::spawn(catalog(), dir.path().join("build"), etx, Box::new(|| {}));
        r.send(Cmd::SetProject(uno_project()));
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
