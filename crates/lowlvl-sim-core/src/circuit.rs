// SPDX-License-Identifier: Apache-2.0
//! Modified Nodal Analysis: resistors, voltage sources, Norton drivers,
//! piecewise-linear diodes (LEDs) and capacitors (backward-Euler companion
//! models), solved by Gaussian elimination with partial pivoting.
//!
//! Node `None` is ground. Diode states are iterated until consistent; the
//! matrix is tiny (one row per net), so a solve takes microseconds.

use std::collections::HashMap;

/// Conductance added from every node to ground so floating nets solve.
const GMIN: f64 = 1e-12;
/// Conductance of an "off" diode.
const G_OFF: f64 = 1e-9;
/// Conductance of a capacitor holding its charge in an instant solve: stiff
/// against logic-level loads, yet a few volts of mismatch stay below the
/// supplies' short-circuit limit.
const G_HOLD: f64 = 0.2;
/// Capacitor leakage relative to its companion conductance; keeps a
/// capacitor between two floating nets solvable (GMIN alone would vanish
/// in rounding).
const CAP_LEAK: f64 = 1e-12;
const MAX_DIODE_ITERS: usize = 40;

pub type Node = Option<usize>;

#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Resistor {
        a: Node,
        b: Node,
        ohms: f64,
    },
    /// Ideal source: `V(p) - V(n) = volts`.
    Source {
        p: Node,
        n: Node,
        volts: f64,
    },
    /// A driver: `volts` behind `ohms` into `node` (a GPIO output, a pull-up).
    Driver {
        node: Node,
        volts: f64,
        ohms: f64,
    },
    /// Piecewise-linear diode: off below `vf`, then `vf` + `I·rs`.
    Diode {
        a: Node,
        k: Node,
        vf: f64,
        rs: f64,
    },
    Capacitor {
        a: Node,
        b: Node,
        farads: f64,
    },
}

/// What identifies an element across rebuilds: its part and two pins.
pub type Key = (u32, String, String);

/// Solver state that persists between steps (diode states, capacitor voltages).
#[derive(Debug, Clone, Default)]
pub struct Circuit {
    pub nodes: usize,
    pub elements: Vec<Element>,
    keys: Vec<Key>,
    diode_on: Vec<bool>,
    /// Voltage of each capacitor; `None` until time has passed for it.
    cap_v: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Solution {
    pub volts: Vec<f64>,
    /// Current through each element, from its first to its second terminal
    /// (for sources: out of `p` into the circuit; for drivers: into `node`).
    pub amps: Vec<f64>,
}

impl Solution {
    pub fn v(&self, n: Node) -> f64 {
        n.map(|i| self.volts.get(i).copied().unwrap_or(0.0))
            .unwrap_or(0.0)
    }
}

impl Circuit {
    /// Replace the elements. Diode states and capacitor charges follow
    /// their element by key, so a button press, a burned-out LED or an edit
    /// elsewhere never moves a charge to another part.
    pub fn update(&mut self, nodes: usize, elements: Vec<Element>, keys: &[Key]) {
        debug_assert_eq!(elements.len(), keys.len());
        if self.keys != keys {
            let old: HashMap<&Key, usize> =
                self.keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
            let from: Vec<Option<usize>> = keys.iter().map(|k| old.get(k).copied()).collect();
            self.diode_on = from
                .iter()
                .map(|i| i.is_some_and(|i| self.diode_on[i]))
                .collect();
            self.cap_v = from.iter().map(|i| i.and_then(|i| self.cap_v[i])).collect();
            self.keys = keys.to_vec();
        }
        self.nodes = nodes;
        self.elements = elements;
    }

    /// Discharge every capacitor (power-on reset).
    pub fn discharge(&mut self) {
        self.cap_v.fill(None);
        self.diode_on.fill(false);
    }

    pub fn has_reactive(&self) -> bool {
        self.elements
            .iter()
            .any(|e| matches!(e, Element::Capacitor { .. }))
    }

    /// Solve. `dt` = time step for capacitors. `None` = this instant: charged
    /// capacitors hold their voltage, new ones are open (DC steady state).
    /// Nothing is stored until [`commit`](Self::commit).
    pub fn solve(&mut self, dt: Option<f64>) -> Result<Solution, String> {
        let mut last = None;
        for _ in 0..MAX_DIODE_ITERS {
            let sol = self.solve_linear(dt)?;
            let mut changed = false;
            for (i, e) in self.elements.iter().enumerate() {
                if let Element::Diode { a, k, vf, .. } = *e {
                    let vd = sol.v(a) - sol.v(k);
                    let on = self.diode_on[i];
                    if on && sol.amps[i] < 0.0 {
                        self.diode_on[i] = false;
                        changed = true;
                    } else if !on && vd > vf + 1e-9 {
                        self.diode_on[i] = true;
                        changed = true;
                    }
                }
            }
            last = Some(sol);
            if !changed {
                break;
            }
        }
        last.ok_or_else(|| "no solution".into())
    }

    /// Time has passed: the capacitors now hold the voltages of `sol`.
    pub fn commit(&mut self, sol: &Solution) {
        for (i, e) in self.elements.iter().enumerate() {
            if let Element::Capacitor { a, b, .. } = *e {
                self.cap_v[i] = Some(sol.v(a) - sol.v(b));
            }
        }
    }

    /// A capacitor's companion model: (conductance, voltage it holds).
    fn companion(&self, i: usize, farads: f64, dt: Option<f64>) -> (f64, f64) {
        match (dt, self.cap_v[i]) {
            (Some(dt), v) => (farads / dt, v.unwrap_or(0.0)),
            (None, Some(v)) => (G_HOLD, v),
            (None, None) => (G_OFF, 0.0),
        }
    }

    fn solve_linear(&self, dt: Option<f64>) -> Result<Solution, String> {
        let n = self.nodes;
        let sources: Vec<usize> = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e, Element::Source { .. }))
            .map(|(i, _)| i)
            .collect();
        let size = n + sources.len();
        let mut m = vec![0.0f64; size * size];
        let mut rhs = vec![0.0f64; size];
        let idx = |r: usize, c: usize| r * size + c;
        for i in 0..n {
            m[idx(i, i)] += GMIN;
        }
        let stamp_g = |m: &mut Vec<f64>, a: Node, b: Node, g: f64| {
            if let Some(a) = a {
                m[idx(a, a)] += g;
            }
            if let Some(b) = b {
                m[idx(b, b)] += g;
            }
            if let (Some(a), Some(b)) = (a, b) {
                m[idx(a, b)] -= g;
                m[idx(b, a)] -= g;
            }
        };
        let inject = |rhs: &mut Vec<f64>, node: Node, amps: f64| {
            if let Some(i) = node {
                rhs[i] += amps;
            }
        };
        for (i, e) in self.elements.iter().enumerate() {
            match *e {
                Element::Resistor { a, b, ohms } => stamp_g(&mut m, a, b, 1.0 / ohms.max(1e-6)),
                Element::Driver { node, volts, ohms } => {
                    let g = 1.0 / ohms.max(1e-6);
                    stamp_g(&mut m, node, None, g);
                    inject(&mut rhs, node, volts * g);
                }
                Element::Diode { a, k, vf, rs } => {
                    if self.diode_on[i] {
                        let g = 1.0 / rs.max(1e-6);
                        stamp_g(&mut m, a, k, g);
                        inject(&mut rhs, a, g * vf);
                        inject(&mut rhs, k, -g * vf);
                    } else {
                        stamp_g(&mut m, a, k, G_OFF);
                    }
                }
                Element::Capacitor { a, b, farads } => {
                    let (g, v0) = self.companion(i, farads, dt);
                    stamp_g(&mut m, a, b, g);
                    stamp_g(&mut m, a, None, g * CAP_LEAK);
                    stamp_g(&mut m, b, None, g * CAP_LEAK);
                    inject(&mut rhs, a, g * v0);
                    inject(&mut rhs, b, -g * v0);
                }
                Element::Source { .. } => {}
            }
        }
        for (k, &i) in sources.iter().enumerate() {
            let Element::Source { p, n: neg, volts } = self.elements[i] else {
                unreachable!()
            };
            let row = n + k;
            if let Some(p) = p {
                m[idx(p, row)] += 1.0;
                m[idx(row, p)] += 1.0;
            }
            if let Some(q) = neg {
                m[idx(q, row)] -= 1.0;
                m[idx(row, q)] -= 1.0;
            }
            rhs[row] = volts;
        }
        let x = gauss(&mut m, &mut rhs, size)?;
        let volts = x[..n].to_vec();
        let v = |node: Node| node.map(|i| volts[i]).unwrap_or(0.0);
        let mut amps = vec![0.0; self.elements.len()];
        for (i, e) in self.elements.iter().enumerate() {
            amps[i] = match *e {
                Element::Resistor { a, b, ohms } => (v(a) - v(b)) / ohms.max(1e-6),
                Element::Driver { node, volts, ohms } => (volts - v(node)) / ohms.max(1e-6),
                Element::Diode { a, k, vf, rs } => {
                    if self.diode_on[i] {
                        (v(a) - v(k) - vf) / rs.max(1e-6)
                    } else {
                        (v(a) - v(k)) * G_OFF
                    }
                }
                Element::Capacitor { a, b, farads } => {
                    let (g, v0) = self.companion(i, farads, dt);
                    g * ((v(a) - v(b)) - v0)
                }
                Element::Source { .. } => {
                    let k = sources.iter().position(|&s| s == i).unwrap_or(0);
                    // MNA's branch current flows p→n inside the source
                    -x[n + k]
                }
            };
        }
        Ok(Solution { volts, amps })
    }
}

/// Solve `m·x = rhs` in place (row-major, `size`×`size`).
fn gauss(m: &mut [f64], rhs: &mut [f64], size: usize) -> Result<Vec<f64>, String> {
    for col in 0..size {
        let pivot = (col..size)
            .max_by(|&a, &b| m[a * size + col].abs().total_cmp(&m[b * size + col].abs()))
            .unwrap_or(col);
        if m[pivot * size + col].abs() < 1e-14 {
            return Err("circuit has no unique solution (two ideal sources in parallel?)".into());
        }
        if pivot != col {
            for c in 0..size {
                m.swap(col * size + c, pivot * size + c);
            }
            rhs.swap(col, pivot);
        }
        let d = m[col * size + col];
        for r in col + 1..size {
            let f = m[r * size + col] / d;
            if f == 0.0 {
                continue;
            }
            for c in col..size {
                m[r * size + c] -= f * m[col * size + c];
            }
            rhs[r] -= f * rhs[col];
        }
    }
    let mut x = vec![0.0; size];
    for r in (0..size).rev() {
        let mut s = rhs[r];
        for c in r + 1..size {
            s -= m[r * size + c] * x[c];
        }
        x[r] = s / m[r * size + r];
    }
    if x.iter().any(|v| !v.is_finite()) {
        return Err("circuit solve diverged".into());
    }
    Ok(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Element::*;

    /// A circuit whose elements are keyed by position.
    fn circuit(nodes: usize, elements: Vec<Element>) -> Circuit {
        let mut c = Circuit::default();
        set(&mut c, nodes, elements);
        c
    }

    fn set(c: &mut Circuit, nodes: usize, elements: Vec<Element>) {
        let keys: Vec<Key> = (0..elements.len() as u32)
            .map(|i| (i, "a".into(), "b".into()))
            .collect();
        c.update(nodes, elements, &keys);
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn voltage_divider() {
        let mut c = circuit(
            2,
            vec![
                Source {
                    p: Some(0),
                    n: None,
                    volts: 5.0,
                },
                Resistor {
                    a: Some(0),
                    b: Some(1),
                    ohms: 10_000.0,
                },
                Resistor {
                    a: Some(1),
                    b: None,
                    ohms: 10_000.0,
                },
            ],
        );
        let s = c.solve(None).unwrap();
        assert!(close(s.volts[1], 2.5, 1e-6), "{:?}", s.volts);
        assert!(
            close(s.amps[0], 0.25e-3, 1e-9),
            "source current {}",
            s.amps[0]
        );
        assert!(close(s.amps[1], 0.25e-3, 1e-9));
    }

    #[test]
    fn led_forward_voltage_and_current() {
        // 5 V → 220 Ω → red LED (Vf 1.8 V, Rs 10 Ω) → GND: I = 3.2 / 230
        let mut c = circuit(
            2,
            vec![
                Source {
                    p: Some(0),
                    n: None,
                    volts: 5.0,
                },
                Resistor {
                    a: Some(0),
                    b: Some(1),
                    ohms: 220.0,
                },
                Diode {
                    a: Some(1),
                    k: None,
                    vf: 1.8,
                    rs: 10.0,
                },
            ],
        );
        let s = c.solve(None).unwrap();
        let want = 3.2 / 230.0;
        assert!(close(s.amps[2], want, 1e-6), "{} vs {want}", s.amps[2]);
        assert!(close(s.volts[1], 1.8 + want * 10.0, 1e-6));
        // reversed LED blocks
        set(
            &mut c,
            2,
            vec![
                Source {
                    p: Some(0),
                    n: None,
                    volts: 5.0,
                },
                Resistor {
                    a: Some(0),
                    b: Some(1),
                    ohms: 220.0,
                },
                Diode {
                    a: None,
                    k: Some(1),
                    vf: 1.8,
                    rs: 10.0,
                },
            ],
        );
        let s = c.solve(None).unwrap();
        assert!(s.amps[2].abs() < 1e-6);
    }

    #[test]
    fn overcurrent_without_resistor_is_visible() {
        // 5 V straight across an LED: far above the 30 mA limit
        let mut c = circuit(
            1,
            vec![
                Source {
                    p: Some(0),
                    n: None,
                    volts: 5.0,
                },
                Diode {
                    a: Some(0),
                    k: None,
                    vf: 2.0,
                    rs: 10.0,
                },
            ],
        );
        let s = c.solve(None).unwrap();
        assert!(s.amps[1] > 0.030, "{}", s.amps[1]);
    }

    #[test]
    fn short_circuit_current_is_huge() {
        let mut c = circuit(
            1,
            vec![
                Source {
                    p: Some(0),
                    n: None,
                    volts: 5.0,
                },
                Resistor {
                    a: Some(0),
                    b: None,
                    ohms: 1e-3,
                },
            ],
        );
        let s = c.solve(None).unwrap();
        assert!(s.amps[0] > 1000.0);
    }

    #[test]
    fn rc_charging_follows_the_time_constant() {
        // 1 kΩ, 100 µF: τ = 100 ms; after τ the capacitor is at 63.2 %
        let mut c = circuit(
            2,
            vec![
                Source {
                    p: Some(0),
                    n: None,
                    volts: 5.0,
                },
                Resistor {
                    a: Some(0),
                    b: Some(1),
                    ohms: 1000.0,
                },
                Capacitor {
                    a: Some(1),
                    b: None,
                    farads: 100e-6,
                },
            ],
        );
        let dt = 1e-4;
        let mut v = 0.0;
        for _ in 0..1000 {
            let s = c.solve(Some(dt)).unwrap();
            c.commit(&s);
            v = s.volts[1];
        }
        let want = 5.0 * (1.0 - (-1.0f64).exp());
        assert!(close(v, want, 0.02), "{v} vs {want}");
        assert!(c.has_reactive());
    }

    #[test]
    fn charge_follows_its_capacitor_when_elements_change() {
        let key = |u: u32| (u, "1".to_string(), "2".to_string());
        let cap = |n: usize| Capacitor {
            a: Some(n),
            b: None,
            farads: 1e-6,
        };
        let feed = |n: usize, volts: f64| Driver {
            node: Some(n),
            volts,
            ohms: 1.0,
        };
        let mut c = Circuit::default();
        c.update(
            2,
            vec![feed(0, 5.0), cap(0), feed(1, 2.0), cap(1)],
            &[key(1), key(2), key(3), key(4)],
        );
        for _ in 0..100 {
            let s = c.solve(Some(1e-4)).unwrap();
            c.commit(&s);
        }
        // an element appears in front, the feeds vanish: both charges stay
        let bleed = Resistor {
            a: Some(0),
            b: Some(1),
            ohms: 1e9,
        };
        c.update(2, vec![bleed, cap(0), cap(1)], &[key(9), key(2), key(4)]);
        let s = c.solve(None).unwrap();
        assert!(close(s.volts[0], 5.0, 0.01), "{:?}", s.volts);
        assert!(close(s.volts[1], 2.0, 0.01), "{:?}", s.volts);
        c.discharge();
        let s = c.solve(None).unwrap();
        assert!(s.volts[0].abs() < 0.01, "{:?}", s.volts);
    }

    #[test]
    fn floating_capacitors_solve_at_any_size() {
        for farads in [1e-12, 1e-4, 10.0] {
            let mut c = circuit(
                2,
                vec![Capacitor {
                    a: Some(0),
                    b: Some(1),
                    farads,
                }],
            );
            for dt in [Some(1e-7), Some(1e-3), None] {
                let s = c.solve(dt).unwrap_or_else(|e| panic!("{farads} F: {e}"));
                assert!(s.volts.iter().all(|v| v.abs() < 1e-3), "{:?}", s.volts);
                c.commit(&s);
            }
        }
    }

    #[test]
    fn parallel_ideal_sources_are_reported() {
        let mut c = circuit(
            1,
            vec![
                Source {
                    p: Some(0),
                    n: None,
                    volts: 5.0,
                },
                Source {
                    p: Some(0),
                    n: None,
                    volts: 3.3,
                },
            ],
        );
        assert!(c.solve(None).is_err());
    }

    #[test]
    fn gpio_driver_with_pullup() {
        // pin driven low through 25 Ω against a 35 kΩ pull-up to 5 V
        let mut c = circuit(
            1,
            vec![
                Driver {
                    node: Some(0),
                    volts: 0.0,
                    ohms: 25.0,
                },
                Driver {
                    node: Some(0),
                    volts: 5.0,
                    ohms: 35_000.0,
                },
            ],
        );
        let s = c.solve(None).unwrap();
        assert!(s.volts[0] < 0.01);
    }
}
