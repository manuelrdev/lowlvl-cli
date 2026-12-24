// SPDX-License-Identifier: Apache-2.0
//! Circuits the student wires in lowlvl-sim from a schematic
//! (`circuit-build`), and the same with their own firmware running in the
//! board of that circuit (`co-sim-build`).
//!
//! Only the electrical result counts. Parts are matched to the schematic by
//! kind, value and what they are connected to; where they sit is never read.

use super::{Check, Context, Error, firmware, wave};
use crate::units::{self, show};
use lowlvl_sim_core::color::parse_ohms;
use lowlvl_sim_core::devices::RegisterDevice;
use lowlvl_sim_core::part::{Kind, catalog};
use lowlvl_sim_core::project::{NetId, PinRef, Placed, Project, Wire, WireColor, prop, prop_f32};
use lowlvl_sim_core::sim::{Firmware, Sim};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harness {
    /// The student's circuit.
    file: String,
    inventory: Vec<Item>,
    /// Named test points: the net that all members share. A member is a part
    /// (`R1`) or one of its pins (`U1.D8`).
    #[serde(default)]
    nodes: BTreeMap<String, Vec<String>>,
    safety: Safety,
    checks: Vec<Probe>,
    /// `co-sim-build`: the student's program.
    firmware: Option<Program>,
}

/// One part of the kit, by its name in the schematic.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    /// A part id of lowlvl-sim; any ATmega328P board stands for another.
    kind: String,
    /// Ohms, farads or volts.
    value: Option<f64>,
    #[serde(default = "five_percent")]
    tolerance: f64,
    /// The two nodes it has to join, where the order in a series matters.
    #[serde(default)]
    between: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Safety {
    #[serde(default = "yes")]
    forbid_rail_short: bool,
    max_supply_current_ma: f64,
    max_component_power_mw: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Program {
    sources: Vec<String>,
    #[serde(default)]
    arduino: bool,
}

#[derive(Debug, Deserialize)]
#[serde(try_from = "toml::Table")]
struct Probe {
    name: String,
    kind: ProbeKind,
}

// `flatten` would let misspelled keys pass
impl TryFrom<toml::Table> for Probe {
    type Error = String;

    fn try_from(mut t: toml::Table) -> Result<Self, String> {
        let Some(toml::Value::String(name)) = t.remove("name") else {
            return Err("a check has no name".into());
        };
        let kind = t
            .try_into()
            .map_err(|e: toml::de::Error| format!("{name}: {}", e.message()))?;
        Ok(Self { name, kind })
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ProbeKind {
    /// DC current through a part, or out of the supply.
    ComponentCurrent {
        at: String,
        min_ma: f64,
        max_ma: f64,
        /// Kirchhoff: it has to equal the sum of these parts' currents.
        #[serde(default)]
        sum_of: Vec<String>,
    },
    /// DC voltage across a part.
    ComponentVoltage { at: String, min_v: f64, max_v: f64 },
    /// DC voltage from a node to ground.
    NodeVoltage {
        node: String,
        min_v: f64,
        max_v: f64,
    },
    /// A continuity test: two points are the same net.
    Continuity { from: String, to: String },
    /// Released, pressed, released again.
    ButtonTransition {
        button: String,
        node: String,
        released_v: f64,
        pressed_v: f64,
        #[serde(default = "quarter_volt")]
        within_v: f64,
    },
    /// The step response of a node when a switch is moved.
    RcTimeConstant {
        node: String,
        switch: String,
        tau_ms: f64,
        #[serde(default = "five_percent")]
        tolerance: f64,
        final_v: f64,
        /// Moving the switch back has to empty the capacitor.
        #[serde(default)]
        discharges: bool,
    },
    /// An oscilloscope on a node.
    WaveformCheck {
        node: String,
        run_ms: f64,
        hz: f64,
        /// Percent.
        duty: f64,
        vpp: f64,
        #[serde(default = "five_percent")]
        tolerance: f64,
    },
    /// One step with the firmware running: act, wait, look.
    CoSimCheck(Box<CoSim>),
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct CoSim {
    // ---- actions
    /// Forget the serial output so far.
    clear: bool,
    press: Option<String>,
    release: Option<String>,
    set: Option<SetProp>,
    /// Contacts that open and close this often, 1 ms each, before they rest.
    bounces: u32,
    // ---- time
    run_ms: f64,
    // ---- expectations
    serial_contains: Option<String>,
    serial_equals: Option<String>,
    node: Option<Window>,
    current: Option<Window>,
    blink: Option<Blink>,
    /// What the firmware has written into a sensor.
    i2c_register: Option<Register>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Register {
    address: u8,
    register: u8,
    value: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetProp {
    part: String,
    prop: String,
    value: String,
}

/// Volts of a node, or milliamperes of a part, at the end of the step.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    at: String,
    min: f64,
    max: f64,
}

/// The current of a part switches on and off, seen over the whole step.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Blink {
    at: String,
    hz: f64,
    #[serde(default = "five_percent")]
    tolerance: f64,
}

fn yes() -> bool {
    true
}

fn five_percent() -> f64 {
    0.05
}

fn quarter_volt() -> f64 {
    0.25
}

/// Long enough for everything but a deliberate capacitor.
const SETTLE: f64 = 0.02;

pub fn validate(h: &Harness, co_sim: bool) -> Result<(), String> {
    if !h.file.ends_with(".lsim") {
        return Err("file must end in .lsim".into());
    }
    if h.inventory.is_empty() || h.checks.is_empty() {
        return Err("needs an inventory and checks".into());
    }
    if co_sim != h.firmware.is_some() {
        return Err("co-sim-build needs [test_harness.firmware], circuit-build has none".into());
    }
    let defs = catalog();
    let mut ids = HashSet::from(["VCC", "3V3", "GND"]);
    for i in &h.inventory {
        let Some(def) = defs.iter().find(|d| d.id == i.kind) else {
            return Err(format!("{}: lowlvl-sim has no part {:?}", i.id, i.kind));
        };
        if i.value.is_some() && value_prop(def.kind).is_none() {
            return Err(format!("{}: a {} has no value", i.id, i.kind));
        }
        if !ids.insert(&i.id) {
            return Err(format!("{} is used twice", i.id));
        }
    }
    let known = |name: &str| {
        let part = name.split('.').next().unwrap_or(name);
        ids.contains(part) || h.nodes.contains_key(name)
    };
    let mut names: Vec<&str> = h.nodes.values().flatten().map(String::as_str).collect();
    for i in &h.inventory {
        if !matches!(i.between.len(), 0 | 2) {
            return Err(format!("{}: between needs two nodes", i.id));
        }
        names.extend(i.between.iter().map(String::as_str));
    }
    for c in &h.checks {
        match &c.kind {
            ProbeKind::ComponentCurrent { at, sum_of, .. } => {
                names.push(at);
                names.extend(sum_of.iter().map(String::as_str));
            }
            ProbeKind::ComponentVoltage { at, .. } => names.push(at),
            ProbeKind::NodeVoltage { node, .. } | ProbeKind::WaveformCheck { node, .. } => {
                names.push(node)
            }
            ProbeKind::Continuity { from, to } => names.extend([&**from, to]),
            ProbeKind::ButtonTransition { button, node, .. } => names.extend([&**button, node]),
            ProbeKind::RcTimeConstant { switch, node, .. } => names.extend([&**switch, node]),
            ProbeKind::CoSimCheck(s) => {
                if !co_sim {
                    return Err(format!("{}: needs mode = \"co-sim-build\"", c.name));
                }
                names.extend(s.press.iter().chain(&s.release).map(String::as_str));
                names.extend(s.set.iter().map(|s| s.part.as_str()));
                names.extend(s.node.iter().chain(&s.current).map(|w| w.at.as_str()));
                names.extend(s.blink.iter().map(|b| b.at.as_str()));
            }
        }
    }
    match names.into_iter().find(|n| !known(n)) {
        Some(n) => Err(format!("{n} is neither a part nor a node")),
        None => Ok(()),
    }
}

pub fn run(ctx: &Context, h: &Harness) -> Result<Vec<Check>, Error> {
    let src = ctx.read(&h.file)?;
    let project = Project::parse(&src).map_err(|e| Error::Student(format!("{}: {e}", h.file)))?;
    let mut checks = electrical(h, &project);
    // firmware on a board that is wired wrongly fails in confusing ways
    if let Some(p) = &h.firmware
        && checks.iter().all(|c| c.ok)
    {
        match firmware::compile_avr(ctx, &p.sources, p.arduino) {
            Ok(elf) => checks.extend(co_simulate(h, &project, &elf)?),
            Err(Error::Student(e)) => {
                checks.push(Check::new("the firmware compiles", false, e));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(checks)
}

// --------------------------------------------------------- parts and nodes

/// The property that holds a part's value, and its unit.
fn value_prop(kind: Kind) -> Option<(&'static str, &'static str)> {
    match kind {
        Kind::Resistor => Some(("ohms", "ohm")),
        Kind::Capacitor => Some(("farads", "F")),
        Kind::Supply => Some(("volts", "V")),
        _ => None,
    }
}

/// The two ends of a part that current flows through.
fn terminals(kind: Kind) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        Kind::Led => ("anode", "cathode"),
        Kind::Button => ("1a", "2a"),
        Kind::Buzzer => ("+", "-"),
        Kind::Resistor | Kind::Capacitor | Kind::DcMotor | Kind::Ldr => ("1", "2"),
        _ => return None,
    })
}

/// A circuit under power, with the names of the schematic.
struct Bench<'a> {
    h: &'a Harness,
    sim: Sim,
    /// Schematic name → part.
    roles: HashMap<&'a str, u32>,
}

impl<'a> Bench<'a> {
    fn new(h: &'a Harness, project: &Project) -> Self {
        let mut sim = Sim::new(catalog());
        sim.open(project.clone());
        sim.running = true;
        Self {
            h,
            sim,
            roles: HashMap::new(),
        }
    }

    /// The same circuit, just switched on.
    fn fresh(&self) -> Self {
        let mut b = Self::new(self.h, &self.sim.project);
        b.roles = self.roles.clone();
        b
    }

    fn run(&mut self, seconds: f64) {
        let end = self.sim.time + seconds;
        while self.sim.running && self.sim.time < end - 1e-9 {
            self.sim.advance((end - self.sim.time).min(0.01));
        }
    }

    fn kind(&self, uid: u32) -> Option<Kind> {
        let p = self.sim.project.part(uid)?;
        Some(self.sim.def(&p.part)?.kind)
    }

    fn of_kind(&self, kind: Kind) -> Vec<u32> {
        let parts = self.sim.project.parts.iter().map(|p| p.uid);
        parts.filter(|u| self.kind(*u) == Some(kind)).collect()
    }

    fn net(&self, uid: u32, pin: &str) -> Option<NetId> {
        self.sim.netlist.net(uid, pin)
    }

    /// The part that powers the circuit, and the names of its two rails.
    fn power(&self) -> Option<(u32, &'static str, &'static str)> {
        match self.sim.active_board() {
            Some((p, _)) => Some((p.uid, "5V", "GND")),
            None => Some((*self.of_kind(Kind::Supply).first()?, "+", "-")),
        }
    }

    fn vcc(&self) -> Option<NetId> {
        self.power().and_then(|(u, p, _)| self.net(u, p))
    }

    fn gnd(&self) -> Option<NetId> {
        self.power().and_then(|(u, _, n)| self.net(u, n))
    }

    fn volts(&self, net: Option<NetId>) -> f64 {
        net.and_then(|n| self.sim.net_volts.get(n))
            .copied()
            .unwrap_or(0.0) as f64
    }

    /// Every net that a node member touches.
    fn member(&self, name: &str) -> HashSet<NetId> {
        match name {
            "VCC" => return self.vcc().into_iter().collect(),
            "GND" => return self.gnd().into_iter().collect(),
            "3V3" => {
                let board = self.power().map(|p| p.0);
                return board.and_then(|u| self.net(u, "3V3")).into_iter().collect();
            }
            _ => {}
        }
        let (part, pin) = match name.split_once('.') {
            Some((p, pin)) => (p, Some(pin)),
            None => (name, None),
        };
        let Some(&uid) = self.roles.get(part) else {
            return HashSet::new();
        };
        match pin {
            Some(pin) => self.net(uid, pin).into_iter().collect(),
            None => self.pins(uid).filter_map(|p| self.net(uid, &p)).collect(),
        }
    }

    fn pins(&self, uid: u32) -> impl Iterator<Item = String> + '_ {
        let def = self
            .sim
            .project
            .part(uid)
            .and_then(|p| self.sim.def(&p.part));
        def.into_iter()
            .flat_map(|d| d.pins.iter().map(|p| p.id.clone()))
    }

    /// The net of a node of the schematic.
    fn node(&self, name: &str) -> Result<NetId, String> {
        let own = [name.to_string()];
        let members = self.h.nodes.get(name).map_or(&own[..], Vec::as_slice);
        let mut nets = members.iter().map(|m| self.member(m));
        let mut shared = nets.next().unwrap_or_default();
        for n in nets {
            shared.retain(|x| n.contains(x));
        }
        if members.len() > 1 {
            // two parts that both touch a rail don't meet in a test point
            shared.retain(|n| Some(*n) != self.vcc() && Some(*n) != self.gnd());
        }
        let list = members.join(", ").replace('.', " pin ");
        match shared.len() {
            1 => Ok(shared.into_iter().next().unwrap_or_default()),
            0 => Err(format!(
                "{name} does not exist yet: {list} do not meet in one row"
            )),
            _ => Err(format!(
                "{name} is ambiguous: {list} touch each other in more than one row"
            )),
        }
    }

    fn joins(&self, uid: u32, between: &[String]) -> bool {
        let [x, y] = between else { return true };
        let ends = self.kind(uid).and_then(terminals);
        let Some((a, b)) = ends else { return true };
        let (a, b) = (self.net(uid, a), self.net(uid, b));
        let (x, y) = (self.node(x).ok(), self.node(y).ok());
        x.is_some() && y.is_some() && ((a, b) == (x, y) || (a, b) == (y, x))
    }

    /// Nets that parts are attached to, other than breadboard holes.
    fn occupied(&self, net: Option<NetId>, except: u32) -> bool {
        let pins = net.and_then(|n| self.sim.netlist.nets.get(n));
        pins.into_iter().flatten().any(|r| {
            r.uid != except
                && !matches!(
                    self.kind(r.uid),
                    None | Some(Kind::Breadboard | Kind::Probe)
                )
        })
    }

    /// Amperes: through a part, or out of the supply.
    fn amps(&self, uid: u32) -> f64 {
        if matches!(self.kind(uid), Some(Kind::Supply | Kind::Mcu)) {
            // what leaves its pins; what comes back through ground is the same
            let pins = self.sim.pin_amps.iter().filter(|(r, _)| r.uid == uid);
            return pins
                .filter(|(r, _)| r.pin != "-")
                .map(|(_, a)| a.max(0.0) as f64)
                .sum();
        }
        self.sim.states.get(&uid).map_or(0.0, |s| s.amps.abs()) as f64
    }

    fn across(&self, uid: u32) -> f64 {
        let Some((a, b)) = self.kind(uid).and_then(terminals) else {
            return 0.0;
        };
        self.volts(self.net(uid, a)) - self.volts(self.net(uid, b))
    }

    fn title(&self, uid: u32) -> String {
        if let Some((id, _)) = self.roles.iter().find(|(_, u)| **u == uid) {
            return id.to_string();
        }
        let p = self.sim.project.part(uid);
        p.map_or("a part".into(), |p| format!("the {}", p.part))
    }

    // ----------------------------------------------------------- inventory

    fn value(&self, p: &Placed) -> Option<(f64, &'static str)> {
        let def = self.sim.def(&p.part)?;
        let (key, unit) = value_prop(def.kind)?;
        let v = match def.kind {
            Kind::Resistor => prop(p, def, key).and_then(parse_ohms)?,
            _ => prop_f32(p, def, key, 0.0) as f64,
        };
        Some((v, unit))
    }

    /// Give every part of the schematic a part of the circuit. Of all ways to
    /// do that, the one that fits the wiring best: two equal resistors are
    /// interchangeable.
    fn assign(&mut self) -> Result<(), String> {
        let h = self.h;
        let mut options: Vec<Vec<u32>> = Vec::new();
        let mut missing = Vec::new();
        for item in &h.inventory {
            let engine = |id: &str| Some(self.sim.def(id)?.mcu.as_ref()?.engine.clone());
            let same_kind: Vec<&Placed> = self
                .sim
                .project
                .parts
                .iter()
                .filter(|p| {
                    p.part == item.kind
                        || engine(&p.part).is_some() && engine(&p.part) == engine(&item.kind)
                })
                .collect();
            let fits = |p: &&&Placed| match (item.value, self.value(p)) {
                (Some(want), Some((got, _))) => units::close(got, want, item.tolerance),
                _ => true,
            };
            let good: Vec<u32> = same_kind.iter().filter(fits).map(|p| p.uid).collect();
            if good.is_empty() {
                let have: Vec<String> = same_kind
                    .iter()
                    .filter_map(|p| self.value(p))
                    .map(|(v, unit)| show(v, unit))
                    .collect();
                let unit = self.sim.def(&item.kind).and_then(|d| value_prop(d.kind));
                let want = match (item.value, unit) {
                    (Some(v), Some((_, u))) => format!("{} {}", item.kind, show(v, u)),
                    _ => item.kind.clone(),
                };
                missing.push(match have.as_slice() {
                    [] => format!("{} ({want}) is not in the circuit", item.id),
                    have => format!("{} should be {want}; found {}", item.id, have.join(", ")),
                });
            }
            options.push(good);
        }
        // equal parts of the schematic need as many parts in the circuit
        for (i, item) in h.inventory.iter().enumerate() {
            let twins: Vec<&str> = (0..options.len())
                .filter(|j| !options[i].is_empty() && options[*j] == options[i])
                .map(|j| h.inventory[j].id.as_str())
                .collect();
            if twins.first() == Some(&item.id.as_str()) && options[i].len() < twins.len() {
                missing.push(format!(
                    "{} need {} parts of the kind {} with the same value; found {}",
                    twins.join(", "),
                    twins.len(),
                    item.kind,
                    options[i].len()
                ));
            }
        }
        if !missing.is_empty() {
            return Err(missing.join("\n"));
        }
        let mut best: Option<(usize, HashMap<&'a str, u32>)> = None;
        let mut tries = 0;
        self.search(&options, 0, &mut best, &mut tries);
        match best {
            Some((_, roles)) => {
                self.roles = roles;
                Ok(())
            }
            None => Err("the circuit has fewer parts than the schematic".into()),
        }
    }

    fn search(
        &mut self,
        options: &[Vec<u32>],
        i: usize,
        best: &mut Option<(usize, HashMap<&'a str, u32>)>,
        tries: &mut u32,
    ) {
        const MAX_TRIES: u32 = 5000;
        let h = self.h;
        let Some(item) = h.inventory.get(i) else {
            *tries += 1;
            let nodes = h.nodes.keys().filter(|n| self.node(n).is_ok()).count();
            let placed = h
                .inventory
                .iter()
                .filter(|i| self.joins(self.roles[&*i.id], &i.between))
                .count();
            let wired = h
                .inventory
                .iter()
                .filter(|i| self.loose_end(self.roles[&*i.id]).is_none())
                .count();
            let score = 4 * (nodes + placed) + wired;
            if best.as_ref().is_none_or(|b| score > b.0) {
                *best = Some((score, self.roles.clone()));
            }
            return;
        };
        for &uid in &options[i] {
            if *tries >= MAX_TRIES || self.roles.values().any(|u| *u == uid) {
                continue;
            }
            self.roles.insert(&item.id, uid);
            self.search(options, i + 1, best, tries);
            self.roles.remove(&*item.id);
        }
    }

    /// An end of a part that leads nowhere, in words.
    fn loose_end(&self, uid: u32) -> Option<String> {
        let kind = self.kind(uid)?;
        let name = self.title(uid);
        if kind == Kind::Switch {
            let common = self.occupied(self.net(uid, "C"), uid);
            return (!common).then(|| format!("{name}: its middle pin is not connected"));
        }
        let (a, b) = terminals(kind)?;
        let open: Vec<&str> = [a, b]
            .into_iter()
            .filter(|p| !self.occupied(self.net(uid, p), uid))
            .collect();
        match (kind, open.as_slice()) {
            (_, []) => None,
            (_, [_, _]) => Some(format!("{name} is not connected to anything")),
            (Kind::Button, _) => Some(format!(
                "{name}: only one side is connected. The pins 1a and 1b are always joined, and so are 2a and 2b; the contact is between the pairs"
            )),
            (Kind::Led, [pin, ..]) => Some(format!("{name}: its {pin} is not connected")),
            (_, [pin, ..]) => Some(format!("{name}: its lead {pin} is not connected")),
        }
    }

    // ----------------------------------------------------------- diagnosis

    /// Conducting paths between nets. `closed`: with every contact closed.
    fn paths(&self, closed: bool, without: Option<u32>) -> Vec<(NetId, NetId)> {
        let mut out = Vec::new();
        for p in &self.sim.project.parts {
            if Some(p.uid) == without {
                continue;
            }
            let Some(def) = self.sim.def(&p.part) else {
                continue;
            };
            let pairs: &[(&str, &str)] = match def.kind {
                Kind::Button if !closed && !self.sim.pressed.contains(&p.uid) => &[],
                Kind::Switch if closed => &[("C", "1"), ("C", "2")],
                Kind::Switch if prop(p, def, "position") == Some("2") => &[("C", "2")],
                Kind::Switch => &[("C", "1")],
                Kind::Pot => &[("1", "W"), ("W", "2")],
                k => &terminals(k).map_or([("", ""); 1], |t| [t]),
            };
            for (a, b) in pairs {
                if let (Some(a), Some(b)) = (self.net(p.uid, a), self.net(p.uid, b)) {
                    out.push((a, b));
                }
            }
        }
        out
    }

    /// Nets with a voltage of their own: rails and pins of the board.
    fn sources(&self) -> HashSet<NetId> {
        let mut s: HashSet<NetId> = self.vcc().into_iter().collect();
        if let Some((board, _)) = self.sim.active_board() {
            let pins = self.pins(board.uid).filter_map(|p| self.net(board.uid, &p));
            s.extend(pins);
        }
        s
    }

    /// Everything that can be reached from a net without passing a rail.
    fn reach(&self, from: NetId, paths: &[(NetId, NetId)]) -> HashSet<NetId> {
        let board = self.sim.active_board().map(|(p, _)| p.uid);
        let stop = [
            self.vcc(),
            self.gnd(),
            board.and_then(|u| self.net(u, "3V3")),
        ];
        let mut seen = HashSet::from([from]);
        let mut todo = vec![from];
        while let Some(n) = todo.pop() {
            if stop.contains(&Some(n)) {
                continue;
            }
            for &(a, b) in paths {
                for (x, y) in [(a, b), (b, a)] {
                    if x == n && seen.insert(y) {
                        todo.push(y);
                    }
                }
            }
        }
        seen
    }

    /// Nothing gives this net a voltage while the contacts are open.
    fn floats(&self, net: NetId) -> bool {
        let seen = self.reach(net, &self.paths(false, None));
        let pins = self.sim.active_board().map(|(p, _)| p.uid);
        // a pin of the board that is an input holds nothing
        let held = |n: &NetId| {
            Some(*n) == self.vcc()
                || Some(*n) == self.gnd()
                || pins.and_then(|u| self.net(u, "3V3")) == Some(*n)
        };
        !seen.iter().any(held)
    }

    /// What a careful look at the board would find. Causes, never the fix.
    fn diagnose(&self) -> Vec<String> {
        let mut out = Vec::new();
        for item in &self.h.inventory {
            let Some(&uid) = self.roles.get(&*item.id) else {
                continue;
            };
            let Some((a, b)) = self.kind(uid).and_then(terminals) else {
                out.extend(self.loose_end(uid));
                continue;
            };
            let id = &item.id;
            if self.net(uid, a) == self.net(uid, b) {
                out.push(format!(
                    "Shorted part: both ends of {id} are in the same net. The five holes of a row are one piece of metal, so the row bridges it"
                ));
                continue;
            }
            if self.kind(uid) == Some(Kind::Led) && self.across(uid) < -0.5 {
                out.push(format!(
                    "Reversed LED: the cathode of {id} is on the positive side. Look at the flat edge and the short lead"
                ));
            }
            if let Some(open) = self.loose_end(uid) {
                out.push(format!("Open circuit: {open}"));
            }
        }
        out.extend(self.rails());
        out.extend(self.broken_loops());
        out
    }

    /// Rails of a breadboard that parts use but nothing feeds.
    fn rails(&self) -> Vec<String> {
        let fed = self.sources();
        let mut out = Vec::new();
        for uid in self.of_kind(Kind::Breadboard) {
            for (pin, name) in [
                ("TP1", "top + rail"),
                ("TN1", "top − rail"),
                ("BP1", "bottom + rail"),
                ("BN1", "bottom − rail"),
            ] {
                let net = self.net(uid, pin);
                let dead = net.is_some_and(|n| !fed.contains(&n)) && net != self.gnd();
                if dead && self.occupied(net, uid) {
                    out.push(format!(
                        "Dead rail: the {name} is used, but nothing connects it to the supply. The rails at the top and at the bottom are not joined inside the board"
                    ));
                }
            }
        }
        out
    }

    fn broken_loops(&self) -> Vec<String> {
        let (paths, sources) = (self.paths(true, None), self.sources());
        let chips: HashSet<NetId> = self
            .sim
            .project
            .parts
            .iter()
            .filter(|p| {
                let kind = self.kind(p.uid);
                kind.is_some_and(|k| {
                    terminals(k).is_none()
                        && !matches!(
                            k,
                            Kind::Mcu
                                | Kind::Supply
                                | Kind::Breadboard
                                | Kind::Probe
                                | Kind::Switch
                                | Kind::Pot
                        )
                })
            })
            .flat_map(|p| self.pins(p.uid).filter_map(|pin| self.net(p.uid, &pin)))
            .collect();
        let (mut no_ground, mut no_source) = (Vec::new(), Vec::new());
        for item in &self.h.inventory {
            let Some(&uid) = self.roles.get(&*item.id) else {
                continue;
            };
            let Some((a, b)) = self.kind(uid).and_then(terminals) else {
                continue;
            };
            let ends = [a, b].map(|p| self.net(uid, p));
            let seen: HashSet<NetId> = ends
                .into_iter()
                .flatten()
                .flat_map(|n| self.reach(n, &paths))
                .collect();
            // a chip on the line can take or give the current
            let chip = seen.iter().any(|n| chips.contains(n));
            let grounded = chip || self.gnd().is_some_and(|g| seen.contains(&g));
            let live = chip
                || seen
                    .iter()
                    .any(|n| sources.contains(n) && Some(*n) != self.gnd());
            match (live, grounded) {
                (true, false) => no_ground.push(&*item.id),
                (false, true) => no_source.push(&*item.id),
                (false, false) => {
                    no_ground.push(&*item.id);
                    no_source.push(&*item.id);
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        if !no_ground.is_empty() {
            out.push(format!(
                "Open circuit: there is no way back to GND from {}. Current needs a closed loop",
                no_ground.join(", ")
            ));
        }
        if !no_source.is_empty() {
            out.push(format!(
                "Open circuit: nothing leads from the supply to {}",
                no_source.join(", ")
            ));
        }
        out
    }

    // -------------------------------------------------------------- safety

    /// The first thing that would make you switch off a real bench.
    fn hazard(&self) -> Option<String> {
        let s = &self.h.safety;
        if s.forbid_rail_short && self.vcc().is_some() && self.vcc() == self.gnd() {
            return Some(
                "Short circuit: the supply's + and − are joined without a part between them".into(),
            );
        }
        if let Some(f) = self.sim.faults.iter().find(|f| f.severe) {
            let hint = if f.message.starts_with("Burnt") {
                ". Nothing in its branch limits the current"
            } else {
                ""
            };
            return Some(format!("{}{hint}", f.message));
        }
        if let Some((uid, ..)) = self.power() {
            let ma = self.amps(uid) * 1e3;
            if ma > s.max_supply_current_ma {
                return Some(format!(
                    "Expected: at most {} from the supply\nMeasured: {}",
                    show(s.max_supply_current_ma * 1e-3, "A"),
                    reading(ma * 1e-3, "A")
                ));
            }
        }
        for p in &self.sim.project.parts {
            if !matches!(self.kind(p.uid), Some(Kind::Resistor | Kind::Led)) {
                continue;
            }
            let mw = (self.across(p.uid) * self.amps(p.uid)).abs() * 1e3;
            if mw > s.max_component_power_mw {
                return Some(format!(
                    "Expected: at most {} in one part\nMeasured: {} in {}",
                    show(s.max_component_power_mw * 1e-3, "W"),
                    reading(mw * 1e-3, "W"),
                    self.title(p.uid)
                ));
            }
        }
        None
    }

    fn set_prop(&mut self, uid: u32, key: &str, value: &str) {
        let mut p = self.sim.project.clone();
        if let Some(part) = p.part_mut(uid) {
            part.props.insert(key.into(), value.into());
        }
        self.sim.set_project(p);
    }
}

/// Four digits, like a multimeter; the solver's leakage reads as zero.
fn reading(v: f64, unit: &str) -> String {
    let v = if v.abs() < 1e-7 { 0.0 } else { v };
    show(format!("{v:.3e}").parse().unwrap_or(v), unit)
}

fn within(v: f64, min: f64, max: f64) -> bool {
    // a value right on the limit must not fail on rounding
    let slack = 1e-4 * min.abs().max(max.abs());
    v >= min - slack && v <= max + slack
}

fn window(name: &str, v: f64, (min, max): (f64, f64), unit: &str, at: &str) -> Check {
    let detail = format!(
        "Expected: {} to {}\nMeasured: {} at {at}",
        show(min, unit),
        show(max, unit),
        reading(v, unit)
    );
    Check::new(name, within(v, min, max), detail)
}

const SAFE: &str = "bench safety: no short, nothing overloaded";

fn safety_fault(what: &str) -> Check {
    Check::new(
        SAFE,
        false,
        format!("*** BENCH SAFETY FAULT: switch the supply off ***\n{what}"),
    )
}

/// Every position of the switches and buttons, as far as that stays small.
fn hazard_in_any_position(b: &Bench) -> Option<String> {
    let mut contacts = b.of_kind(Kind::Button);
    contacts.extend(b.of_kind(Kind::Switch));
    contacts.truncate(5);
    (0..1u32 << contacts.len()).find_map(|state| {
        let mut b = b.fresh();
        for (i, &uid) in contacts.iter().enumerate() {
            let on = state >> i & 1 == 1;
            if b.kind(uid) == Some(Kind::Switch) {
                b.set_prop(uid, "position", if on { "2" } else { "1" });
            } else {
                b.sim.press(uid, on);
            }
        }
        b.sim.reset();
        b.run(SETTLE);
        b.hazard()
    })
}

/// Safety first, then the parts, then the measurements: all without firmware.
fn electrical(h: &Harness, project: &Project) -> Vec<Check> {
    let mut b = Bench::new(h, project);
    let assigned = b.assign();
    if let Some(what) = hazard_in_any_position(&b) {
        return vec![safety_fault(&what)];
    }
    let mut checks = vec![Check::new(SAFE, true, "")];
    b.run(SETTLE);
    let causes = b.diagnose();
    let all_used = "every part of the kit is wired into the circuit";
    if let Err(e) = assigned {
        checks.push(Check::new(all_used, false, e));
        return checks;
    }
    let loose: Vec<String> = h
        .inventory
        .iter()
        .filter_map(|i| b.loose_end(b.roles[&*i.id]))
        .collect();
    checks.push(Check::new(all_used, loose.is_empty(), loose.join("\n")));
    for i in &h.inventory {
        if let [x, y] = i.between.as_slice() {
            let ok = b.joins(b.roles[&*i.id], &i.between);
            let detail = format!("{} has to join {x} and {y}", i.id);
            checks.push(Check::new(
                format!("{} sits between {x} and {y}", i.id),
                ok,
                detail,
            ));
        }
    }
    for c in &h.checks {
        checks.extend(b.fresh().measure(c));
    }
    explain(&mut checks, &causes);
    checks
}

/// The likely causes, once, under the first check that failed.
fn explain(checks: &mut [Check], causes: &[String]) {
    if causes.is_empty() {
        return;
    }
    if let Some(c) = checks.iter_mut().find(|c| !c.ok) {
        for cause in causes {
            if cause
                .split(": ")
                .last()
                .is_some_and(|what| c.detail.contains(what))
            {
                continue;
            }
            c.detail.push_str(&format!("\nLikely cause: {cause}"));
        }
        c.detail = c.detail.trim_start().to_string();
    }
}

impl Bench<'_> {
    /// A measurement on the circuit alone; `None` for the firmware's checks.
    fn measure(&mut self, c: &Probe) -> Option<Check> {
        self.try_measure(c)
            .unwrap_or_else(|e| Some(Check::new(&c.name, false, e)))
    }

    fn try_measure(&mut self, c: &Probe) -> Result<Option<Check>, String> {
        let name = &c.name;
        Ok(Some(match &c.kind {
            ProbeKind::ComponentCurrent {
                at,
                min_ma,
                max_ma,
                sum_of,
            } => {
                self.run(SETTLE);
                let got = self.amps(self.roles[&**at]);
                let sum: f64 = sum_of.iter().map(|p| self.amps(self.roles[&**p])).sum();
                if !sum_of.is_empty() && !units::close(got, sum, 0.01) {
                    let detail = format!(
                        "Expected: {} = {}, the sum of {}\nMeasured: {} at {at}",
                        at,
                        reading(sum, "A"),
                        sum_of.join(" and "),
                        reading(got, "A")
                    );
                    return Ok(Some(Check::new(name, false, detail)));
                }
                window(name, got, (min_ma * 1e-3, max_ma * 1e-3), "A", at)
            }
            ProbeKind::ComponentVoltage { at, min_v, max_v } => {
                self.run(SETTLE);
                let got = self.across(self.roles[&**at]).abs();
                window(name, got, (*min_v, *max_v), "V", at)
            }
            ProbeKind::NodeVoltage { node, min_v, max_v } => {
                self.run(SETTLE);
                let net = self.node(node)?;
                let mut c = window(name, self.volts(Some(net)), (*min_v, *max_v), "V", node);
                self.note_floating(&mut c, node, net);
                c
            }
            ProbeKind::Continuity { from, to } => {
                let (a, b) = (self.node(from)?, self.node(to)?);
                let detail =
                    format!("Expected: {from} and {to} are joined\nMeasured: no continuity");
                Check::new(name, a == b, detail)
            }
            ProbeKind::ButtonTransition {
                button,
                node,
                released_v,
                pressed_v,
                within_v,
            } => {
                self.run(SETTLE);
                let net = self.node(node)?;
                let uid = self.roles[&**button];
                let mut got = Vec::new();
                for (state, down, want) in [
                    ("before", None, released_v),
                    ("pressed", Some(true), pressed_v),
                    ("released again", Some(false), released_v),
                ] {
                    if let Some(down) = down {
                        self.sim.press(uid, down);
                        self.run(SETTLE);
                    }
                    got.push((state, self.volts(Some(net)), *want));
                }
                let line = |f: &dyn Fn(&(&str, f64, f64)) -> f64| {
                    let v: Vec<String> = got
                        .iter()
                        .map(|g| format!("{} {}", g.0, reading(f(g), "V")))
                        .collect();
                    v.join(", ")
                };
                let ok = got.iter().all(|g| (g.1 - g.2).abs() <= *within_v);
                let detail = format!(
                    "Expected: {}\nMeasured: {} at {node}",
                    line(&|g| g.2),
                    line(&|g| g.1)
                );
                let mut c = Check::new(name, ok, detail);
                self.note_floating(&mut c, node, net);
                c
            }
            ProbeKind::RcTimeConstant {
                node,
                switch,
                tau_ms,
                tolerance,
                final_v,
                discharges,
            } => {
                let net = self.node(node)?;
                let want = (tau_ms * 1e-3, *final_v);
                // which throw is the supply is up to the student
                let runs = ["1", "2"].map(|on| self.step_response(net, switch, on, want.0));
                let best = &runs[(runs[1].last > runs[0].last) as usize];
                let tau_ok = best
                    .tau
                    .is_some_and(|t| units::close(t, want.0, *tolerance));
                let end_ok = units::close(best.last, *final_v, 0.03);
                let empty_ok = !discharges || best.emptied < 0.05 * final_v;
                let detail = if !end_ok {
                    format!(
                        "Expected: {node} ends at {}\nMeasured: {}",
                        show(*final_v, "V"),
                        reading(best.last, "V")
                    )
                } else if !tau_ok {
                    format!(
                        "Expected: 63.2 % of the final voltage after {} ±{} %\nMeasured: {}",
                        show(want.0, "s"),
                        tolerance * 100.0,
                        best.tau.map_or("never".into(), |t| reading(t, "s"))
                    )
                } else {
                    format!(
                        "Expected: {node} falls to 0 V when {switch} is moved back\nMeasured: {}",
                        reading(best.emptied, "V")
                    )
                };
                Check::new(name, tau_ok && end_ok && empty_ok, detail)
            }
            ProbeKind::WaveformCheck { .. } if self.h.firmware.is_some() => return Ok(None),
            ProbeKind::WaveformCheck { node, .. } => {
                let net = self.node(node)?;
                self.clip_probe(net);
                self.waveform(c)
            }
            ProbeKind::CoSimCheck(_) => return Ok(None),
        }))
    }

    fn note_floating(&self, c: &mut Check, node: &str, net: NetId) {
        if !c.ok && self.floats(net) {
            c.detail.push_str(&format!(
                "\nLikely cause: Floating input: with the contacts open, no resistor ties {node} to a rail. On a real board it would read noise"
            ));
        }
    }

    fn step_response(&self, net: NetId, switch: &str, on: &str, tau: f64) -> Step {
        let mut b = self.fresh();
        let uid = b.roles[switch];
        let off = if on == "1" { "2" } else { "1" };
        b.set_prop(uid, "position", off);
        b.sim.reset();
        b.run(tau / 100.0);
        b.set_prop(uid, "position", on);
        let start = b.sim.time;
        let mut trace = vec![(0.0, b.volts(Some(net)))];
        // until the curve is flat: a wrong part takes longer than planned
        for i in 1..=5000 {
            b.run(tau / 200.0);
            let v = b.volts(Some(net));
            trace.push((b.sim.time - start, v));
            let before = trace[trace.len().saturating_sub(100)].1;
            if i >= 1000 && (v - before).abs() < 0.0005 * v.abs() {
                break;
            }
        }
        b.set_prop(uid, "position", off);
        b.run(tau * 7.0);
        Step {
            tau: wave::time_constant(&trace),
            last: trace.last().map_or(0.0, |p| p.1),
            emptied: b.volts(Some(net)),
        }
    }

    /// Replace the student's scope probes by one on `net`.
    fn clip_probe(&mut self, net: NetId) {
        let Some(at) = self
            .sim
            .netlist
            .nets
            .get(net)
            .and_then(|n| n.first())
            .cloned()
        else {
            return;
        };
        let mut p = self.sim.project.clone();
        for uid in self.of_kind(Kind::Probe) {
            p.remove_part(uid);
        }
        let (uid, wire) = (p.uid(), p.uid());
        p.parts.push(Placed {
            uid,
            part: "scope-probe".into(),
            // far from everything it could touch
            x: -10_000.0,
            ..Default::default()
        });
        p.wires.push(Wire {
            uid: wire,
            a: PinRef {
                uid,
                pin: "tip".into(),
            },
            b: at,
            bends: Vec::new(),
            color: WireColor::Yellow,
        });
        self.sim.set_project(p);
        self.sim.take_probes();
    }

    /// Measure like an oscilloscope what the clipped probe sees.
    fn waveform(&mut self, c: &Probe) -> Check {
        let ProbeKind::WaveformCheck {
            node,
            run_ms,
            hz,
            duty,
            vpp,
            tolerance,
        } = &c.kind
        else {
            return Check::new(&c.name, false, "not a waveform");
        };
        self.sim.take_probes();
        self.run(run_ms * 1e-3);
        let trace: Vec<(f64, f64)> = self
            .sim
            .take_probes()
            .iter()
            .filter_map(|s| Some((s.t, s.volts[0]? as f64)))
            .collect();
        let got_vpp = wave::peak_to_peak(&trace);
        let got_hz = wave::period(&trace).map(|p| 1.0 / p);
        let got_duty = wave::duty(&trace).map(|d| d * 100.0);
        let ok = units::close(got_vpp, *vpp, *tolerance)
            && got_hz.is_some_and(|v| units::close(v, *hz, *tolerance))
            && got_duty.is_some_and(|v| (v - duty).abs() <= tolerance * 100.0);
        let seen = match (got_hz, got_duty) {
            (Some(f), Some(d)) => format!("{}, {d:.1} % duty", reading(f, "Hz")),
            _ => "no repeating signal".into(),
        };
        let detail = format!(
            "Expected: {}, {duty} % duty, {} peak to peak\nMeasured: {seen}, {} peak to peak at {node}",
            show(*hz, "Hz"),
            show(*vpp, "V"),
            reading(got_vpp, "V")
        );
        Check::new(&c.name, ok, detail)
    }
}

struct Step {
    tau: Option<f64>,
    last: f64,
    emptied: f64,
}

// ------------------------------------------------------------ co-simulation

/// The student's firmware in the board of the student's circuit.
fn co_simulate(h: &Harness, project: &Project, elf: &[u8]) -> Result<Vec<Check>, Error> {
    let mut b = Bench::new(h, project);
    b.assign().map_err(Error::Student)?;
    let image = lowlvl_sim_core::avr::load::parse_elf(elf).map_err(Error::Student)?;
    b.sim.load(Firmware::Image(image)).map_err(Error::Student)?;
    let mut checks = Vec::new();
    let mut serial: Vec<u8> = Vec::new();
    for c in &h.checks {
        match &c.kind {
            ProbeKind::WaveformCheck { node, .. } => match b.node(node) {
                Ok(net) => {
                    b.clip_probe(net);
                    let check = b.waveform(c);
                    checks.push(check);
                }
                Err(e) => checks.push(Check::new(&c.name, false, e)),
            },
            ProbeKind::CoSimCheck(s) => b.co_step(&c.name, s, &mut serial, &mut checks),
            _ => continue,
        }
        if let Some(what) = b.hazard() {
            checks.push(safety_fault(&what));
            break;
        }
        if !b.sim.running {
            let why: Vec<&str> = b.sim.faults.iter().map(|f| f.message.as_str()).collect();
            checks.push(Check::new(
                "the program keeps running",
                false,
                why.join("; "),
            ));
            break;
        }
    }
    Ok(checks)
}

impl Bench<'_> {
    fn co_step(&mut self, name: &str, s: &CoSim, serial: &mut Vec<u8>, checks: &mut Vec<Check>) {
        if s.clear {
            serial.clear();
        }
        for (part, down) in [(&s.press, true), (&s.release, false)] {
            let Some(part) = part else { continue };
            let uid = self.roles[&**part];
            for _ in 0..s.bounces {
                for state in [down, !down] {
                    self.sim.press(uid, state);
                    self.run(0.001);
                }
            }
            self.sim.press(uid, down);
        }
        if let Some(set) = &s.set {
            self.set_prop(self.roles[&*set.part], &set.prop, &set.value);
        }
        let end = self.sim.time + s.run_ms * 1e-3;
        let mut trace = Vec::new();
        while self.sim.running && self.sim.time < end - 1e-9 {
            self.sim.advance((end - self.sim.time).min(0.001));
            if let Some(b) = &s.blink {
                trace.push((self.sim.time, self.amps(self.roles[&*b.at])));
            }
            if self.sim.faults.iter().any(|f| f.severe) {
                break;
            }
        }
        serial.extend(self.sim.take_serial());
        let text = String::from_utf8_lossy(serial).replace('\r', "");
        let sent = {
            let skip = text.chars().count().saturating_sub(200);
            let tail: String = text.chars().skip(skip).collect();
            if tail.is_empty() {
                "nothing".to_string()
            } else {
                format!("{tail:?}")
            }
        };
        for (want, exact) in [(&s.serial_contains, false), (&s.serial_equals, true)] {
            if let Some(want) = want {
                let ok = if exact {
                    text == *want
                } else {
                    text.contains(want.as_str())
                };
                let how = if exact { "exactly " } else { "" };
                let detail =
                    format!("Expected: {how}{want:?} on the serial port\nMeasured: {sent}");
                checks.push(Check::new(name, ok, detail));
            }
        }
        if let Some(w) = &s.node {
            checks.push(match self.node(&w.at) {
                Ok(net) => window(name, self.volts(Some(net)), (w.min, w.max), "V", &w.at),
                Err(e) => Check::new(name, false, e),
            });
        }
        if let Some(w) = &s.current {
            let got = self.amps(self.roles[&*w.at]);
            let range = (w.min * 1e-3, w.max * 1e-3);
            checks.push(window(name, got, range, "A", &w.at));
        }
        if let Some(r) = &s.i2c_register {
            let got = self.sim.avr().and_then(|cpu| {
                let chip = cpu.i2c().iter().find(|d| d.address() == r.address)?;
                let chip = chip.as_any().downcast_ref::<RegisterDevice>()?;
                chip.regs.get(r.register as usize).copied()
            });
            let detail = format!(
                "Expected: {:#04x} in register {:#04x}
Measured: {}",
                r.value,
                r.register,
                got.map_or("no chip at this address".into(), |v| format!("{v:#04x}"))
            );
            checks.push(Check::new(name, got == Some(r.value), detail));
        }
        if let Some(b) = &s.blink {
            let got = wave::period(&trace).map(|p| 1.0 / p);
            let detail = format!(
                "Expected: {} blinks at {} ±{} %\nMeasured: {}",
                b.at,
                show(b.hz, "Hz"),
                b.tolerance * 100.0,
                got.map_or("no blinking".into(), |f| reading(f, "Hz"))
            );
            let ok = got.is_some_and(|f| units::close(f, b.hz, b.tolerance));
            checks.push(Check::new(name, ok, detail));
        }
    }
}

#[cfg(test)]
mod tests;
