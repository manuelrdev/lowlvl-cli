// SPDX-License-Identifier: Apache-2.0
//! The simulation: one MCU (ATmega328P core or virtual-HAL program), the
//! MNA circuit and every device model, advanced together in small slices.
//!
//! Each slice runs the MCU, replays its pin edges into the devices (servo
//! pulse widths, WS2812 bits, HD44780 strobes, stepper coils, ultrasonic
//! triggers), re-solves the circuit only when something changed, and feeds
//! node voltages back into the MCU's inputs and ADC.

use crate::avr::{self, Atmega328p, PinDrive};
use crate::circuit::{self, Circuit, Element, Node, Solution};
use crate::demo::Demo;
use crate::devices::{self, Hd44780, PulseMeter, Ssd1306, Stepper, Ws2812};
use crate::hal::{self, HalMsg, HalProcess};
use crate::part::{Kind, McuDef, PartDef};
use crate::project::{NetId, Netlist, PinRef, Placed, Project, prop, prop_f32};
use crate::scope::Sample;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// Slice length while devices need fine timing (ultrasonic echo, HAL replies).
const SLICE: f64 = 100e-6;
/// GPIO output resistance (ATmega328P datasheet: ~25 Ω at 5 V).
const PIN_OHMS: f64 = 25.0;
const PULLUP_OHMS: f64 = 35_000.0;
pub const LED_MAX_AMPS: f64 = 0.030;
const PIN_MAX_AMPS: f64 = 0.040;
/// Simulated seconds after which a sketch's `setup` should have set its pins.
const SET_UP: f64 = 0.05;

/// What the user sees on a part right now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartState {
    /// LED / RGB channel brightness 0..=1.
    pub glow: [f32; 3],
    pub burnt: bool,
    pub hot: bool,
    /// Servo/stepper/motor shaft angle in degrees.
    pub angle: f32,
    pub rpm: f32,
    pub hz: Option<f32>,
    pub lcd: Option<[String; 2]>,
    pub pixels: Vec<[u8; 3]>,
    /// SSD1306 frame (1024 bytes, page-major) when the display is on.
    pub oled: Option<Vec<u8>>,
    pub pressed: bool,
    /// Current through a two-terminal part, amps.
    pub amps: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fault {
    pub uid: Option<u32>,
    /// What is wrong, with the measured value: `Burnt LED (82 mA > 30 mA max)`.
    pub message: String,
    /// What to change in the circuit or the sketch.
    pub fix: String,
    pub severe: bool,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} — {}", self.message, self.fix)
    }
}

/// The series resistor that keeps an LED safe on a supply of `volts`.
fn led_resistor(volts: f64) -> String {
    if volts <= 5.5 {
        return "a 220 Ω–330 Ω resistor".into();
    }
    // about 15 mA through a red LED, rounded up to a common value
    let want = (volts - 1.8) / 0.015;
    let common = [470.0, 680.0, 1000.0, 1500.0, 2200.0, 3300.0, 4700.0];
    let ohms = common.into_iter().find(|r| *r >= want).unwrap_or(4700.0);
    if ohms < 1000.0 {
        format!("a {ohms:.0} Ω resistor")
    } else {
        format!("a {} kΩ resistor", ohms / 1000.0)
    }
}

/// Firmware the active board can run.
#[derive(Debug, Clone)]
pub enum Firmware {
    /// A flash image for the ATmega328P core.
    Image(Vec<u8>),
    /// A built virtual-HAL executable.
    Native(PathBuf),
    /// A built-in program for a virtual-HAL board.
    Demo(Demo),
}

struct HalRun {
    proc: HalProcess,
    drives: HashMap<u8, PinDrive>,
    servo_us: HashMap<u8, u32>,
    /// Playing tones: frequency and when each one ends.
    tone: HashMap<u8, (u32, f64)>,
    pixels: HashMap<u8, Vec<[u8; 3]>>,
    waiting: Option<(f64, char)>,
    sync_until: Option<f64>,
    attach: HashMap<u8, u8>,
    epoch: f64,
    firmware: Firmware,
}

enum Engine {
    Idle,
    Avr { cpu: Box<Atmega328p>, epoch: f64 },
    Hal(Box<HalRun>),
}

/// Per-device runtime state that is not visible directly.
#[derive(Default)]
struct DeviceRt {
    meter: PulseMeter,
    stepper: Stepper,
    lcd: Hd44780,
    ws: Option<Ws2812>,
    echo: bool,
    trig_rise: Option<f64>,
    motor_angle: f32,
    /// Last known level of each MCU pin this device listens to.
    levels: HashMap<u8, bool>,
}

pub struct Sim {
    pub project: Project,
    defs: HashMap<String, Arc<PartDef>>,
    pub netlist: Arc<Netlist>,
    pub time: f64,
    pub running: bool,
    pub speed: f32,
    pub active: Option<u32>,
    engine: Engine,
    pub states: HashMap<u32, PartState>,
    /// Everything wrong right now: runtime faults first, then the circuit's.
    pub faults: Vec<Fault>,
    runtime_faults: Vec<Fault>,
    circuit_faults: Vec<Fault>,
    hal_i2c: Vec<Box<dyn avr::I2cDevice>>,
    /// What each device on the I2C bus was built from, in bus order.
    i2c_specs: Vec<I2cSpec>,
    pub net_volts: Vec<f32>,
    pub pin_amps: HashMap<PinRef, f32>,
    pub serial_out: Vec<u8>,
    pub serial_log: Vec<u8>,
    pub pressed: HashSet<u32>,
    pub baud: u32,
    circuit: Circuit,
    dirty: bool,
    devices: HashMap<u32, DeviceRt>,
    /// Arduino pin number of every MCU pin's net.
    pin_net: HashMap<u8, NetId>,
    /// Board pins wired to a button or switch: number, name and net.
    contacts: Vec<(u8, String, NetId)>,
    /// The sketch has had time for its `pinMode` calls.
    set_up: bool,
    ground: Option<NetId>,
    node_of: HashMap<NetId, usize>,
    /// Element index → (uid, first pin, second pin).
    element_pins: Vec<circuit::Key>,
    scheduled: Vec<(f64, u32, bool)>,
    burnt: HashSet<u32>,
    last_inputs: HashMap<u8, bool>,
    pub log: Vec<String>,
    /// Scope readings since the last [`take_probes`](Self::take_probes).
    probe_buf: Vec<Sample>,
    /// Channel, net and driving pin of every connected probe.
    probes: Vec<ProbeAt>,
    /// Up to when the probes were read.
    probe_t: f64,
    /// Parts that listen to pin edges.
    listeners: Arc<Vec<(u32, Kind, Placed)>>,
    has_drivers: bool,
    /// Every output edge `(time, pin, level)` of an AVR board, when recording
    /// was switched on by setting this to `Some`.
    pub edge_log: Option<Vec<(f64, u8, bool)>>,
}

/// An I2C device as wired and configured in the project.
#[derive(Debug, Clone, PartialEq)]
struct I2cSpec {
    uid: u32,
    kind: Kind,
    addr: u8,
    /// Its readings (temperature, acceleration, distance, …).
    values: [f32; 6],
}

impl I2cSpec {
    fn build(&self) -> Box<dyn avr::I2cDevice> {
        let v = self.values;
        match self.kind {
            Kind::Oled => Box::new(Ssd1306::new(self.addr)),
            Kind::Imu => Box::new(devices::Mpu6050::new(
                self.addr,
                [v[0], v[1], v[2]],
                [v[3], v[4], v[5]],
                25.0,
            )),
            Kind::Bme280 => Box::new(devices::bme280(self.addr, v[0], v[1], v[2])),
            _ => Box::new(devices::QwiicSonar::new(self.addr, v[0])),
        }
    }
}

/// A connected scope probe.
struct ProbeAt {
    ch: usize,
    net: NetId,
    /// The MCU pin on that net.
    pin: Option<u8>,
    last: Option<f32>,
    /// The net's voltage when the pin was last low and high.
    rails: [f32; 2],
}

fn arduino_pin(name: &str, mcu: &McuDef) -> Option<u8> {
    if let Some(n) = name.strip_prefix('D') {
        return n.parse().ok();
    }
    if let Some(n) = name.strip_prefix('A') {
        return n.parse::<u8>().ok().map(|k| mcu.a0 + k);
    }
    None
}

impl Sim {
    pub fn new(defs: Vec<PartDef>) -> Self {
        Self {
            project: Project::default(),
            defs: defs
                .into_iter()
                .map(|d| (d.id.clone(), Arc::new(d)))
                .collect(),
            netlist: Arc::default(),
            time: 0.0,
            running: false,
            speed: 1.0,
            active: None,
            engine: Engine::Idle,
            states: HashMap::new(),
            faults: Vec::new(),
            runtime_faults: Vec::new(),
            circuit_faults: Vec::new(),
            hal_i2c: Vec::new(),
            i2c_specs: Vec::new(),
            net_volts: Vec::new(),
            pin_amps: HashMap::new(),
            serial_out: Vec::new(),
            serial_log: Vec::new(),
            pressed: HashSet::new(),
            baud: 115_200,
            circuit: Circuit::default(),
            dirty: true,
            devices: HashMap::new(),
            pin_net: HashMap::new(),
            contacts: Vec::new(),
            set_up: false,
            ground: None,
            node_of: HashMap::new(),
            element_pins: Vec::new(),
            scheduled: Vec::new(),
            burnt: HashSet::new(),
            last_inputs: HashMap::new(),
            log: Vec::new(),
            probe_buf: Vec::new(),
            probes: Vec::new(),
            probe_t: 0.0,
            listeners: Arc::default(),
            edge_log: None,
            has_drivers: false,
        }
    }

    pub fn def(&self, id: &str) -> Option<&PartDef> {
        self.defs.get(id).map(|d| &**d)
    }

    pub fn add_def(&mut self, d: PartDef) {
        self.defs.insert(d.id.clone(), Arc::new(d));
    }

    /// The board firmware runs on: the chosen one, else the first MCU.
    pub fn active_board(&self) -> Option<(&Placed, &PartDef)> {
        let mcu = |p: &&Placed| self.defs.get(&p.part).is_some_and(|d| d.mcu.is_some());
        let placed = self
            .active
            .and_then(|u| self.project.part(u))
            .filter(|p| mcu(p))
            .or_else(|| self.project.parts.iter().find(mcu))?;
        Some((placed, self.defs.get(&placed.part)?))
    }

    /// Simulate another board of the circuit. The firmware belonged to the old
    /// one, so it is unloaded.
    pub fn set_active(&mut self, uid: u32) {
        let mcu = self
            .project
            .part(uid)
            .and_then(|p| self.defs.get(&p.part))
            .is_some_and(|d| d.mcu.is_some());
        if !mcu || self.active_board().is_some_and(|(p, _)| p.uid == uid) {
            return;
        }
        self.engine = Engine::Idle;
        self.i2c_specs.clear();
        self.hal_i2c.clear();
        self.active = Some(uid);
        self.set_project(self.project.clone());
    }

    /// Replace the circuit (after an edit). Keeps firmware and time.
    pub fn set_project(&mut self, project: Project) {
        for d in &project.embedded {
            self.defs
                .entry(d.id.clone())
                .or_insert_with(|| Arc::new(d.clone()));
        }
        let board_before = self.active_board().map(|(p, _)| p.uid);
        self.project = project;
        let defs = &self.defs;
        self.netlist = Arc::new(Netlist::build(&self.project, &|id| defs.get(id).cloned()));
        let alive: HashSet<u32> = self.project.parts.iter().map(|p| p.uid).collect();
        self.devices.retain(|u, _| alive.contains(u));
        self.states.retain(|u, _| alive.contains(u));
        self.burnt.retain(|u| alive.contains(u));
        self.pressed.retain(|u| alive.contains(u));
        // remember which board it is: raising a part reorders the list
        self.active = self.active_board().map(|(p, _)| p.uid);
        if self.active != board_before {
            self.engine = Engine::Idle;
            self.i2c_specs.clear();
            self.hal_i2c.clear();
        }
        self.has_drivers = self.has_kind(&[Kind::MotorDriver]);
        self.index_board();
        self.index_listeners();
        self.index_probes();
        self.attach_i2c();
        self.dirty = true;
        self.solve();
    }

    fn has_kind(&self, kinds: &[Kind]) -> bool {
        self.project.parts.iter().any(|p| {
            self.defs
                .get(&p.part)
                .is_some_and(|d| kinds.contains(&d.kind))
        })
    }

    fn index_listeners(&mut self) {
        let listens = |k: Kind| {
            matches!(
                k,
                Kind::Servo
                    | Kind::Buzzer
                    | Kind::NeoPixel
                    | Kind::Ultrasonic
                    | Kind::Lcd1602
                    | Kind::Stepper
            )
        };
        self.listeners = Arc::new(
            self.project
                .parts
                .iter()
                .filter_map(|p| Some((p.uid, self.defs.get(&p.part)?.kind, p.clone())))
                .filter(|(_, k, _)| listens(*k))
                .collect(),
        );
    }

    fn index_probes(&mut self) {
        self.probes = self
            .project
            .parts
            .iter()
            .filter_map(|p| {
                let def = self.defs.get(&p.part)?;
                if def.kind != Kind::Probe {
                    return None;
                }
                let net = self.netlist.net(p.uid, "tip")?;
                // a probe that touches nothing has no trace
                (self.netlist.nets.get(net)?.len() >= 2).then(|| ProbeAt {
                    ch: (prop_f32(p, def, "channel", 1.0) as usize).clamp(1, 4) - 1,
                    net,
                    pin: self.pin_on_net(Some(net)),
                    last: None,
                    rails: [0.0, self.board_vcc() as f32],
                })
            })
            .collect();
        self.probe_t = self.time;
    }

    fn index_board(&mut self) {
        self.pin_net.clear();
        self.contacts.clear();
        let Some((placed, def)) = self.active_board() else {
            return;
        };
        let (uid, mcu) = (placed.uid, def.mcu.clone());
        let pins: Vec<String> = def.pins.iter().map(|p| p.id.clone()).collect();
        let Some(mcu) = mcu else { return };
        for id in pins {
            if let (Some(n), Some(net)) = (arduino_pin(&id, &mcu), self.netlist.net(uid, &id)) {
                self.pin_net.insert(n, net);
                let contact = self.netlist.nets[net].iter().any(|r| {
                    self.project
                        .part(r.uid)
                        .and_then(|p| self.defs.get(&p.part))
                        .is_some_and(|d| matches!(d.kind, Kind::Button | Kind::Switch))
                });
                if contact {
                    self.contacts.push((n, id, net));
                }
            }
        }
    }

    /// Start over with another project: no firmware, nothing running.
    pub fn open(&mut self, p: Project) {
        self.engine = Engine::Idle;
        self.i2c_specs.clear();
        self.hal_i2c.clear();
        self.running = false;
        self.active = None;
        self.pressed.clear();
        self.states.clear();
        self.devices.clear();
        self.set_project(p);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.time = 0.0;
        self.set_up = false;
        self.probe_t = 0.0;
        self.probes.iter_mut().for_each(|p| p.last = None);
        self.probe_buf.clear();
        self.burnt.clear();
        self.runtime_faults.clear();
        self.scheduled.clear();
        self.serial_log.clear();
        for rt in self.devices.values_mut() {
            *rt = DeviceRt::default();
        }
        self.states.clear();
        self.last_inputs.clear();
        self.circuit.discharge();
        match &mut self.engine {
            Engine::Avr { cpu, epoch } => {
                cpu.reset();
                *epoch = 0.0;
                self.power_cycle_i2c();
            }
            Engine::Hal(run) => {
                let firmware = run.firmware.clone();
                let was = self.running;
                self.engine = Engine::Idle;
                if let Err(e) = self.load(firmware) {
                    self.runtime_fault(e);
                }
                // a reset restarts the program, not a paused simulation
                self.running = was;
            }
            Engine::Idle => {}
        }
        self.dirty = true;
        self.solve();
    }

    /// Load firmware onto the active board and reset it.
    pub fn load(&mut self, fw: Firmware) -> Result<String, String> {
        let (name, mcu) = match self.active_board() {
            Some((_, d)) => (d.title.clone(), d.mcu.clone().ok_or("not a board")?),
            None => return Err("place a microcontroller board first".into()),
        };
        match &fw {
            Firmware::Image(img) => {
                if mcu.engine != "avr8" {
                    return Err(format!(
                        "{name} runs sketches through the virtual HAL; send the sketch folder instead of a .hex"
                    ));
                }
                let mut cpu = Box::new(Atmega328p::new());
                cpu.vcc = mcu.voltage;
                cpu.aref = mcu.voltage;
                cpu.load(img)?;
                let bytes = img.len();
                self.engine = Engine::Avr {
                    cpu,
                    epoch: self.time,
                };
                self.after_load();
                Ok(format!(
                    "{name}: flashed {bytes} bytes, running on the ATmega328P core"
                ))
            }
            Firmware::Native(_) | Firmware::Demo(_) => {
                let proc = match &fw {
                    Firmware::Demo(d) => HalProcess::demo(*d, mcu.a0)?,
                    Firmware::Native(exe) => HalProcess::spawn(exe)?,
                    Firmware::Image(_) => return Err("not a virtual-HAL program".into()),
                };
                let what = match &fw {
                    Firmware::Demo(d) => format!("the built-in {} program", d.name()),
                    _ => "the sketch".into(),
                };
                self.engine = Engine::Hal(Box::new(HalRun {
                    proc,
                    drives: HashMap::new(),
                    servo_us: HashMap::new(),
                    tone: HashMap::new(),
                    pixels: HashMap::new(),
                    waiting: None,
                    sync_until: None,
                    attach: HashMap::new(),
                    epoch: self.time,
                    firmware: fw,
                }));
                self.after_load();
                Ok(format!("{name}: running {what} through the virtual HAL"))
            }
        }
    }

    fn after_load(&mut self) {
        self.set_up = false;
        self.runtime_faults.clear();
        self.log.clear();
        self.burnt.clear();
        self.scheduled.clear();
        for rt in self.devices.values_mut() {
            *rt = DeviceRt::default();
        }
        self.last_inputs.clear();
        self.running = true;
        self.dirty = true;
        self.power_cycle_i2c();
        self.solve();
    }

    /// The ATmega328P running on the active board.
    pub fn avr(&self) -> Option<&Atmega328p> {
        match &self.engine {
            Engine::Avr { cpu, .. } => Some(cpu),
            _ => None,
        }
    }

    pub fn avr_mut(&mut self) -> Option<&mut Atmega328p> {
        match &mut self.engine {
            Engine::Avr { cpu, .. } => Some(cpu),
            _ => None,
        }
    }

    pub fn has_firmware(&self) -> bool {
        !matches!(self.engine, Engine::Idle)
    }

    pub fn engine_name(&self) -> &'static str {
        match self.engine {
            Engine::Idle => "idle",
            Engine::Avr { .. } => "avr8",
            Engine::Hal(_) => "native-hal",
        }
    }

    /// Bytes typed into the simulated board's serial port.
    pub fn serial_input(&mut self, bytes: &[u8]) {
        match &mut self.engine {
            Engine::Avr { cpu, .. } => cpu.send_serial(bytes),
            Engine::Hal(run) => {
                // the shim reads lines of up to 8 KiB
                for chunk in bytes.chunks(1024) {
                    run.proc.reply(&format!("s {}", hal::hex(chunk)));
                }
            }
            Engine::Idle => {}
        }
    }

    pub fn press(&mut self, uid: u32, down: bool) {
        let changed = if down {
            self.pressed.insert(uid)
        } else {
            self.pressed.remove(&uid)
        };
        if changed {
            self.dirty = true;
            self.solve();
        }
    }

    // ---------------------------------------------------------------- time

    /// Advance simulated time by `dt` seconds.
    pub fn advance(&mut self, dt: f64) {
        if !self.running || dt <= 0.0 {
            return;
        }
        let end = self.time + dt.min(0.25);
        let reactive = self.circuit.has_reactive();
        let fine = self.has_kind(&[Kind::Ultrasonic, Kind::Capacitor])
            || matches!(self.engine, Engine::Hal(_));
        // a fault stops the program: time stops with it
        while self.running && self.time < end - 1e-12 {
            let mut slice = (end - self.time).min(if fine || !self.scheduled.is_empty() {
                SLICE
            } else {
                1e-3
            });
            if let Some(&(t, _, _)) = self.scheduled.first()
                && t > self.time
            {
                slice = slice.min(t - self.time);
            }
            let slice = slice.max(1e-7);
            let edges = self.run_engine(slice);
            self.time += slice;
            self.fire_scheduled();
            let sharp = self.dirty;
            if !self.set_up && self.time >= SET_UP {
                self.set_up = true;
                self.dirty |= !self.contacts.is_empty();
            }
            if reactive {
                self.dirty = true;
            }
            if self.dirty {
                self.solve_step(if reactive { Some(slice) } else { None });
            }
            self.read_probes(self.time, &edges, sharp);
        }
        self.update_visuals(dt);
    }

    fn fire_scheduled(&mut self) {
        while let Some(&(t, uid, level)) = self.scheduled.first() {
            if t > self.time + 1e-12 {
                break;
            }
            self.scheduled.remove(0);
            if let Some(rt) = self.devices.get_mut(&uid) {
                rt.echo = level;
                self.dirty = true;
            }
        }
    }

    fn schedule(&mut self, t: f64, uid: u32, level: bool) {
        let i = self.scheduled.partition_point(|e| e.0 <= t);
        self.scheduled.insert(i, (t, uid, level));
    }

    /// Returns the edges the probes have not been shown yet.
    fn run_engine(&mut self, slice: f64) -> Vec<(f64, u8, bool)> {
        let mut edges = Vec::new();
        match self.engine {
            Engine::Idle => {}
            // stopping at every point where the firmware is about to sample
            // a pin whose circuit it has just changed
            Engine::Avr { .. } => while !self.run_avr(slice, &mut edges) {},
            Engine::Hal(_) => {
                self.run_hal(slice, &mut edges);
                self.device_edges(&edges);
            }
        }
        edges
    }

    /// Run the AVR core to the end of the slice; `false` if it stopped for
    /// a new solution of the circuit and has to go on.
    fn run_avr(&mut self, slice: f64, seen: &mut Vec<(f64, u8, bool)>) -> bool {
        let probing = !self.probes.is_empty();
        let Engine::Avr { cpu, epoch } = &mut self.engine else {
            return true;
        };
        let ep = *epoch;
        let target = ((self.time + slice - ep) * avr::CLOCK_HZ as f64) as u64;
        // solve at every edge for the scope, but at most every 20 µs
        cpu.stop_from = if probing {
            let last = ((self.probe_t - ep).max(0.0) * avr::CLOCK_HZ as f64) as u64;
            last + avr::CLOCK_HZ / 50_000
        } else {
            u64::MAX
        };
        let done = cpu.run_until(target);
        let now = ep + cpu.cycles.min(target) as f64 / avr::CLOCK_HZ as f64;
        let edges: Vec<(f64, u8, bool)> = cpu
            .take_edges()
            .into_iter()
            .map(|(c, p, l)| (ep + c as f64 / avr::CLOCK_HZ as f64, p, l))
            .collect();
        self.dirty |= cpu.take_drive_changed();
        let out = cpu.take_serial();
        let fault = cpu.fault.take();
        self.serial_out.extend_from_slice(&out);
        self.serial_log.extend_from_slice(&out);
        if let Some(f) = fault {
            self.runtime_fault(f);
            self.running = false;
        }
        self.device_edges(&edges);
        if let Some(log) = &mut self.edge_log
            && log.len() < 1 << 20
        {
            log.extend_from_slice(&edges);
        }
        if probing {
            seen.extend_from_slice(&edges);
        }
        if !done {
            self.solve_step(None);
            self.read_probes(now, seen, true);
            seen.clear();
        }
        done
    }

    /// Voltages for a read in the middle of a slice: solve first if the
    /// program has just changed what it drives.
    fn settle(&mut self) {
        if self.dirty {
            self.solve_step(None);
        }
    }

    fn hal(&mut self) -> Option<&mut HalRun> {
        match &mut self.engine {
            Engine::Hal(run) => Some(run),
            _ => None,
        }
    }

    fn hal_reply(&mut self, line: &str) {
        if let Some(run) = self.hal() {
            run.proc.reply(line);
        }
    }

    fn run_hal(&mut self, slice: f64, edges: &mut Vec<(f64, u8, bool)>) {
        let now = self.time + slice;
        let Some(run) = self.hal() else { return };
        let us = ((now - run.epoch).max(0.0) * 1e6) as u64;
        if let Some((wake, kind)) = run.waiting
            && now >= wake
        {
            run.waiting = None;
            run.proc.reply(&format!("{kind} {us}"));
        }
        if run.sync_until.is_some_and(|until| now >= until) {
            run.sync_until = None;
            run.proc.reply(&format!("y {us}"));
        }
        // a bounded number of messages per slice keeps the UI responsive
        for _ in 0..4096 {
            let Some(run) = self.hal() else { return };
            if run.waiting.is_some() || run.sync_until.is_some() {
                break;
            }
            let Ok(msg) = run.proc.rx.try_recv() else {
                break;
            };
            if !self.hal_message(msg, now, us, edges) {
                break;
            }
        }
    }

    /// Handle one message from the HAL program; `false` once it has exited.
    fn hal_message(
        &mut self,
        msg: HalMsg,
        now: f64,
        us: u64,
        edges: &mut Vec<(f64, u8, bool)>,
    ) -> bool {
        match msg {
            HalMsg::Hello => self.hal_reply(&format!("h {us}")),
            HalMsg::Mode { pin, mode } => {
                let d = match mode {
                    1 => PinDrive::Output(false),
                    2 => PinDrive::Input { pullup: true },
                    _ => PinDrive::Input { pullup: false },
                };
                if let Some(run) = self.hal() {
                    run.drives.insert(pin, d);
                }
                self.dirty = true;
            }
            HalMsg::Write { pin, high, .. } => {
                if let Some(run) = self.hal() {
                    run.drives.insert(pin, PinDrive::Output(high));
                }
                edges.push((now, pin, high));
                self.dirty = true;
            }
            HalMsg::Pwm { pin, duty, .. } => {
                let d = match duty {
                    0 => PinDrive::Output(false),
                    255 => PinDrive::Output(true),
                    d => PinDrive::Pwm {
                        duty: d as f32 / 255.0,
                        hz: 1000.0,
                    },
                };
                if let Some(run) = self.hal() {
                    run.drives.insert(pin, d);
                }
                self.dirty = true;
            }
            HalMsg::Serial(b) => {
                self.serial_out.extend_from_slice(&b);
                self.serial_log.extend_from_slice(&b);
            }
            HalMsg::Baud(b) => self.baud = b,
            HalMsg::Servo { pin, us } => {
                if let Some(run) = self.hal() {
                    run.servo_us.insert(pin, us);
                }
            }
            HalMsg::Tone { pin, hz, ms } => {
                let end = if ms > 0 {
                    now + ms as f64 * 1e-3
                } else {
                    f64::INFINITY
                };
                if let Some(run) = self.hal() {
                    run.tone.insert(pin, (hz, end));
                }
            }
            HalMsg::Pixels { pin, rgb } => {
                if let Some(run) = self.hal() {
                    run.pixels.insert(pin, rgb);
                }
            }
            HalMsg::Spi(_) => {}
            HalMsg::Attach { pin, mode } => {
                if let Some(run) = self.hal() {
                    if mode == 0 {
                        run.attach.remove(&pin);
                    } else {
                        run.attach.insert(pin, mode);
                    }
                }
            }
            HalMsg::ReadDigital(pin) => {
                self.settle();
                let level = self.input_level(pin);
                self.hal_reply(&format!("r {}", level as u8));
            }
            HalMsg::ReadAnalog(pin) => {
                self.settle();
                let raw =
                    ((self.pin_volts(pin) / self.board_vcc()).clamp(0.0, 1.0) * 1023.0).round();
                self.hal_reply(&format!("a {raw}"));
            }
            HalMsg::I2cWrite { addr, data } => {
                let ack = self.i2c_write(addr, &data);
                self.hal_reply(&format!("i {}", ack as u8));
            }
            HalMsg::I2cRead { addr, n } => {
                let h = hal::hex(&self.i2c_read(addr, n));
                self.hal_reply(&format!("i {}", if h.is_empty() { "-" } else { &h }));
            }
            HalMsg::PulseIn {
                pin, timeout_us, ..
            } => {
                let width = self.pulse_width_us(pin) as u64;
                // like pulseIn(): 0 when nothing arrived in time
                let width = if width > timeout_us { 0 } else { width };
                self.hal_reply(&format!("u {width}"));
            }
            HalMsg::Delay(d) => {
                if let Some(run) = self.hal() {
                    run.waiting = Some((now + d as f64 * 1e-6, 'd'));
                }
            }
            HalMsg::Sync(prog_us) => {
                if let Some(run) = self.hal() {
                    if prog_us > us {
                        run.sync_until = Some(run.epoch + prog_us as f64 * 1e-6);
                    } else {
                        run.proc.reply(&format!("y {us}"));
                    }
                }
            }
            HalMsg::Query => {
                self.hal_reply("q");
            }
            HalMsg::Log(text) => {
                if self.log.len() < 64 {
                    self.log.push(text);
                }
            }
            HalMsg::Exited => {
                let detail = self
                    .log
                    .last()
                    .map(|l| format!(": {}", l.trim()))
                    .unwrap_or_default();
                self.runtime_fault(format!("the sketch program exited{detail}"));
                self.running = false;
                return false;
            }
        }
        true
    }

    fn runtime_fault(&mut self, message: String) {
        let f = Fault {
            uid: None,
            message,
            fix: "Correct the sketch and flash it again.".into(),
            severe: true,
        };
        if !self.runtime_faults.contains(&f) {
            self.runtime_faults.push(f);
        }
        self.merge_faults();
    }

    fn merge_faults(&mut self) {
        self.faults = self.runtime_faults.clone();
        for f in &self.circuit_faults {
            if !self.faults.contains(f) {
                self.faults.push(f.clone());
            }
        }
    }

    // --------------------------------------------------------------- pins

    fn board_vcc(&self) -> f64 {
        self.active_board()
            .and_then(|(_, d)| d.mcu.as_ref())
            .map(|m| m.voltage as f64)
            .unwrap_or(5.0)
    }

    fn drive(&self, pin: u8) -> PinDrive {
        match &self.engine {
            Engine::Avr { cpu, .. } => cpu.pin_drive(pin as usize),
            Engine::Hal(run) => run
                .drives
                .get(&pin)
                .copied()
                .unwrap_or(PinDrive::Input { pullup: false }),
            _ => PinDrive::Input { pullup: false },
        }
    }

    fn pin_volts(&self, pin: u8) -> f64 {
        self.pin_net
            .get(&pin)
            .and_then(|n| self.net_volts.get(*n))
            .map(|v| *v as f64)
            .unwrap_or(0.0)
    }

    fn input_level(&self, pin: u8) -> bool {
        match self.drive(pin) {
            PinDrive::Output(l) => l,
            PinDrive::Input { pullup } => {
                if self.pin_net.contains_key(&pin) {
                    self.pin_volts(pin) > self.board_vcc() * 0.5
                } else {
                    pullup
                }
            }
            PinDrive::Pwm { duty, .. } => duty > 0.5,
        }
    }

    /// The MCU pin driving `net`, if any.
    fn pin_on_net(&self, net: Option<NetId>) -> Option<u8> {
        let net = net?;
        self.pin_net
            .iter()
            .find(|(_, n)| **n == net)
            .map(|(p, _)| *p)
    }

    fn net_of(&self, uid: u32, pin: &str) -> Option<NetId> {
        self.netlist.net(uid, pin)
    }

    fn pulse_width_us(&self, pin: u8) -> f64 {
        let net = self.pin_net.get(&pin).copied();
        for p in &self.project.parts {
            let Some(def) = self.defs.get(&p.part) else {
                continue;
            };
            if def.kind == Kind::Ultrasonic && self.net_of(p.uid, "ECHO") == net && net.is_some() {
                return echo_us(p, def);
            }
        }
        0.0
    }

    // ------------------------------------------------------------- devices

    fn device_edges(&mut self, edges: &[(f64, u8, bool)]) {
        if edges.is_empty() {
            return;
        }
        let parts = self.listeners.clone();
        for (uid, kind, placed) in parts.iter() {
            let (uid, kind) = (*uid, *kind);
            let pin_of = |sim: &Sim, name: &str| sim.pin_on_net(sim.net_of(uid, name));
            match kind {
                Kind::Servo | Kind::Buzzer => {
                    let Some(pin) = pin_of(self, if kind == Kind::Servo { "SIG" } else { "+" })
                    else {
                        continue;
                    };
                    let rt = self.devices.entry(uid).or_default();
                    for &(t, p, l) in edges {
                        if p == pin {
                            rt.meter.edge(t, l);
                        }
                    }
                }
                Kind::NeoPixel => {
                    let Some(pin) = pin_of(self, "DIN") else {
                        continue;
                    };
                    let count = self
                        .defs
                        .get(&placed.part)
                        .map(|d| prop_f32(placed, d, "count", 8.0) as usize)
                        .unwrap_or(8)
                        .clamp(1, 256);
                    let rt = self.devices.entry(uid).or_default();
                    let ws = rt.ws.get_or_insert_with(|| Ws2812::new(count));
                    if ws.count != count {
                        ws.resize(count);
                    }
                    for &(t, p, l) in edges {
                        if p == pin {
                            ws.edge(t, l);
                        }
                    }
                }
                Kind::Ultrasonic => {
                    let Some(pin) = pin_of(self, "TRIG") else {
                        continue;
                    };
                    let echo = self
                        .defs
                        .get(&placed.part)
                        .map_or(0.0, |d| echo_us(placed, d))
                        * 1e-6;
                    let mut echoes = Vec::new();
                    let rt = self.devices.entry(uid).or_default();
                    for &(t, p, l) in edges {
                        if p != pin {
                            continue;
                        }
                        if l {
                            rt.trig_rise = Some(t);
                        } else if let Some(r) = rt.trig_rise.take()
                            && t - r >= 8e-6
                        {
                            let start = t + 450e-6;
                            echoes.push((start, start + echo));
                        }
                    }
                    for (a, b) in echoes {
                        self.schedule(a, uid, true);
                        self.schedule(b, uid, false);
                    }
                }
                Kind::Lcd1602 => {
                    let names = ["RS", "E", "D4", "D5", "D6", "D7"];
                    let pins: [Option<u8>; 6] = std::array::from_fn(|i| pin_of(self, names[i]));
                    let Some(e_pin) = pins[1] else { continue };
                    let rt = self.devices.entry(uid).or_default();
                    for &(_, p, l) in edges {
                        if !pins.contains(&Some(p)) {
                            continue;
                        }
                        let prev = rt.levels.insert(p, l).unwrap_or(false);
                        if p == e_pin && prev && !l {
                            let lv = |i: usize| {
                                pins[i]
                                    .and_then(|p| rt.levels.get(&p).copied())
                                    .unwrap_or(false)
                            };
                            let data = (lv(5) as u8) << 7
                                | (lv(4) as u8) << 6
                                | (lv(3) as u8) << 5
                                | (lv(2) as u8) << 4;
                            let rs = lv(0);
                            rt.lcd.strobe(rs, data);
                        }
                    }
                }
                Kind::Stepper => {
                    let names = ["IN1", "IN2", "IN3", "IN4"];
                    let pins: [Option<u8>; 4] = std::array::from_fn(|i| pin_of(self, names[i]));
                    if pins.iter().all(Option::is_none) {
                        continue;
                    }
                    let rt = self.devices.entry(uid).or_default();
                    for &(_, p, l) in edges {
                        if !pins.contains(&Some(p)) {
                            continue;
                        }
                        rt.levels.insert(p, l);
                        let coils = std::array::from_fn(|i| {
                            pins[i]
                                .and_then(|p| rt.levels.get(&p).copied())
                                .unwrap_or(false)
                        });
                        rt.stepper.update(coils);
                    }
                }
                _ => {}
            }
        }
    }

    /// The I2C devices wired to the active board's SDA and SCL.
    fn i2c_wiring(&self) -> Vec<I2cSpec> {
        let Some(mcu) = self.active_board().and_then(|(_, d)| d.mcu.as_ref()) else {
            return Vec::new();
        };
        let (Some(sda), Some(scl)) = (self.pin_net.get(&mcu.sda), self.pin_net.get(&mcu.scl))
        else {
            return Vec::new();
        };
        let mut specs = Vec::new();
        for p in &self.project.parts {
            let Some(d) = self.defs.get(&p.part) else {
                continue;
            };
            let (sda_pin, scl_pin, addr, props): (_, _, _, &[(&str, f32)]) = match d.kind {
                Kind::Oled => ("SDA", "SCL", 60.0, &[]),
                Kind::Imu => (
                    "SDA",
                    "SCL",
                    104.0,
                    &[
                        ("ax", 0.0),
                        ("ay", 0.0),
                        ("az", 1.0),
                        ("gx", 0.0),
                        ("gy", 0.0),
                        ("gz", 0.0),
                    ],
                ),
                Kind::Bme280 => (
                    "SDI",
                    "SCK",
                    119.0,
                    &[
                        ("temp_c", 24.0),
                        ("humidity", 45.0),
                        ("pressure_hpa", 1013.25),
                    ],
                ),
                Kind::QwiicUltrasonic => ("SDA", "SCL", 47.0, &[("distance_cm", 40.0)]),
                _ => continue,
            };
            if self.net_of(p.uid, sda_pin) != Some(*sda)
                || self.net_of(p.uid, scl_pin) != Some(*scl)
            {
                continue;
            }
            let mut values = [0.0; 6];
            for (v, (key, default)) in values.iter_mut().zip(props) {
                *v = prop_f32(p, d, key, *default);
            }
            specs.push(I2cSpec {
                uid: p.uid,
                kind: d.kind,
                addr: prop_f32(p, d, "address", addr) as u8,
                values,
            });
        }
        specs
    }

    /// Match the bus to the wiring: unchanged devices stay as they are, one
    /// whose readings were edited keeps what the sketch configured in it.
    fn attach_i2c(&mut self) {
        let specs = self.i2c_wiring();
        if specs == self.i2c_specs {
            return;
        }
        let old_specs = std::mem::replace(&mut self.i2c_specs, specs);
        let mut old: HashMap<u32, (I2cSpec, Box<dyn avr::I2cDevice>)> = old_specs
            .into_iter()
            .zip(self.swap_i2c(Vec::new()))
            .map(|(s, d)| (s.uid, (s, d)))
            .collect();
        let devs = self
            .i2c_specs
            .iter()
            .map(|s| match old.remove(&s.uid) {
                Some((was, dev)) if was == *s => dev,
                Some((_, dev)) => {
                    let mut new = s.build();
                    new.inherit(dev.as_ref());
                    new
                }
                None => s.build(),
            })
            .collect();
        self.swap_i2c(devs);
    }

    /// Every device on the bus as after power-up.
    fn power_cycle_i2c(&mut self) {
        self.i2c_specs = self.i2c_wiring();
        let devs = self.i2c_specs.iter().map(I2cSpec::build).collect();
        self.swap_i2c(devs);
    }

    fn swap_i2c(&mut self, devs: Vec<Box<dyn avr::I2cDevice>>) -> Vec<Box<dyn avr::I2cDevice>> {
        match &mut self.engine {
            Engine::Avr { cpu, .. } => cpu.set_i2c(devs),
            _ => std::mem::replace(&mut self.hal_i2c, devs),
        }
    }

    /// An I2C write from the virtual HAL (the AVR core drives its own bus).
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> bool {
        let Some(d) = self.hal_i2c.iter_mut().find(|d| d.address() == addr) else {
            return false;
        };
        d.start(false);
        for b in data {
            d.write(*b);
        }
        d.stop();
        true
    }

    fn i2c_read(&mut self, addr: u8, n: u8) -> Vec<u8> {
        let Some(d) = self.hal_i2c.iter_mut().find(|d| d.address() == addr) else {
            return Vec::new();
        };
        d.start(true);
        let out = (0..n).map(|_| d.read()).collect();
        d.stop();
        out
    }

    // ------------------------------------------------------------- circuit

    /// Solve this instant, e.g. after an edit while paused.
    pub fn solve(&mut self) {
        // an LED that burns out opens the circuit, which may burn the next
        for _ in 0..8 {
            self.solve_step(None);
            if !self.dirty {
                break;
            }
        }
        self.update_visuals(0.0);
    }

    fn solve_step(&mut self, dt: Option<f64>) {
        self.dirty = false;
        // a motor driver's outputs follow voltages of the solution itself:
        // repeat until they agree
        for pass in 0.. {
            let (sol, faults) = match self.solve_average(dt) {
                Ok(s) => s,
                Err((message, mut faults)) => {
                    faults.push(Fault {
                        uid: None,
                        message: format!("Unsolvable circuit ({message})"),
                        fix: "Check for two supplies wired together, and undo the last wire."
                            .into(),
                        severe: true,
                    });
                    self.circuit_faults = faults;
                    self.merge_faults();
                    return;
                }
            };
            let volts: Vec<f32> = (0..self.netlist.nets.len())
                .map(|n| {
                    self.node_of
                        .get(&n)
                        .and_then(|&i| sol.volts.get(i))
                        .copied()
                        .unwrap_or(0.0) as f32
                })
                .collect();
            let settled = !self.has_drivers
                || pass == 5
                || (volts.len() == self.net_volts.len()
                    && volts
                        .iter()
                        .zip(&self.net_volts)
                        .all(|(a, b)| (a - b).abs() < 1e-3));
            self.net_volts = volts;
            if settled {
                if dt.is_some() {
                    self.circuit.commit(&sol);
                }
                self.apply_solution(&sol, faults);
                return;
            }
        }
    }

    /// One solution, averaged over hardware PWM by superposition: every PWM
    /// pin low, then each one high on its own, weighted by its duty cycle.
    #[allow(clippy::type_complexity)]
    fn solve_average(
        &mut self,
        dt: Option<f64>,
    ) -> Result<(Solution, Vec<Fault>), (String, Vec<Fault>)> {
        let vcc = self.board_vcc();
        let pwm_pins: Vec<(u8, f32)> = self
            .pin_net
            .keys()
            .filter_map(|p| match self.drive(*p) {
                PinDrive::Pwm { duty, .. } => Some((*p, duty)),
                _ => None,
            })
            .collect();
        let (elements, nodes, faults) = self.build(vcc, None);
        self.circuit.update(nodes, elements, &self.element_pins);
        let low = match self.circuit.solve(dt) {
            Ok(s) => s,
            Err(e) => return Err((e, faults)),
        };
        let mut sol = low.clone();
        for &(pin, duty) in &pwm_pins {
            let (els, n, _) = self.build(vcc, Some(pin));
            let mut c = self.circuit.clone();
            c.update(n, els, &self.element_pins);
            if let Ok(high) = c.solve(dt) {
                let d = duty as f64;
                for (a, (h, l)) in sol.volts.iter_mut().zip(high.volts.iter().zip(&low.volts)) {
                    *a += d * (h - l);
                }
                for (a, (h, l)) in sol.amps.iter_mut().zip(high.amps.iter().zip(&low.amps)) {
                    *a += d * (h - l);
                }
            }
        }
        Ok((sol, faults))
    }

    /// Elements for the current state; `pwm_high` = the one PWM pin driven
    /// high (all other PWM pins low). Returns elements, node count, faults.
    fn build(&mut self, vcc: f64, pwm_high: Option<u8>) -> (Vec<Element>, usize, Vec<Fault>) {
        let mut b = Build {
            ground: None,
            map: HashMap::new(),
            elements: Vec::new(),
            pins: Vec::new(),
            faults: Vec::new(),
            sources: Vec::new(),
        };
        let board = self.active_board().map(|(p, d)| (p.uid, d.clone()));
        // ground: the board's GND, else the first supply's negative terminal
        b.ground = board
            .as_ref()
            .and_then(|(u, d)| {
                d.pins
                    .iter()
                    .find(|p| p.id.starts_with("GND"))
                    .and_then(|p| self.netlist.net(*u, &p.id))
            })
            .or_else(|| {
                self.project.parts.iter().find_map(|p| {
                    (self.defs.get(&p.part)?.kind == Kind::Supply)
                        .then(|| self.netlist.net(p.uid, "-"))
                        .flatten()
                })
            });
        if let Some((uid, def)) = &board
            && let Some(mcu) = &def.mcu
        {
            for p in &def.pins {
                let net = self.netlist.net(*uid, &p.id);
                let rail = match p.id.as_str() {
                    "5V" => Some(5.0),
                    "3V3" => Some(3.3),
                    _ => None,
                };
                if let Some(v) = rail {
                    if b.source_ok(net, v, &p.id, *uid) {
                        let e = Element::Source {
                            p: b.node(net),
                            n: None,
                            volts: v,
                        };
                        b.push(e, *uid, &p.id, "");
                    }
                    continue;
                }
                let Some(ap) = arduino_pin(&p.id, mcu) else {
                    continue;
                };
                let node = b.node(net);
                if node.is_none() {
                    continue;
                }
                let (volts, ohms) = match self.drive(ap) {
                    PinDrive::Output(l) => (if l { vcc } else { 0.0 }, PIN_OHMS),
                    PinDrive::Pwm { .. } => {
                        (if pwm_high == Some(ap) { vcc } else { 0.0 }, PIN_OHMS)
                    }
                    PinDrive::Input { pullup: true } => (vcc, PULLUP_OHMS),
                    PinDrive::Input { pullup: false } => continue,
                };
                b.push(Element::Driver { node, volts, ohms }, *uid, &p.id, "");
            }
        }
        for placed in &self.project.parts {
            let Some(def) = self.defs.get(&placed.part) else {
                continue;
            };
            let uid = placed.uid;
            let net = |pin: &str| self.netlist.net(uid, pin);
            match def.kind {
                Kind::Resistor => {
                    let ohms = prop(placed, def, "ohms")
                        .and_then(crate::color::parse_ohms)
                        .unwrap_or(220.0);
                    let (a, c) = (b.node(net("1")), b.node(net("2")));
                    b.push(Element::Resistor { a, b: c, ohms }, uid, "1", "2");
                }
                Kind::Led if !self.burnt.contains(&uid) => {
                    let vf = led_vf(placed, def) as f64;
                    let (a, k) = (b.node(net("anode")), b.node(net("cathode")));
                    b.push(
                        Element::Diode { a, k, vf, rs: 10.0 },
                        uid,
                        "anode",
                        "cathode",
                    );
                }
                Kind::RgbLed if !self.burnt.contains(&uid) => {
                    let anode = prop(placed, def, "common") == Some("anode");
                    let com = b.node(net("COM"));
                    for (ch, vf) in [("R", 2.0), ("G", 3.0), ("B", 3.0)] {
                        let c = b.node(net(ch));
                        if anode {
                            b.push(
                                Element::Diode {
                                    a: com,
                                    k: c,
                                    vf,
                                    rs: 15.0,
                                },
                                uid,
                                "COM",
                                ch,
                            );
                        } else {
                            b.push(
                                Element::Diode {
                                    a: c,
                                    k: com,
                                    vf,
                                    rs: 15.0,
                                },
                                uid,
                                ch,
                                "COM",
                            );
                        }
                    }
                }
                Kind::Button if self.pressed.contains(&uid) => {
                    let (a, c) = (b.node(net("1a")), b.node(net("2a")));
                    b.push(
                        Element::Resistor {
                            a,
                            b: c,
                            ohms: 0.05,
                        },
                        uid,
                        "1a",
                        "2a",
                    );
                }
                Kind::Switch => {
                    let to = if prop(placed, def, "position") == Some("2") {
                        "2"
                    } else {
                        "1"
                    };
                    let (a, c) = (b.node(net("C")), b.node(net(to)));
                    b.push(
                        Element::Resistor {
                            a,
                            b: c,
                            ohms: 0.05,
                        },
                        uid,
                        "C",
                        to,
                    );
                }
                Kind::Pot => {
                    let r = prop_f32(placed, def, "ohms", 10_000.0).max(1.0) as f64;
                    let pos = prop_f32(placed, def, "position", 0.5).clamp(0.0, 1.0) as f64;
                    let (one, w, two) = (b.node(net("1")), b.node(net("W")), b.node(net("2")));
                    b.push(
                        Element::Resistor {
                            a: one,
                            b: w,
                            ohms: (r * pos).max(1.0),
                        },
                        uid,
                        "1",
                        "W",
                    );
                    b.push(
                        Element::Resistor {
                            a: w,
                            b: two,
                            ohms: (r * (1.0 - pos)).max(1.0),
                        },
                        uid,
                        "W",
                        "2",
                    );
                }
                Kind::Capacitor => {
                    let farads = prop_f32(placed, def, "farads", 1e-4).max(1e-12) as f64;
                    let (a, c) = (b.node(net("1")), b.node(net("2")));
                    b.push(Element::Capacitor { a, b: c, farads }, uid, "1", "2");
                }
                Kind::DcMotor => {
                    let ohms = prop_f32(placed, def, "ohms", 10.0).max(0.5) as f64;
                    let (a, c) = (b.node(net("1")), b.node(net("2")));
                    b.push(Element::Resistor { a, b: c, ohms }, uid, "1", "2");
                }
                Kind::Buzzer => {
                    let (a, c) = (b.node(net("+")), b.node(net("-")));
                    b.push(
                        Element::Resistor {
                            a,
                            b: c,
                            ohms: 1000.0,
                        },
                        uid,
                        "+",
                        "-",
                    );
                }
                Kind::Ldr => {
                    let lux = prop_f32(placed, def, "lux", 100.0).clamp(0.01, 100_000.0) as f64;
                    let ohms = 10_000.0 * (10.0 / lux).powf(0.7);
                    let (a, c) = (b.node(net("1")), b.node(net("2")));
                    b.push(Element::Resistor { a, b: c, ohms }, uid, "1", "2");
                }
                Kind::Lcd1602 => {
                    let (a, k) = (b.node(net("A")), b.node(net("K")));
                    b.push(
                        Element::Diode {
                            a,
                            k,
                            vf: 3.0,
                            rs: 30.0,
                        },
                        uid,
                        "A",
                        "K",
                    );
                }
                Kind::Supply => {
                    let v = prop_f32(placed, def, "volts", 5.0).clamp(0.0, 60.0) as f64;
                    let (pos, neg) = (net("+"), net("-"));
                    if pos.is_some() && pos == neg {
                        b.faults.push(Fault {
                            uid: Some(uid),
                            message: "Short circuit (the supply's + and − are wired together)"
                                .into(),
                            fix: "Remove the wire that joins them.".into(),
                            severe: true,
                        });
                        continue;
                    }
                    if neg == b.ground && !b.source_ok(pos, v, &format!("the {v} V supply"), uid) {
                        continue;
                    }
                    let (p, q) = (b.node(pos), b.node(neg));
                    if p.is_some() || q.is_some() {
                        b.push(Element::Source { p, n: q, volts: v }, uid, "+", "-");
                    }
                }
                Kind::Ultrasonic => {
                    let echo = self.devices.get(&uid).is_some_and(|d| d.echo);
                    let node = b.node(net("ECHO"));
                    if node.is_some() {
                        let volts = if echo { vcc } else { 0.0 };
                        b.push(
                            Element::Driver {
                                node,
                                volts,
                                ohms: 50.0,
                            },
                            uid,
                            "ECHO",
                            "",
                        );
                    }
                }
                Kind::MotorDriver => {
                    let vm = net("VM")
                        .and_then(|n| self.net_volts.get(n))
                        .copied()
                        .unwrap_or(0.0);
                    for (en, i1, i2, o1, o2) in [
                        ("ENA", "IN1", "IN2", "OUT1", "OUT2"),
                        ("ENB", "IN3", "IN4", "OUT3", "OUT4"),
                    ] {
                        // an unconnected enable pin is jumpered high, as on real modules
                        let duty = if self.wired(net(en)) {
                            self.logic(net(en), vcc)
                        } else {
                            1.0
                        };
                        let (va, vb) = devices::hbridge(
                            self.logic(net(i1), vcc),
                            self.logic(net(i2), vcc),
                            duty,
                            vm,
                        );
                        let (va, vb) = (va as f64, vb as f64);
                        let (a, c) = (b.node(net(o1)), b.node(net(o2)));
                        if a.is_some() {
                            b.push(
                                Element::Driver {
                                    node: a,
                                    volts: va,
                                    ohms: 1.0,
                                },
                                uid,
                                o1,
                                "",
                            );
                        }
                        if c.is_some() {
                            b.push(
                                Element::Driver {
                                    node: c,
                                    volts: vb,
                                    ohms: 1.0,
                                },
                                uid,
                                o2,
                                "",
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        self.ground = b.ground;
        self.node_of = b.map;
        self.element_pins = b.pins;
        (b.elements, self.node_of.len(), b.faults)
    }

    /// A net with more than one pin on it.
    fn wired(&self, net: Option<NetId>) -> bool {
        net.and_then(|n| self.netlist.nets.get(n))
            .is_some_and(|p| p.len() > 1)
    }

    /// Duty cycle (0 or 1 when steady) of a logic input: from the MCU pin
    /// driving it, else from the last solved voltage.
    fn logic(&self, net: Option<NetId>, vcc: f64) -> f32 {
        match self.pin_on_net(net).map(|p| self.drive(p)) {
            Some(PinDrive::Output(l)) => l as u8 as f32,
            Some(PinDrive::Pwm { duty, .. }) => duty,
            Some(PinDrive::Input { .. }) | None => {
                let v = net
                    .and_then(|n| self.net_volts.get(n))
                    .copied()
                    .unwrap_or(0.0) as f64;
                (v > vcc * 0.5) as u8 as f32
            }
        }
    }

    fn apply_solution(&mut self, sol: &Solution, mut faults: Vec<Fault>) {
        self.pin_amps.clear();
        let mut part_amps: HashMap<u32, f32> = HashMap::new();
        let mut burned = Vec::new();
        for (i, (uid, a, b)) in self.element_pins.iter().enumerate() {
            let amps = sol.amps.get(i).copied().unwrap_or(0.0);
            // a pin shared by two elements (a wiper, a common pin) carries
            // the sum of their currents
            for (pin, amps) in [(a, amps), (b, -amps)] {
                if !pin.is_empty() {
                    let at = PinRef {
                        uid: *uid,
                        pin: pin.clone(),
                    };
                    *self.pin_amps.entry(at).or_insert(0.0) += amps as f32;
                }
            }
            let entry = part_amps.entry(*uid).or_insert(0.0);
            if amps.abs() as f32 > entry.abs() {
                *entry = amps as f32;
            }
            let Some(placed) = self.project.part(*uid) else {
                continue;
            };
            let Some(def) = self.defs.get(&placed.part) else {
                continue;
            };
            match (self.circuit.elements.get(i), def.kind) {
                (Some(Element::Diode { .. }), Kind::Led | Kind::RgbLed) if amps > LED_MAX_AMPS => {
                    burned.push((
                        *uid,
                        def.title.split(" (").next().unwrap_or("LED").to_string(),
                        amps,
                    ));
                }
                (Some(Element::Resistor { ohms, .. }), Kind::Resistor) => {
                    let watts = prop_f32(placed, def, "watts", 0.25) as f64;
                    let p = amps * amps * ohms;
                    if p > watts {
                        faults.push(Fault {
                            uid: Some(*uid),
                            message: format!("Overheated resistor ({p:.2} W > {watts} W max)"),
                            fix: "Use more ohms, or a part rated for more watts.".into(),
                            severe: false,
                        });
                    }
                }
                (Some(Element::Driver { .. }), Kind::Mcu) if amps.abs() > PIN_MAX_AMPS => {
                    faults.push(Fault {
                        uid: Some(*uid),
                        message: format!(
                            "Overloaded pin {a} ({:.0} mA > 40 mA max)",
                            amps.abs() * 1000.0
                        ),
                        fix:
                            "Add a series resistor, or switch the load with a transistor or driver."
                                .into(),
                        severe: true,
                    });
                }
                (Some(Element::Source { .. }), _) if amps.abs() > 2.0 => {
                    faults.push(Fault {
                        uid: Some(*uid),
                        message: format!("Short circuit ({a} supplies {:.1} A)", amps.abs()),
                        fix: "Find the wire or part that joins it to GND and remove it.".into(),
                        severe: true,
                    });
                }
                _ => {}
            }
        }
        // parts that left the circuit (a released button, a burned LED)
        // carry nothing
        for st in self.states.values_mut() {
            st.amps = 0.0;
        }
        for (uid, a) in part_amps {
            self.states.entry(uid).or_default().amps = a;
        }
        // a burned LED stays open (and its fault stays) until reset
        let volts = self
            .circuit
            .elements
            .iter()
            .map(|e| match e {
                Element::Source { volts, .. } | Element::Driver { volts, .. } => *volts,
                _ => 0.0,
            })
            .fold(0.0, f64::max);
        for (uid, title, amps) in burned {
            if self.burnt.insert(uid) {
                self.runtime_faults.push(Fault {
                    uid: Some(uid),
                    message: format!(
                        "Burnt {title} ({:.0} mA > {:.0} mA max)",
                        amps * 1000.0,
                        LED_MAX_AMPS * 1000.0
                    ),
                    fix: format!("Add {} in series, then press Reset.", led_resistor(volts)),
                    severe: true,
                });
                self.dirty = true;
            }
        }
        faults.extend(self.floating_inputs());
        self.circuit_faults = faults;
        self.merge_faults();
        self.feed_inputs();
    }

    /// Inputs on a button or switch that nothing pulls high or low: they
    /// read noise until the contact closes.
    fn floating_inputs(&self) -> Vec<Fault> {
        if !self.set_up || !self.has_firmware() {
            return Vec::new();
        }
        let floats = |start: usize| {
            let mut seen = HashSet::from([start]);
            let mut open = vec![start];
            while let Some(n) = open.pop() {
                for e in &self.circuit.elements {
                    let (a, b) = match e {
                        Element::Resistor { a, b, .. } => (*a, *b),
                        Element::Diode { a, k, .. } => (*a, *k),
                        Element::Source { p, n: m, .. } if *p == Some(n) || *m == Some(n) => {
                            return false;
                        }
                        Element::Driver { node, .. } if *node == Some(n) => return false,
                        _ => continue,
                    };
                    let next = if a == Some(n) {
                        b
                    } else if b == Some(n) {
                        a
                    } else {
                        continue;
                    };
                    match next {
                        None => return false,
                        Some(m) if seen.insert(m) => open.push(m),
                        Some(_) => {}
                    }
                }
            }
            true
        };
        self.contacts
            .iter()
            .filter(|(pin, _, net)| {
                self.drive(*pin) == PinDrive::Input { pullup: false }
                    && self.node_of.get(net).is_some_and(|n| floats(*n))
            })
            .map(|(_, name, _)| Fault {
                uid: self.active,
                message: format!("Floating input ({name} is not pulled high or low)"),
                fix: format!(
                    "Use pinMode({}, INPUT_PULLUP), or add a 10 kΩ resistor.",
                    name.strip_prefix('D').unwrap_or(name)
                ),
                severe: false,
            })
            .collect()
    }

    /// Circuit voltages → MCU inputs and ADC.
    fn feed_inputs(&mut self) {
        let vcc = self.board_vcc();
        let Some(mcu) = self.active_board().and_then(|(_, d)| d.mcu.clone()) else {
            return;
        };
        let pins: Vec<(u8, NetId)> = self.pin_net.iter().map(|(p, n)| (*p, *n)).collect();
        let mut changed = Vec::new();
        for (pin, net) in pins {
            let v = self.net_volts.get(net).copied().unwrap_or(0.0) as f64;
            let driven = self.netlist.nets.get(net).is_some_and(|p| p.len() > 1);
            let level = if driven {
                v > vcc * 0.5
            } else {
                matches!(self.drive(pin), PinDrive::Input { pullup: true })
            };
            match &mut self.engine {
                Engine::Avr { cpu, .. } => {
                    if (pin as usize) < avr::PINS {
                        cpu.set_input(pin as usize, level);
                    }
                    if let Some(a) = pin
                        .checked_sub(mcu.a0)
                        .and_then(|i| cpu.analog.get_mut(i as usize))
                    {
                        *a = v as f32;
                    }
                }
                Engine::Hal(run) => {
                    if let Some(&mode) = run.attach.get(&pin) {
                        let was = self.last_inputs.get(&pin).copied();
                        if let Some(was) = was
                            && was != level
                            && (mode == 1 || (mode == 2 && !level) || (mode == 3 && level))
                        {
                            changed.push(pin);
                        }
                    }
                }
                Engine::Idle => {}
            }
            self.last_inputs.insert(pin, level);
        }
        if let Engine::Hal(run) = &mut self.engine {
            for pin in changed {
                run.proc.reply(&format!("x {pin}"));
            }
        }
    }

    // ------------------------------------------------------------- visuals

    fn update_visuals(&mut self, dt: f64) {
        let now = self.time;
        let parts = self.project.parts.clone();
        for placed in &parts {
            let Some(def) = self.defs.get(&placed.part).cloned() else {
                continue;
            };
            let uid = placed.uid;
            let amps = self.states.get(&uid).map(|s| s.amps).unwrap_or(0.0);
            let mut st = self.states.remove(&uid).unwrap_or_default();
            st.burnt = self.burnt.contains(&uid);
            st.pressed = self.pressed.contains(&uid);
            match def.kind {
                Kind::Led => {
                    let b = (amps / 0.015).clamp(0.0, 1.0);
                    st.glow = [b, b, b];
                }
                Kind::RgbLed => {
                    for (i, ch) in ["R", "G", "B"].iter().enumerate() {
                        let a = self
                            .pin_amps
                            .get(&PinRef {
                                uid,
                                pin: ch.to_string(),
                            })
                            .copied()
                            .unwrap_or(0.0)
                            .abs();
                        st.glow[i] = (a / 0.010).clamp(0.0, 1.0);
                    }
                }
                Kind::Resistor => st.hot = self.faults.iter().any(|f| f.uid == Some(uid)),
                Kind::Servo => {
                    let pin = self.pin_on_net(self.net_of(uid, "SIG"));
                    let min = prop_f32(placed, &def, "min_us", 544.0) as f64;
                    let max = prop_f32(placed, &def, "max_us", 2400.0) as f64;
                    let width = match (&self.engine, pin) {
                        (Engine::Hal(run), Some(p)) => {
                            run.servo_us.get(&p).map(|u| *u as f64).filter(|u| *u > 0.0)
                        }
                        (_, Some(p)) => match self.drive(p) {
                            PinDrive::Pwm { duty, hz } if hz > 20.0 && hz < 400.0 => {
                                Some(duty as f64 / hz as f64 * 1e6)
                            }
                            _ => self.devices.get(&uid).and_then(|d| d.meter.width_us),
                        },
                        _ => None,
                    };
                    if let Some(w) = width {
                        st.angle = devices::servo_angle(w, min, max);
                    }
                }
                Kind::Buzzer => {
                    let pin = self.pin_on_net(self.net_of(uid, "+"));
                    st.hz = match (&self.engine, pin) {
                        (Engine::Hal(run), Some(p)) => run
                            .tone
                            .get(&p)
                            .filter(|t| t.0 > 0 && now < t.1)
                            .map(|t| t.0 as f32),
                        (_, Some(p)) => match self.drive(p) {
                            PinDrive::Pwm { hz, .. } => Some(hz),
                            _ => self.devices.get(&uid).and_then(|d| d.meter.hz(now)),
                        },
                        _ => None,
                    };
                }
                Kind::DcMotor => {
                    let rpv = prop_f32(placed, &def, "rpm_per_volt", 1500.0);
                    let v = self
                        .net_of(uid, "1")
                        .and_then(|n| self.net_volts.get(n))
                        .copied()
                        .unwrap_or(0.0)
                        - self
                            .net_of(uid, "2")
                            .and_then(|n| self.net_volts.get(n))
                            .copied()
                            .unwrap_or(0.0);
                    st.rpm = v * rpv;
                    let rt = self.devices.entry(uid).or_default();
                    rt.motor_angle = (rt.motor_angle + st.rpm * 6.0 * dt as f32).rem_euclid(360.0);
                    st.angle = rt.motor_angle;
                }
                Kind::Stepper => {
                    let spr = prop_f32(placed, &def, "steps_per_rev", 2048.0);
                    if let Some(rt) = self.devices.get(&uid) {
                        st.angle = rt.stepper.degrees(spr);
                    }
                }
                Kind::Lcd1602 => {
                    if let Some(rt) = self.devices.get(&uid) {
                        st.lcd = rt.lcd.display_on.then(|| rt.lcd.lines());
                    }
                }
                Kind::NeoPixel => {
                    let pin = self.pin_on_net(self.net_of(uid, "DIN"));
                    if let (Engine::Hal(run), Some(p)) = (&self.engine, pin) {
                        if let Some(px) = run.pixels.get(&p) {
                            st.pixels = px.clone();
                        }
                    } else if let Some(ws) = self.devices.get_mut(&uid).and_then(|d| d.ws.as_mut())
                    {
                        ws.idle(now);
                        st.pixels = ws.pixels.clone();
                    }
                }
                Kind::Oled => {
                    let addr = prop_f32(placed, &def, "address", 60.0) as u8;
                    let bus: &[Box<dyn avr::I2cDevice>] = match &self.engine {
                        Engine::Avr { cpu, .. } => cpu.i2c(),
                        _ => &self.hal_i2c,
                    };
                    st.oled = bus
                        .iter()
                        .find(|d| d.address() == addr)
                        .and_then(|d| d.as_any().downcast_ref::<Ssd1306>())
                        .filter(|o| o.on)
                        .map(|o| {
                            let flip = if o.inverted { 0xFF } else { 0 };
                            o.gddram.iter().map(|b| b ^ flip).collect()
                        });
                }
                _ => {}
            }
            self.states.insert(uid, st);
        }
    }

    /// What a pin puts out over time: servo pulses and tones of a
    /// virtual-HAL program are waves as well.
    fn wave(&self, pin: u8) -> PinDrive {
        if let Engine::Hal(run) = &self.engine {
            if let Some(&us) = run.servo_us.get(&pin).filter(|u| **u > 0) {
                return PinDrive::Pwm {
                    duty: us as f32 / 20_000.0,
                    hz: 50.0,
                };
            }
            if let Some(&(hz, _)) = run.tone.get(&pin).filter(|t| t.0 > 0 && self.time < t.1) {
                return PinDrive::Pwm {
                    duty: 0.5,
                    hz: hz as f32,
                };
            }
        }
        self.drive(pin)
    }

    /// Voltage of each probe channel (1–4) right now. Hardware-PWM nets are
    /// shown as the pin's waveform, not as their average.
    pub fn probe_values(&self) -> [Option<f32>; 4] {
        let mut out = [None; 4];
        for p in &self.probes {
            out[p.ch] = Some(self.probe_volts(p, self.time));
        }
        out
    }

    fn probe_volts(&self, p: &ProbeAt, t: f64) -> f32 {
        match p.pin.map(|pin| self.wave(pin)) {
            Some(PinDrive::Pwm { duty, hz }) => {
                if (t * hz as f64).fract() < duty as f64 {
                    self.board_vcc() as f32
                } else {
                    0.0
                }
            }
            _ => self.net_volts.get(p.net).copied().unwrap_or(0.0),
        }
    }

    pub fn take_probes(&mut self) -> Vec<Sample> {
        std::mem::take(&mut self.probe_buf)
    }

    /// Read every probe from the last reading up to `now`. Edges get their
    /// exact time: from the wave of a PWM pin, from the program (`edges`), or
    /// because the circuit was just solved for one (`sharp`).
    fn read_probes(&mut self, now: f64, edges: &[(f64, u8, bool)], sharp: bool) {
        if self.probes.is_empty() || self.probe_buf.len() > 200_000 {
            return;
        }
        let mut probes = std::mem::take(&mut self.probes);
        let from = self.probe_t.min(now);
        let vcc = self.board_vcc() as f32;
        let mut buf = std::mem::take(&mut self.probe_buf);
        let mut end = [None; 4];
        for p in &mut probes {
            let mut mark = |t: f64, last: &mut Option<f32>, v: f32| {
                let t = t.clamp(from, now);
                for v in [last.replace(v).unwrap_or(v), v] {
                    let mut volts = [None; 4];
                    volts[p.ch] = Some(v);
                    buf.push(Sample {
                        t,
                        volts,
                        edge: true,
                    });
                }
            };
            let wave = p.pin.map(|pin| self.wave(pin));
            if let Some(PinDrive::Pwm { duty, hz }) = wave
                && hz > 0.0
            {
                let hz = hz as f64;
                let mut k = (from * hz).floor();
                while k / hz <= now {
                    for (t, v) in [(k / hz, vcc), ((k + duty as f64) / hz, 0.0)] {
                        if t > from && t <= now {
                            mark(t, &mut p.last, v);
                        }
                    }
                    k += 1.0;
                }
            } else {
                for &(t, pin, level) in edges {
                    let v = p.rails[level as usize];
                    if Some(pin) == p.pin && p.last.is_none_or(|l| (l - v).abs() > 1e-3) {
                        mark(t, &mut p.last, v);
                    }
                }
                let v = self.probe_volts(p, now);
                if let Some(PinDrive::Output(level)) = wave {
                    p.rails[level as usize] = v;
                }
                if sharp && p.last.is_some_and(|l| (l - v).abs() > 1e-3) {
                    mark(now, &mut p.last, v);
                }
            }
            if !matches!(wave, Some(PinDrive::Pwm { .. })) || p.last.is_none() {
                p.last = Some(self.probe_volts(p, now));
            }
            end[p.ch] = p.last;
        }
        buf.push(Sample {
            t: now,
            volts: end,
            edge: false,
        });
        self.probe_t = now;
        self.probe_buf = buf;
        self.probes = probes;
    }

    /// Take serial output for the UI and the lowlvl-cli link.
    pub fn take_serial(&mut self) -> Vec<u8> {
        if self.serial_log.len() > 1 << 20 {
            self.serial_log.drain(..1 << 19);
        }
        std::mem::take(&mut self.serial_out)
    }
}

/// Collects MNA elements while mapping nets to matrix nodes.
struct Build {
    ground: Option<NetId>,
    map: HashMap<NetId, usize>,
    elements: Vec<Element>,
    pins: Vec<(u32, String, String)>,
    faults: Vec<Fault>,
    sources: Vec<(NetId, f64, String)>,
}

impl Build {
    fn node(&mut self, net: Option<NetId>) -> Node {
        let net = net?;
        if Some(net) == self.ground {
            return None;
        }
        let next = self.map.len();
        Some(*self.map.entry(net).or_insert(next))
    }

    fn push(&mut self, e: Element, uid: u32, a: &str, b: &str) {
        self.elements.push(e);
        self.pins.push((uid, a.into(), b.into()));
    }

    /// May a source of `v` volts drive `net`? Reports shorts to ground and
    /// between rails of different voltage.
    fn source_ok(&mut self, net: Option<NetId>, v: f64, label: &str, uid: u32) -> bool {
        let Some(net) = net else { return false };
        if Some(net) == self.ground {
            self.faults.push(Fault {
                uid: Some(uid),
                message: format!("Short circuit ({label} is wired straight to GND)"),
                fix: "Remove that wire: put a part between them.".into(),
                severe: true,
            });
            return false;
        }
        if let Some((_, other, l)) = self.sources.iter().find(|(n, _, _)| *n == net) {
            if (other - v).abs() > 0.05 {
                let message = format!("Short circuit ({label} is wired to {l})");
                self.faults.push(Fault {
                    uid: Some(uid),
                    message,
                    fix: "Keep the two supplies on separate rails.".into(),
                    severe: true,
                });
            }
            return false;
        }
        self.sources.push((net, v, label.to_string()));
        true
    }
}

/// HC-SR04 echo pulse length in µs (58 µs per cm, 2–400 cm).
fn echo_us(p: &Placed, d: &PartDef) -> f64 {
    prop_f32(p, d, "distance_cm", 25.0).clamp(2.0, 400.0) as f64 * 58.0
}

/// An LED's forward voltage: its own, else the typical one of its color.
pub fn led_vf(placed: &Placed, def: &PartDef) -> f32 {
    let typical = match prop(placed, def, "color") {
        Some("green") => 2.1,
        Some("yellow") => 2.0,
        Some("blue" | "white") => 3.0,
        _ => 1.8,
    };
    if placed.props.contains_key("vf") {
        prop_f32(placed, def, "vf", typical)
    } else {
        typical
    }
}

#[cfg(test)]
mod tests;
