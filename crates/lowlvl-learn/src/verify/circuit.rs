// SPDX-License-Identifier: Apache-2.0
//! Circuits, solved by lowlvl-sim's own engine. Two input formats:
//!
//! - `*.cir`: a small text netlist, one part per line (`R1 in out 1k`).
//! - `*.lsim`: a breadboard saved by lowlvl-sim.

use super::{Check, Context, Error, wave};
use crate::units;
use lowlvl_sim_core::circuit::{Circuit, Element, Node, Solution};
use lowlvl_sim_core::part::catalog;
use lowlvl_sim_core::project::{Project, prop};
use lowlvl_sim_core::sim::Sim;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harness {
    file: String,
    /// Simulated time after switching on. 0 = the settled DC state.
    #[serde(default)]
    run_ms: f64,
    #[serde(default)]
    parts: Vec<PartCount>,
    expect: Vec<Expect>,
}

/// How many parts of a kind the circuit has to have, so that the answer is
/// a circuit and not a single voltage source.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartCount {
    /// `R`, `C`, `D`, `V` in a netlist; a part id such as `resistor` in .lsim.
    kind: String,
    min: usize,
    #[serde(default = "no_limit")]
    max: usize,
    /// The only values allowed (netlist only), e.g. standard resistors.
    #[serde(default)]
    values: Vec<f64>,
}

fn no_limit() -> usize {
    usize::MAX
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    name: String,
    quantity: Quantity,
    /// A node (`out`) or part (`R1`) of a netlist; in .lsim a scope channel
    /// (`ch1`) or a part and pin (`led.anode`; just `led` for its current).
    at: String,
    /// Voltage and current: when to read them (default: at the end).
    at_ms: Option<f64>,
    value: Option<f64>,
    #[serde(default = "five_percent")]
    tolerance: f64,
    min: Option<f64>,
    max: Option<f64>,
}

fn five_percent() -> f64 {
    0.05
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Quantity {
    Volts,
    /// Magnitude of the current.
    Amps,
    RiseTime,
    Period,
    Frequency,
    /// Percent.
    Duty,
}

impl Quantity {
    fn unit(self) -> &'static str {
        match self {
            Quantity::Volts => "V",
            Quantity::Amps => "A",
            Quantity::RiseTime | Quantity::Period => "s",
            Quantity::Frequency => "Hz",
            Quantity::Duty => "%",
        }
    }
}

pub fn validate(h: &Harness) -> Result<(), String> {
    if !h.file.ends_with(".cir") && !h.file.ends_with(".lsim") {
        return Err("file must end in .cir or .lsim".into());
    }
    if h.expect.is_empty() {
        return Err("no [[test_harness.expect]]".into());
    }
    for e in &h.expect {
        if e.value.is_none() && e.min.is_none() && e.max.is_none() {
            return Err(format!("{}: needs value, min or max", e.name));
        }
        if !matches!(e.quantity, Quantity::Volts | Quantity::Amps) && h.run_ms <= 0.0 {
            return Err(format!("{}: needs run_ms", e.name));
        }
    }
    Ok(())
}

pub fn run(ctx: &Context, h: &Harness) -> Result<Vec<Check>, Error> {
    let src = ctx.read(&h.file)?;
    let named = |e: String| Error::Student(format!("{}: {e}", h.file));
    if h.file.ends_with(".cir") {
        let net = Netlist::parse(&src).map_err(named)?;
        netlist_checks(h, net).map_err(named)
    } else {
        let project = Project::parse(&src).map_err(named)?;
        board_checks(h, project).map_err(named)
    }
}

/// The solver's tiny leakage must not fail an answer right on a limit.
const SLACK: f64 = 1e-4;

/// Sampled traces of every `expect`, in order.
type Traces = Vec<Vec<(f64, f64)>>;

fn judge(h: &Harness, traces: &Traces) -> Vec<Check> {
    h.expect
        .iter()
        .zip(traces)
        .map(|(e, w)| {
            let at = e.at_ms.map_or(f64::INFINITY, |ms| ms * 1e-3);
            let got = match e.quantity {
                Quantity::Volts | Quantity::Amps => w
                    .iter()
                    .find(|p| p.0 >= at - 1e-12)
                    .or(w.last())
                    .map(|p| p.1),
                Quantity::RiseTime => wave::rise_time(w),
                Quantity::Period => wave::period(w),
                Quantity::Frequency => wave::period(w).map(|p| 1.0 / p),
                Quantity::Duty => wave::duty(w).map(|d| d * 100.0),
            };
            let unit = e.quantity.unit();
            let Some(got) = got else {
                return Check::new(&e.name, false, format!("no such signal at {}", e.at));
            };
            let show = |v| units::show(v, unit);
            let ok = e.value.is_none_or(|v| units::close(got, v, e.tolerance))
                && e.min.is_none_or(|v| got >= v - SLACK * v.abs())
                && e.max.is_none_or(|v| got <= v + SLACK * v.abs());
            let want = match (e.value, e.min, e.max) {
                (Some(v), ..) => format!("{} ±{} %", show(v), e.tolerance * 100.0),
                (_, Some(a), Some(b)) => format!("{} to {}", show(a), show(b)),
                (_, Some(a), _) => format!("at least {}", show(a)),
                (_, _, b) => format!("at most {}", show(b.unwrap_or_default())),
            };
            Check::new(
                &e.name,
                ok,
                format!(
                    "measured {} at {}, expected {want}",
                    show(rounded(got)),
                    e.at
                ),
            )
        })
        .collect()
}

/// Four digits, like a multimeter.
fn rounded(v: f64) -> f64 {
    format!("{v:.3e}").parse().unwrap_or(v)
}

fn count_check(p: &PartCount, n: usize) -> Option<Check> {
    let ok = (p.min..=p.max).contains(&n);
    (!ok).then(|| {
        let want = if p.max == usize::MAX {
            format!("at least {}", p.min)
        } else if p.max == p.min {
            format!("exactly {}", p.min)
        } else {
            format!("{} to {}", p.min, p.max)
        };
        Check::new(
            format!("the circuit uses the right parts ({})", p.kind),
            false,
            format!("found {n}, expected {want}"),
        )
    })
}

// ------------------------------------------------------------ text netlist

#[derive(Debug)]
struct Netlist {
    names: Vec<String>,
    values: Vec<f64>,
    elements: Vec<Element>,
    nodes: HashMap<String, usize>,
}

impl Netlist {
    fn parse(src: &str) -> Result<Self, String> {
        let mut n = Self {
            names: Vec::new(),
            values: Vec::new(),
            elements: Vec::new(),
            nodes: HashMap::new(),
        };
        for (i, line) in src.lines().enumerate() {
            let line = line.split([';', '#', '*']).next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.eq_ignore_ascii_case(".end") {
                break;
            }
            n.line(line).map_err(|e| format!("line {}: {e}", i + 1))?;
        }
        if n.elements.is_empty() {
            return Err("the netlist has no parts yet".into());
        }
        if n.elements.len() > 200 {
            return Err("more than 200 parts".into());
        }
        Ok(n)
    }

    fn node(&mut self, name: &str) -> Node {
        let name = name.to_ascii_lowercase();
        if name == "0" || name == "gnd" {
            return None;
        }
        let next = self.nodes.len();
        Some(*self.nodes.entry(name).or_insert(next))
    }

    fn line(&mut self, line: &str) -> Result<(), String> {
        let f: Vec<&str> = line.split_whitespace().collect();
        let name = f[0].to_ascii_uppercase();
        if self.names.contains(&name) {
            return Err(format!("{name} is used twice"));
        }
        let kind = name.chars().next().unwrap_or(' ');
        if !"RCVD".contains(kind) {
            return Err(format!(
                "{name}: parts start with R (resistor), C (capacitor), V (source) or D (LED or diode)"
            ));
        }
        let [_, a, b, rest @ ..] = f.as_slice() else {
            return Err(format!("{name} needs two nodes and a value"));
        };
        let (a, b) = (self.node(a), self.node(b));
        let value = match rest {
            [v] if v.contains("TODO") => return Err(format!("{name} still says {v}")),
            [v] => units::component(v.strip_prefix("vf=").unwrap_or(v))?,
            [] if kind == 'D' => 2.0,
            _ => return Err(format!("{name} needs two nodes and one value")),
        };
        if kind != 'V' && value <= 0.0 {
            return Err(format!("{name}: the value must be positive"));
        }
        self.elements.push(match kind {
            'R' => Element::Resistor { a, b, ohms: value },
            'C' => Element::Capacitor {
                a,
                b,
                farads: value,
            },
            'V' => Element::Source {
                p: a,
                n: b,
                volts: value,
            },
            // anode first; the value is the forward voltage
            _ => Element::Diode {
                a,
                k: b,
                vf: value,
                rs: 5.0,
            },
        });
        self.names.push(name);
        self.values.push(value);
        Ok(())
    }
}

fn netlist_checks(h: &Harness, net: Netlist) -> Result<Vec<Check>, String> {
    let mut checks = Vec::new();
    for p in &h.parts {
        let of_kind = |n: &&String| n.starts_with(p.kind.as_str());
        checks.extend(count_check(p, net.names.iter().filter(of_kind).count()));
        for (name, v) in net.names.iter().zip(&net.values) {
            let allowed =
                p.values.is_empty() || p.values.iter().any(|a| units::close(*v, *a, 1e-6));
            if of_kind(&name) && !allowed {
                let list: Vec<String> = p.values.iter().map(|v| units::show(*v, "")).collect();
                checks.push(Check::new(
                    format!("{name} has a value from the parts drawer"),
                    false,
                    format!("{} is not one of {}", units::show(*v, ""), list.join(", ")),
                ));
            }
        }
    }
    enum At {
        Node(Node),
        Part(usize),
    }
    let mut targets = Vec::new();
    for e in &h.expect {
        targets.push(if e.quantity == Quantity::Amps {
            let name = e.at.to_ascii_uppercase();
            let i = net.names.iter().position(|n| *n == name);
            At::Part(i.ok_or(format!("there is no part named {name}"))?)
        } else {
            let i = net.nodes.get(&e.at.to_ascii_lowercase());
            At::Node(Some(*i.ok_or(format!("there is no node named {}", e.at))?))
        });
    }
    let keys: Vec<_> = net
        .names
        .iter()
        .map(|n| (0, n.clone(), String::new()))
        .collect();
    let mut c = Circuit::default();
    c.update(net.nodes.len(), net.elements, &keys);
    let mut traces: Traces = vec![Vec::new(); h.expect.len()];
    let mut record = |t: f64, s: &Solution| {
        for (trace, at) in traces.iter_mut().zip(&targets) {
            trace.push((
                t,
                match at {
                    At::Node(n) => s.v(*n),
                    At::Part(i) => s.amps.get(*i).copied().unwrap_or(0.0).abs(),
                },
            ));
        }
    };
    if h.run_ms > 0.0 {
        const STEPS: usize = 4000;
        let dt = h.run_ms * 1e-3 / STEPS as f64;
        for k in 1..=STEPS {
            let s = c.solve(Some(dt))?;
            c.commit(&s);
            record(k as f64 * dt, &s);
        }
    } else {
        let s = c.solve(None)?;
        record(0.0, &s);
    }
    checks.extend(judge(h, &traces));
    Ok(checks)
}

// ---------------------------------------------------------- .lsim breadboard

/// What `at` names on a breadboard.
enum Spot {
    Pin(u32, String),
    Part(u32),
}

/// `ch1`, `led.anode`, `led`, `#7.anode`.
fn spot(sim: &Sim, at: &str) -> Result<Spot, String> {
    let parts = &sim.project.parts;
    if let Some(ch) = at.strip_prefix("ch") {
        let probe = parts.iter().find(|p| {
            p.part == "scope-probe"
                && sim
                    .def(&p.part)
                    .is_some_and(|d| prop(p, d, "channel") == Some(ch))
        });
        return match probe {
            Some(p) => Ok(Spot::Pin(p.uid, "tip".into())),
            None => Err(format!("place a scope probe on channel {ch} first")),
        };
    }
    let (part, pin) = match at.split_once('.') {
        Some((p, pin)) => (p, Some(pin)),
        None => (at, None),
    };
    let uid = parts
        .iter()
        .find(|p| match part.strip_prefix('#') {
            Some(uid) => uid.parse() == Ok(p.uid),
            None => p.part == part,
        })
        .ok_or(format!("the circuit has no {part}"))?
        .uid;
    Ok(match pin {
        Some(pin) => Spot::Pin(uid, pin.into()),
        None => Spot::Part(uid),
    })
}

fn board_checks(h: &Harness, project: Project) -> Result<Vec<Check>, String> {
    let mut checks = Vec::new();
    for p in &h.parts {
        let n = project.parts.iter().filter(|q| q.part == p.kind).count();
        checks.extend(count_check(p, n));
    }
    let mut sim = Sim::new(catalog());
    sim.open(project);
    sim.running = true;
    let spots: Vec<Spot> = h
        .expect
        .iter()
        .map(|e| spot(&sim, &e.at))
        .collect::<Result<_, _>>()?;
    let mut traces: Traces = vec![Vec::new(); spots.len()];
    let ms = h.run_ms.max(1.0);
    let steps = (ms * 10.0).clamp(100.0, 5000.0) as usize;
    for _ in 0..steps {
        sim.advance(ms * 1e-3 / steps as f64);
        for (trace, s) in traces.iter_mut().zip(&spots) {
            let v = match s {
                Spot::Pin(uid, pin) => sim
                    .netlist
                    .net(*uid, pin)
                    .and_then(|n| sim.net_volts.get(n))
                    .copied(),
                Spot::Part(uid) => sim.states.get(uid).map(|s| s.amps.abs()),
            };
            if let Some(v) = v {
                trace.push((sim.time, v as f64));
            }
        }
    }
    let faults: Vec<&str> = sim
        .faults
        .iter()
        .filter(|f| f.severe)
        .map(|f| f.message.as_str())
        .collect();
    checks.push(Check::new(
        "nothing burns or shorts",
        faults.is_empty(),
        faults.join("; "),
    ));
    checks.extend(judge(h, &traces));
    Ok(checks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(harness: &str, cir: &str) -> Result<Vec<Check>, String> {
        let h: Harness = toml::from_str(harness).unwrap();
        validate(&h).unwrap();
        netlist_checks(&h, Netlist::parse(cir)?)
    }

    #[test]
    fn dc_and_transient_netlists() {
        let dc = "file='a.cir'\n[[expect]]\nname='out'\nquantity='volts'\nat='out'\nvalue=3.3\n\
                  [[expect]]\nname='i'\nquantity='amps'\nat='R1'\nmax=0.001";
        let good = check(dc, "V1 in 0 5V\nR1 in out 1.7k ; top\nR2 out gnd 3.3k\n").unwrap();
        assert!(good.iter().all(|c| c.ok), "{good:?}");
        let bad = check(dc, "V1 in 0 5\nR1 in out 1k\nR2 out 0 1k").unwrap();
        assert!(bad.iter().all(|c| !c.ok));
        assert!(bad[0].detail.contains("2.5 V"), "{:?}", bad[0]);

        let rc = "file='a.cir'\nrun_ms=10\n[[expect]]\nname='rise'\nquantity='rise_time'\nat='out'\nvalue=2.197e-3\ntolerance=0.01\n\
                  [[expect]]\nname='tau'\nquantity='volts'\nat='out'\nat_ms=1\nvalue=3.16\ntolerance=0.01";
        let r = check(rc, "V1 in 0 5\nR1 in out 1k\nC1 out 0 1u").unwrap();
        assert!(r.iter().all(|c| c.ok), "{r:?}");
    }

    #[test]
    fn netlist_mistakes_are_explained() {
        for (src, what) in [
            ("", "no parts"),
            ("Q1 a b 5", "parts start with"),
            ("R1 a", "two nodes"),
            ("R1 a b TODO", "TODO"),
            ("R1 a b 1k\nR1 b 0 1k", "used twice"),
            ("R1 a b -5", "positive"),
            ("R1 a b", "one value"),
        ] {
            let e = Netlist::parse(src).unwrap_err();
            assert!(e.contains(what), "{src:?}: {e}");
        }
        let h = "file='a.cir'\n[[parts]]\nkind='R'\nmin=2\nvalues=[1000]\n[[expect]]\nname='x'\nquantity='volts'\nat='out'\nvalue=5";
        let c = check(h, "V1 out 0 5\nR1 out 0 1.5k").unwrap();
        assert_eq!(c.iter().filter(|c| !c.ok).count(), 2, "{c:?}");
        assert!(check(h, "V1 a 0 5").unwrap_err().contains("node named out"));
    }
}
