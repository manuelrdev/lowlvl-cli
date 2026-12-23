// SPDX-License-Identifier: Apache-2.0
//! The Schematic tab: IEEE symbols placed around the board, orthogonal
//! wires routed between them, power flags and net labels. The layout is
//! plain data, worked out only when the circuit changes; drawing adds the
//! live voltages.

use crate::app::{Action, App, Hits, Sel};
use crate::draw_parts::{CHANNEL, led_rgb};
use crate::gfx::{Align, Gfx, Rgb};
use crate::sheet::{DefFn, Item, Pt, Rect, SheetCam, grown, items, overlaps, rail, union, value};
use lowlvl_sim_core::part::{Kind, PartDef};
use lowlvl_sim_core::project::{Netlist, Project, Spot, prop};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};
use tiny_skia::Transform;

/// Routing grid; every pin tip lies on it.
const G: f32 = 10.0;
/// Distance between two pins of a block.
pub const PITCH: f32 = 20.0;
const PIN_TEXT: f32 = 10.5;
const NAME_TEXT: f32 = 12.0;
const LABEL_TEXT: f32 = 10.5;
const TEXT_H: f32 = 15.0;

pub type Measure<'a> = dyn FnMut(&str, f32) -> f32 + 'a;

#[derive(Debug, Clone)]
pub struct Pin {
    pub name: String,
    /// Where wires attach, and where the lead meets the symbol.
    pub tip: Pt,
    pub root: Pt,
    pub net: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Symbol {
    pub uid: u32,
    pub kind: Kind,
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the tests"))]
    pub refdes: String,
    pub spot: Spot,
    pub body: Rect,
    pub pins: Vec<Pin>,
    /// Drawn as a box with labelled pins.
    pub block: bool,
    /// `R1 · 220 Ω` and where it stands.
    pub text: String,
    pub text_at: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlagKind {
    Plus,
    Ground,
    /// A named connection where no wire fits.
    Net,
}

#[derive(Debug, Clone)]
pub struct Flag {
    pub kind: FlagKind,
    pub at: Pt,
    pub text: String,
    pub rect: Rect,
}

#[derive(Debug, Clone)]
pub struct Tag {
    pub uid: u32,
    pub channel: usize,
    pub text: String,
    /// The point it is clipped to.
    pub at: Pt,
    pub rect: Rect,
}

#[derive(Debug, Clone, Default)]
pub struct Wiring {
    pub net: usize,
    pub name: String,
    pub segs: Vec<(Pt, Pt)>,
    pub dots: Vec<Pt>,
    pub label: Option<Rect>,
    /// The label has room for HIGH or LOW beside the voltage.
    pub with_level: bool,
    pub rail: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub symbols: Vec<Symbol>,
    pub flags: Vec<Flag>,
    pub tags: Vec<Tag>,
    pub nets: Vec<Wiring>,
    pub bounds: Rect,
}

/// The tab's state.
#[derive(Default)]
pub struct Sheet {
    pub view: SheetCam,
    pub layout: Layout,
    key: Option<u64>,
}

impl Sheet {
    pub fn refit(&mut self) {
        self.view.fit = true;
        self.key = None;
    }

    pub fn hit(&self, w: Pt) -> Option<(u32, Spot)> {
        let at = |r: Rect| w.0 >= r.0 && w.0 <= r.2 && w.1 >= r.1 && w.1 <= r.3;
        if let Some(t) = self.layout.tags.iter().find(|t| at(grown(t.rect, 3.0))) {
            return self.spot(t.uid).map(|s| (t.uid, s));
        }
        self.layout
            .symbols
            .iter()
            .rev()
            .find(|s| at(grown(s.body, 6.0)) || at(s.text_at))
            .map(|s| (s.uid, s.spot))
    }

    pub fn spot(&self, uid: u32) -> Option<Spot> {
        if let Some(s) = self.layout.symbols.iter().find(|s| s.uid == uid) {
            return Some(s.spot);
        }
        let t = self.layout.tags.iter().find(|t| t.uid == uid)?;
        // a flag is moved by the point it is clipped to
        let snap = |v: f32| (v / G).round() * G;
        Some(Spot {
            x: snap((t.rect.0 + t.rect.2) / 2.0),
            y: snap(t.rect.3 + 10.0),
            rot: 0,
        })
    }

    pub fn is_block(&self, uid: u32) -> bool {
        self.layout.symbols.iter().any(|s| s.uid == uid && s.block)
    }
}

/// A symbol before it is placed: offsets from its center.
struct Shape {
    pins: Vec<(Vec<String>, String, Pt, Pt)>,
    body: Rect,
    block: bool,
}

fn turn(p: Pt, rot: u8, block: bool) -> Pt {
    if block {
        // boxes are mirrored
        return if rot % 4 == 2 { (-p.0, p.1) } else { p };
    }
    match rot % 4 {
        1 => (-p.1, p.0),
        2 => (-p.0, -p.1),
        3 => (p.1, -p.0),
        _ => p,
    }
}

fn turn_rect(r: Rect, rot: u8, block: bool) -> Rect {
    let (a, b) = (turn((r.0, r.1), rot, block), turn((r.2, r.3), rot, block));
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// Pins that the part joins inside itself, as one: `GND`, `A4 / SDA`.
fn merged(d: &PartDef) -> Vec<(Vec<String>, String)> {
    let mut out: Vec<(Vec<String>, String)> = Vec::new();
    for pin in &d.pins {
        if out.iter().any(|(ids, _)| ids.contains(&pin.id)) {
            continue;
        }
        let ids = match d.buses.iter().find(|b| b.contains(&pin.id)) {
            Some(b) => b.clone(),
            None => vec![pin.id.clone()],
        };
        let mut names: Vec<String> = Vec::new();
        for id in &ids {
            let Some(p) = d.pin(id) else { continue };
            let n = match crate::ui::base_pin_name(&p.name) {
                "3V3" => "3.3V",
                n => n,
            };
            if !names.iter().any(|x| x == n) {
                names.push(n.to_string());
            }
        }
        // the port name first: `A4 / SDA`
        names.sort_by_key(|n| !is_port(n));
        names.truncate(2);
        out.push((ids, names.join(" / ")));
    }
    out
}

fn is_port(n: &str) -> bool {
    let digits = n.trim_start_matches(['A', 'D']);
    digits.len() + 1 == n.len() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn shape(d: &PartDef, measure: &mut Measure) -> Shape {
    let two = |a: &str, b: &str, tip: f32, body: Rect| {
        let find = |id: &str| -> Vec<String> {
            match d.buses.iter().find(|x| x.iter().any(|p| p == id)) {
                Some(b) => b.clone(),
                None => vec![id.to_string()],
            }
        };
        Shape {
            pins: vec![
                (find(a), a.into(), (-tip, 0.0), (body.0, 0.0)),
                (find(b), b.into(), (tip, 0.0), (body.2, 0.0)),
            ],
            body,
            block: false,
        }
    };
    let has = |ids: &[&str]| ids.iter().all(|i| d.pin(i).is_some());
    match d.kind {
        Kind::Resistor if has(&["1", "2"]) => two("1", "2", 50.0, (-30.0, -8.0, 30.0, 8.0)),
        Kind::Ldr if has(&["1", "2"]) => two("1", "2", 50.0, (-30.0, -26.0, 30.0, 14.0)),
        Kind::Led if has(&["anode", "cathode"]) => {
            two("anode", "cathode", 40.0, (-14.0, -24.0, 18.0, 13.0))
        }
        Kind::Capacitor if has(&["1", "2"]) => two("1", "2", 30.0, (-4.0, -13.0, 4.0, 13.0)),
        Kind::Button if has(&["1a", "2a"]) => two("1a", "2a", 40.0, (-20.0, -16.0, 20.0, 5.0)),
        Kind::DcMotor if has(&["1", "2"]) => two("1", "2", 40.0, (-20.0, -20.0, 20.0, 20.0)),
        Kind::Buzzer if has(&["+", "-"]) => two("+", "-", 40.0, (-16.0, -16.0, 16.0, 16.0)),
        Kind::Supply if has(&["+", "-"]) => two("-", "+", 40.0, (-8.0, -15.0, 8.0, 15.0)),
        Kind::Pot if has(&["1", "W", "2"]) => {
            let mut s = two("2", "1", 50.0, (-30.0, -20.0, 30.0, 8.0));
            s.pins
                .push((vec!["W".into()], "W".into(), (0.0, -40.0), (0.0, -20.0)));
            s
        }
        Kind::Switch if has(&["1", "C", "2"]) => Shape {
            pins: vec![
                (vec!["C".into()], "C".into(), (-40.0, 0.0), (-20.0, 0.0)),
                (vec!["1".into()], "1".into(), (40.0, -10.0), (20.0, -10.0)),
                (vec!["2".into()], "2".into(), (40.0, 10.0), (20.0, 10.0)),
            ],
            body: (-20.0, -16.0, 20.0, 16.0),
            block: false,
        },
        _ => block(d, measure),
    }
}

/// A box: a board's supply and analog pins on the left and its digital pins
/// on the right; other parts' inputs on the left, supply and outputs on the
/// right.
fn block(d: &PartDef, measure: &mut Measure) -> Shape {
    let supply = |n: &str| {
        let n = n.to_ascii_uppercase();
        let rank = [
            "5V", "3.3V", "VIN", "VCC", "VDD", "VM", "VS", "+", "GND", "VSS", "COM", "K", "-",
        ];
        rank.iter().position(|r| n.split(" / ").any(|x| x == *r))
    };
    let (mut left, mut right): (Vec<_>, Vec<_>) = merged(d).into_iter().partition(|(_, n)| {
        if d.mcu.is_some() {
            !n.starts_with('D') || !is_port(n.split(" / ").next().unwrap_or(n))
        } else {
            let out = ["OUT", "DOUT", "AO", "BO", "ECHO", "INT", "Q"];
            supply(n).is_none() && !out.iter().any(|o| n.starts_with(o))
        }
    });
    let port = |n: &str| {
        n.get(1..)
            .and_then(|x| x.split(' ').next())
            .and_then(|x| x.parse::<u32>().ok())
            .unwrap_or(0)
    };
    if d.mcu.is_some() {
        // supply, then control pins, then A0…
        left.sort_by_key(|(_, n)| match supply(n) {
            Some(r) => (0, r as u32),
            None if is_port(n.split(" / ").next().unwrap_or(n)) => (2, port(n)),
            None => (1, 0),
        });
        right.sort_by_key(|(_, n)| Reverse(port(n)));
    } else {
        right.sort_by_key(|(_, n)| match supply(n) {
            Some(r) if r < 8 => (0, r),
            None => (1, 0),
            Some(r) => (2, r),
        });
    }
    let wide = |v: &[(Vec<String>, String)], m: &mut Measure| {
        v.iter().map(|p| m(&p.1, PIN_TEXT)).fold(0.0, f32::max)
    };
    // a servo or stepper shows its motor between the labels
    let motor = matches!(d.kind, Kind::Servo | Kind::Stepper);
    let gap = if motor { 64.0 } else { 34.0 };
    let w = (((wide(&left, measure) + wide(&right, measure) + gap) / 20.0).ceil() * 20.0).max(80.0);
    let rows = left.len().max(right.len()).max(1);
    let h = (rows + 1) as f32 * PITCH;
    let mut pins = Vec::new();
    for (side, list) in [(-1.0, left), (1.0, right)] {
        for (i, (ids, name)) in list.into_iter().enumerate() {
            let y = -h / 2.0 + PITCH * (i + 1) as f32;
            pins.push((ids, name, (side * (w / 2.0 + 20.0), y), (side * w / 2.0, y)));
        }
    }
    Shape {
        pins,
        body: (-w / 2.0, -h / 2.0, w / 2.0, h / 2.0),
        block: true,
    }
}

/// Which net every pin of a shape is on.
fn nets_of(s: &Shape, uid: u32, n: &Netlist) -> Vec<Option<usize>> {
    s.pins
        .iter()
        .map(|p| p.0.iter().find_map(|id| n.net(uid, id)))
        .collect()
}

/// A center for every symbol: the board (or else the first part) with what
/// hangs on its pins beside them, column by column.
fn arrange(shapes: &[Shape], nets: &[Vec<Option<usize>>], signal: &BTreeSet<usize>) -> Vec<Spot> {
    let n = shapes.len();
    let mut out = vec![Spot::default(); n];
    let mut seen = vec![false; n];
    // shelf for everything after the first group
    let (mut sx, mut sy, mut shelf_h, mut first_w) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for root in 0..n {
        if seen[root] {
            continue;
        }
        seen[root] = true;
        // (part, side, depth, parent's pin height)
        let mut group = vec![(root, 0i32, 0usize)];
        let mut spots: HashMap<usize, Spot> = HashMap::from([(root, Spot::default())]);
        let reach = |i: usize, rot: u8| {
            let s = &shapes[i];
            s.pins
                .iter()
                .map(|p| turn(p.2, rot, s.block).0.abs())
                .fold(40.0f32, f32::max)
        };
        let vertical = |i: usize, rot: u8| {
            let s = &shapes[i];
            let b = turn_rect(s.body, rot, s.block);
            let (mut lo, mut hi) = (b.1 - 24.0, b.3 + 24.0);
            for p in &s.pins {
                let y = turn(p.2, rot, s.block).1;
                lo = lo.min(y - 34.0);
                hi = hi.max(y + 34.0);
            }
            (lo, hi)
        };
        let mut right_edge: BTreeMap<(i32, usize), f32> = BTreeMap::new();
        right_edge.insert((1, 0), reach(root, 0));
        right_edge.insert((-1, 0), reach(root, 0));
        let mut level = vec![(root, 0i32)];
        let mut depth = 0;
        while !level.is_empty() {
            depth += 1;
            // the pins of this level, top to bottom, and what they lead to
            let mut found: Vec<(f32, usize, i32, usize)> = Vec::new();
            for &(i, side) in &level {
                let at = spots[&i];
                for (k, p) in shapes[i].pins.iter().enumerate() {
                    let Some(net) = nets[i][k].filter(|x| signal.contains(x)) else {
                        continue;
                    };
                    let off = turn(p.2, at.rot, shapes[i].block);
                    let side = if side != 0 {
                        side
                    } else if off.0 < 0.0 {
                        -1
                    } else {
                        1
                    };
                    for j in 0..n {
                        if !seen[j]
                            && let Some(q) = nets[j].iter().position(|x| *x == Some(net))
                        {
                            seen[j] = true;
                            found.push((at.y + off.1, j, side, q));
                        }
                    }
                }
            }
            found.sort_by(|a, b| {
                (a.2, a.0)
                    .partial_cmp(&(b.2, b.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let mut next = Vec::new();
            for side in [-1, 1] {
                let here: Vec<_> = found.iter().filter(|f| f.2 == side).collect();
                if here.is_empty() {
                    continue;
                }
                // turn the connected pin towards the board
                let rots: Vec<u8> = here
                    .iter()
                    .map(|f| {
                        let s = &shapes[f.1];
                        (0..4u8)
                            .filter(|r| !s.block || r % 2 == 0)
                            .min_by_key(|r| {
                                let t = turn(s.pins[f.3].2, *r, s.block);
                                let faces = t.0 * side as f32 <= -20.0 && t.0.abs() > t.1.abs();
                                (!faces, *r)
                            })
                            .unwrap_or(0)
                    })
                    .collect();
                let wide = here
                    .iter()
                    .zip(&rots)
                    .map(|(f, r)| reach(f.1, *r))
                    .fold(0.0, f32::max);
                let x = right_edge[&(side, depth - 1)] + 120.0 + wide;
                right_edge.insert((side, depth), x + wide);
                // keep the column centered on the pins it hangs on
                let mut ys = Vec::new();
                let mut cursor = f32::MIN;
                for (f, r) in here.iter().zip(&rots) {
                    let s = &shapes[f.1];
                    let off = turn(s.pins[f.3].2, *r, s.block).1;
                    let (lo, hi) = vertical(f.1, *r);
                    let y = (f.0 - off).max(cursor - lo);
                    let y = (y / G).ceil() * G;
                    ys.push(y);
                    cursor = y + hi;
                }
                for ((f, r), y) in here.iter().zip(&rots).zip(ys) {
                    spots.insert(
                        f.1,
                        Spot {
                            x: x * side as f32,
                            y,
                            rot: *r,
                        },
                    );
                    group.push((f.1, side, depth));
                    next.push((f.1, side));
                }
            }
            for side in [-1, 1] {
                let e = right_edge[&(side, depth - 1)];
                right_edge.entry((side, depth)).or_insert(e);
            }
            level = next;
        }
        // where the whole group goes
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (i, ..) in &group {
            let s = spots[i];
            let (lo, hi) = vertical(*i, s.rot);
            let w = reach(*i, s.rot) + 50.0;
            b = union(b, (s.x - w, s.y + lo, s.x + w, s.y + hi));
        }
        let (w, h) = (b.2 - b.0, b.3 - b.1);
        if first_w == 0.0 {
            first_w = w.max(700.0);
            sy = h + 30.0;
        }
        let (ox, oy) = if root == 0 {
            (0.0, 0.0)
        } else {
            if sx > 0.0 && sx + w > first_w {
                sx = 0.0;
                sy += shelf_h + 30.0;
                shelf_h = 0.0;
            }
            let o = (sx, sy);
            sx += w + 40.0;
            shelf_h = shelf_h.max(h);
            o
        };
        let snap = |v: f32| (v / G).round() * G;
        for (i, ..) in group {
            let s = spots[&i];
            out[i] = Spot {
                x: snap(s.x - b.0 + ox),
                y: snap(s.y - b.1 + oy),
                rot: s.rot,
            };
        }
    }
    out
}

/// The routing grid: what is in the way, and which net runs where.
struct Grid {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    blocked: Vec<bool>,
    /// Pin tips: net + 1, or `u32::MAX` for an unconnected pin.
    tips: Vec<u32>,
    /// Net + 1 that runs through a node, horizontally and vertically.
    runs: [Vec<u32>; 2],
}

const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

impl Grid {
    fn new(b: Rect) -> Grid {
        let (x0, y0) = ((b.0 / G).floor() as i32, (b.1 / G).floor() as i32);
        let w = ((b.2 / G).ceil() as i32 - x0 + 1).max(1) as usize;
        let h = ((b.3 / G).ceil() as i32 - y0 + 1).max(1) as usize;
        let n = w * h;
        Grid {
            x0,
            y0,
            w,
            h,
            blocked: vec![false; n],
            tips: vec![0; n],
            runs: [vec![0; n], vec![0; n]],
        }
    }

    fn node(&self, p: Pt) -> Option<usize> {
        let x = (p.0 / G).round() as i32 - self.x0;
        let y = (p.1 / G).round() as i32 - self.y0;
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h)
            .then(|| y as usize * self.w + x as usize)
    }

    fn at(&self, n: usize) -> Pt {
        (
            ((n % self.w) as i32 + self.x0) as f32 * G,
            ((n / self.w) as i32 + self.y0) as f32 * G,
        )
    }

    fn step(&self, n: usize, d: usize) -> Option<usize> {
        let (x, y) = (
            (n % self.w) as i32 + DIRS[d].0,
            (n / self.w) as i32 + DIRS[d].1,
        );
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h)
            .then(|| y as usize * self.w + x as usize)
    }

    fn block(&mut self, r: Rect) {
        let (x0, x1) = ((r.0 / G).ceil() as i32, (r.2 / G).floor() as i32);
        let (y0, y1) = ((r.1 / G).ceil() as i32, (r.3 / G).floor() as i32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(n) = self.node((x as f32 * G, y as f32 * G)) {
                    self.blocked[n] = true;
                }
            }
        }
    }

    /// Occupy a wire; its ends and corners belong to the net both ways.
    fn lay(&mut self, path: &[usize], net: u32) {
        for (i, &n) in path.iter().enumerate() {
            let axis = |m: usize| usize::from(m / self.w != n / self.w);
            let mut used = [false; 2];
            if i > 0 {
                used[axis(path[i - 1])] = true;
            }
            if i + 1 < path.len() {
                used[axis(path[i + 1])] = true;
            }
            let end = i == 0 || i + 1 == path.len();
            for (a, u) in used.into_iter().enumerate() {
                if (u || end) && self.runs[a][n] == 0 {
                    self.runs[a][n] = net;
                }
            }
        }
    }

    /// The cheapest orthogonal way from any node of `from` to `to`: short,
    /// with few corners and few crossings.
    fn route(&self, from: &BTreeSet<usize>, to: usize, net: u32) -> Option<Vec<usize>> {
        let free = |axis: usize, n: usize| self.runs[axis][n] == 0 || self.runs[axis][n] == net;
        let mut cost = vec![u32::MAX; self.w * self.h * 4];
        let mut prev = vec![usize::MAX; self.w * self.h * 4];
        let mut heap = BinaryHeap::new();
        for &n in from {
            for d in 0..4 {
                if free(d % 2, n) {
                    cost[n * 4 + d] = 0;
                    heap.push(Reverse((0u32, n * 4 + d)));
                }
            }
        }
        while let Some(Reverse((c, s))) = heap.pop() {
            if c > cost[s] {
                continue;
            }
            let (n, d) = (s / 4, s % 4);
            if n == to {
                let mut path = vec![n];
                let mut s = s;
                while prev[s] != usize::MAX {
                    s = prev[s];
                    if *path.last().unwrap_or(&n) != s / 4 {
                        path.push(s / 4);
                    }
                }
                path.reverse();
                return Some(path);
            }
            // turn on the spot (not where another net crosses)
            if free(0, n) && free(1, n) {
                for t in [(d + 1) % 4, (d + 3) % 4] {
                    let nc = c + 3;
                    if nc < cost[n * 4 + t] {
                        cost[n * 4 + t] = nc;
                        prev[n * 4 + t] = s;
                        heap.push(Reverse((nc, n * 4 + t)));
                    }
                }
            }
            let Some(m) = self.step(n, d) else { continue };
            if self.blocked[m]
                || !free(d % 2, m)
                || (self.tips[m] != 0 && self.tips[m] != net)
                || (m == to && !free(1 - d % 2, m))
            {
                continue;
            }
            let mut nc = c + 2;
            if !free(1 - d % 2, m) {
                nc += 8;
            }
            // room between parallel wires, for labels
            for side in [(d + 1) % 4, (d + 3) % 4] {
                if let Some(k) = self.step(m, side)
                    && (self.blocked[k] || !free(d % 2, k))
                {
                    nc += 1;
                }
            }
            if nc < cost[m * 4 + d] {
                cost[m * 4 + d] = nc;
                prev[m * 4 + d] = s;
                heap.push(Reverse((nc, m * 4 + d)));
            }
        }
        None
    }
}

fn seg_rect(a: Pt, b: Pt, m: f32) -> Rect {
    grown((a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)), m)
}

/// Work out the whole sheet.
pub fn layout<'a>(
    project: &'a Project,
    netlist: &Netlist,
    defs: &DefFn<'a>,
    measure: &mut Measure,
) -> Layout {
    let all = items(project, defs);
    // probes are flags on a wire, not components
    let (probes, all): (Vec<Item>, Vec<Item>) =
        all.into_iter().partition(|i| i.def.kind == Kind::Probe);
    let shapes: Vec<Shape> = all.iter().map(|i| shape(i.def, measure)).collect();
    let nets: Vec<Vec<Option<usize>>> = shapes
        .iter()
        .zip(&all)
        .map(|(s, i)| nets_of(s, i.placed.uid, netlist))
        .collect();
    let probe_nets: Vec<Option<usize>> = probes
        .iter()
        .map(|p| netlist.net(p.placed.uid, "tip"))
        .collect();
    // nets that join two parts, or a part and a probe
    let mut users: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (i, list) in nets.iter().enumerate() {
        for net in list.iter().flatten() {
            users.entry(*net).or_default().insert(i);
        }
    }
    let live: BTreeSet<usize> = users
        .iter()
        .filter(|(n, u)| u.len() > 1 || probe_nets.contains(&Some(**n)))
        .map(|(n, _)| *n)
        .collect();
    let rails: BTreeMap<usize, String> = live
        .iter()
        .filter_map(|n| Some((*n, rail(*n, netlist, project, defs)?)))
        .collect();
    let signal: BTreeSet<usize> = live
        .iter()
        .filter(|n| !rails.contains_key(n))
        .copied()
        .collect();

    let auto = arrange(&shapes, &nets, &signal);
    let mut out = Layout::default();
    let mut solid: Vec<Rect> = Vec::new();
    for ((i, s), (list, spot)) in all.iter().zip(&shapes).zip(nets.iter().zip(auto)) {
        let spot = project
            .schematic
            .get(&i.placed.uid)
            .copied()
            .unwrap_or(spot);
        let place = |p: Pt| {
            let t = turn(p, spot.rot, s.block);
            (t.0 + spot.x, t.1 + spot.y)
        };
        let b = turn_rect(s.body, spot.rot, s.block);
        let body = (b.0 + spot.x, b.1 + spot.y, b.2 + spot.x, b.3 + spot.y);
        let pins: Vec<Pin> = s
            .pins
            .iter()
            .zip(list)
            .map(|(p, net)| Pin {
                name: p.1.clone(),
                tip: place(p.2),
                root: place(p.3),
                net: net.filter(|n| live.contains(n)),
            })
            .collect();
        solid.push(body);
        solid.extend(pins.iter().map(|p| seg_rect(p.root, p.tip, 1.0)));
        let v = value(i.placed, i.def);
        out.symbols.push(Symbol {
            uid: i.placed.uid,
            kind: i.def.kind,
            refdes: i.refdes.clone(),
            spot,
            body,
            pins,
            block: s.block,
            text: if v.is_empty() {
                i.refdes.clone()
            } else {
                format!("{} · {v}", i.refdes)
            },
            text_at: Rect::default(),
        });
    }
    let hits = |r: Rect, list: &[Rect]| list.iter().any(|s| overlaps(r, *s));
    // names: beside the symbol, where nothing else is
    for s in &mut out.symbols {
        let w = measure(&s.text, NAME_TEXT) + 4.0;
        let b = s.body;
        let (cx, cy) = ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
        let above = (cx - w / 2.0, b.1 - TEXT_H - 4.0, cx + w / 2.0, b.1 - 4.0);
        let below = (cx - w / 2.0, b.3 + 4.0, cx + w / 2.0, b.3 + TEXT_H + 4.0);
        let right = (b.2 + 8.0, cy - 8.0, b.2 + 8.0 + w, cy + 7.0);
        let left = (b.0 - 8.0 - w, cy - 8.0, b.0 - 8.0, cy + 7.0);
        let shifted = |r: Rect, k: f32| (r.0, r.1 + k, r.2, r.3 + k);
        let choices = [
            above,
            below,
            right,
            left,
            shifted(right, 24.0),
            shifted(above, -20.0),
            shifted(below, 20.0),
        ];
        s.text_at = choices
            .into_iter()
            .find(|r| !hits(*r, &solid))
            .unwrap_or(above);
        solid.push(s.text_at);
    }

    // every net keeps the first steps out of its pins
    let mut corridors: Vec<(usize, Rect)> = Vec::new();
    for s in &out.symbols {
        for p in &s.pins {
            if let Some(n) = p.net.filter(|n| !rails.contains_key(n)) {
                let d = ((p.tip.0 - p.root.0).signum(), (p.tip.1 - p.root.1).signum());
                let d = if p.tip.0 == p.root.0 {
                    (0.0, d.1)
                } else {
                    (d.0, 0.0)
                };
                let e = (p.tip.0 + d.0 * 20.0, p.tip.1 + d.1 * 20.0);
                corridors.push((n, seg_rect(p.tip, e, 3.0)));
            }
        }
    }
    let mut wires: BTreeMap<usize, Vec<Vec<Pt>>> = BTreeMap::new();
    // power flags at the pins, instead of rails across the sheet
    let flag = |pin: &Pin,
                kind: FlagKind,
                text: &str,
                solid: &mut Vec<Rect>,
                wires: &mut BTreeMap<usize, Vec<Vec<Pt>>>,
                measure: &mut Measure| {
        let w = measure(text, LABEL_TEXT) + 4.0;
        let (dx, dy) = (pin.tip.0 - pin.root.0, pin.tip.1 - pin.root.1);
        let d = if dx.abs() > dy.abs() {
            (dx.signum(), 0.0)
        } else {
            (0.0, dy.signum())
        };
        let rect = |at: Pt| match kind {
            FlagKind::Plus => (at.0 - w / 2.0, at.1 - 24.0, at.0 + w / 2.0, at.1),
            FlagKind::Ground => (at.0 - w / 2.0, at.1, at.0 + w / 2.0, at.1 + 27.0),
            FlagKind::Net => (
                at.0 - w / 2.0 - 4.0,
                at.1 - 18.0,
                at.0 + w / 2.0 + 4.0,
                at.1,
            ),
        };
        // away from the symbol, in the flag's own direction when upright
        let upright = d.1 != 0.0 && (d.1 > 0.0) == (kind == FlagKind::Ground);
        let mut best = None;
        for reach in 0..80 {
            let (out_by, side) = (reach / 5, [0.0, 3.0, -3.0, 6.0, -6.0][reach % 5]);
            // a wire never meets its flag from behind
            let behind = match kind {
                FlagKind::Plus => side > 0.0 && d.0 != 0.0,
                FlagKind::Ground => side < 0.0 && d.0 != 0.0,
                FlagKind::Net => false,
            };
            if behind || (side == 0.0 && d.1 != 0.0 && !upright) {
                continue;
            }
            let a = (
                pin.tip.0 + d.0 * out_by as f32 * G,
                pin.tip.1 + d.1 * out_by as f32 * G,
            );
            let b = (a.0 + d.1.abs() * side * G, a.1 + d.0.abs() * side * G);
            let r = rect(b);
            let mut legs = Vec::new();
            if a != pin.tip {
                legs.push(seg_rect(
                    (pin.tip.0 + d.0 * 2.0, pin.tip.1 + d.1 * 2.0),
                    a,
                    1.0,
                ));
            }
            if b != a {
                legs.push(seg_rect(a, b, 1.0));
            }
            // its own lead ends where the flag starts
            let own = seg_rect(pin.root, pin.tip, 1.0);
            let bad = |r: Rect| {
                solid.iter().any(|s| *s != own && overlaps(r, *s))
                    || corridors.iter().any(|c| overlaps(r, c.1))
            };
            if bad(r) || legs.iter().any(|l| bad(*l)) {
                continue;
            }
            best = Some((a, b, r));
            break;
        }
        let (a, b, r) = best.unwrap_or((pin.tip, pin.tip, rect(pin.tip)));
        solid.push(r);
        let mut path = vec![pin.tip];
        for p in [a, b] {
            if path.last() != Some(&p) {
                path.push(p);
            }
        }
        for s in path.windows(2) {
            solid.push(seg_rect(s[0], s[1], 1.0));
        }
        if let Some(n) = pin.net {
            wires.entry(n).or_default().push(path);
        }
        Flag {
            kind,
            at: b,
            text: text.to_string(),
            rect: r,
        }
    };
    for s in &out.symbols {
        for p in &s.pins {
            let Some(text) = p.net.and_then(|n| rails.get(&n)) else {
                continue;
            };
            let kind = if text == "GND" {
                FlagKind::Ground
            } else {
                FlagKind::Plus
            };
            out.flags
                .push(flag(p, kind, text, &mut solid, &mut wires, measure));
        }
    }

    // signal wires
    let mut b = (0.0, 0.0, 1.0, 1.0);
    for (i, r) in solid.iter().enumerate() {
        b = if i == 0 { *r } else { union(b, *r) };
    }
    for s in project.schematic.values() {
        b = union(b, (s.x, s.y, s.x, s.y));
    }
    let mut grid = Grid::new(grown(b, 120.0));
    for s in &out.symbols {
        grid.block(grown(s.body, if s.block { 10.0 } else { 9.0 }));
        grid.block(grown(s.text_at, 4.0));
        for p in &s.pins {
            if let Some(n) = grid.node(p.tip) {
                grid.tips[n] = p.net.map_or(u32::MAX, |n| n as u32 + 1);
                grid.blocked[n] = false;
            }
        }
    }
    for f in &out.flags {
        grid.block(grown(f.rect, 3.0));
    }
    for (net, paths) in &wires {
        for p in paths {
            let mut nodes = Vec::new();
            for s in p.windows(2) {
                let k = (((s[1].0 - s[0].0).abs() + (s[1].1 - s[0].1).abs()) / G).round() as i32;
                for i in 0..=k {
                    let t = i as f32 / k.max(1) as f32;
                    let q = (
                        s[0].0 + (s[1].0 - s[0].0) * t,
                        s[0].1 + (s[1].1 - s[0].1) * t,
                    );
                    if let Some(n) = grid.node(q)
                        && nodes.last() != Some(&n)
                    {
                        nodes.push(n);
                    }
                }
            }
            grid.lay(&nodes, *net as u32 + 1);
        }
    }
    // probes the user placed by hand are wired like a pin
    let tag_text = |p: &Item| format!("{} · {}", p.refdes, value(p.placed, p.def));
    let channel = |p: &Item| {
        prop(p.placed, p.def, "channel")
            .and_then(|c| c.parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, 4)
    };
    let mut ends: BTreeMap<usize, Vec<Pt>> = BTreeMap::new();
    for s in &out.symbols {
        for p in &s.pins {
            if let Some(n) = p.net {
                ends.entry(n).or_default().push(p.tip);
            }
        }
    }
    for (p, net) in probes.iter().zip(&probe_nets) {
        let Some(s) = project.schematic.get(&p.placed.uid) else {
            continue;
        };
        let w = measure(&tag_text(p), LABEL_TEXT) + 14.0;
        let r = (s.x - w / 2.0, s.y - 28.0, s.x + w / 2.0, s.y - 10.0);
        grid.block(r);
        solid.push(r);
        if let Some(n) = net.filter(|n| live.contains(n)) {
            ends.entry(n).or_default().push((s.x, s.y));
        }
        out.tags.push(Tag {
            uid: p.placed.uid,
            channel: channel(p),
            text: tag_text(p),
            at: (s.x, s.y),
            rect: r,
        });
    }
    let mut order: Vec<(usize, Vec<Pt>)> = ends
        .into_iter()
        .filter(|(n, e)| e.len() > 1 && (signal.contains(n) || !out.tags.is_empty()))
        .map(|(n, e)| {
            if rails.contains_key(&n) {
                // a rail is only drawn from a hand-placed probe to a pin
                let tag = out.tags.iter().find(|t| e.contains(&t.at)).map(|t| t.at);
                let near = tag.and_then(|t| {
                    e.iter()
                        .filter(|p| **p != t)
                        .min_by(|a, b| crate::ui::dist(**a, t).total_cmp(&crate::ui::dist(**b, t)))
                        .copied()
                });
                return (n, tag.into_iter().chain(near).collect());
            }
            (n, e)
        })
        .filter(|(_, e): &(usize, Vec<Pt>)| e.len() > 1)
        .collect();
    let span = |e: &[Pt]| {
        let d: f32 = e.windows(2).map(|w| crate::ui::dist(w[0], w[1])).sum();
        d
    };
    order.sort_by(|a, b| span(&a.1).total_cmp(&span(&b.1)));
    let mut unrouted: Vec<(usize, Pt)> = Vec::new();
    for (net, mut e) in order {
        let id = net as u32 + 1;
        let first = e.remove(0);
        let mut tree: BTreeSet<usize> = grid.node(first).into_iter().collect();
        while !e.is_empty() {
            // the pin nearest to what is wired already
            let near = |p: &Pt| {
                tree.iter()
                    .map(|n| {
                        let q = grid.at(*n);
                        (q.0 - p.0).abs() + (q.1 - p.1).abs()
                    })
                    .fold(f32::MAX, f32::min)
            };
            let k = (0..e.len())
                .min_by(|a, b| near(&e[*a]).total_cmp(&near(&e[*b])))
                .unwrap_or(0);
            let p = e.remove(k);
            let Some(path) = grid.node(p).and_then(|to| grid.route(&tree, to, id)) else {
                unrouted.push((net, p));
                unrouted.push((net, first));
                continue;
            };
            grid.lay(&path, id);
            tree.extend(path.iter().copied());
            let pts = path.iter().map(|n| grid.at(*n)).collect();
            wires.entry(net).or_default().push(pts);
        }
    }
    let names: BTreeMap<usize, String> = live
        .iter()
        .map(|n| {
            let name = rails
                .get(n)
                .cloned()
                .unwrap_or_else(|| net_label(*n, netlist, &all));
            (*n, name)
        })
        .collect();
    unrouted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    unrouted.dedup();
    for (net, at) in unrouted {
        let pin = out
            .symbols
            .iter()
            .flat_map(|s| &s.pins)
            .find(|p| p.tip == at)
            .cloned();
        if let Some(pin) = pin {
            let f = flag(
                &pin,
                FlagKind::Net,
                &names[&net],
                &mut solid,
                &mut wires,
                measure,
            );
            out.flags.push(f);
        }
    }
    // a probe on a pin that has no wire gets a short one
    for net in &live {
        if rails.contains_key(net)
            || wires
                .get(net)
                .is_some_and(|w| w.iter().any(|p| p.len() > 1))
        {
            continue;
        }
        let pin = out
            .symbols
            .iter()
            .flat_map(|s| &s.pins)
            .find(|p| p.net == Some(*net));
        if let Some(p) = pin {
            let d = ((p.tip.0 - p.root.0) / 20.0, (p.tip.1 - p.root.1) / 20.0);
            let d = (d.0.clamp(-1.0, 1.0), d.1.clamp(-1.0, 1.0));
            let e = (p.tip.0 + d.0 * 60.0, p.tip.1 + d.1 * 60.0);
            wires.entry(*net).or_default().push(vec![p.tip, e]);
        }
    }

    // straight pieces and junctions
    for (net, paths) in &wires {
        let (segs, dots) = tidy(paths, &out.symbols, *net);
        out.nets.push(Wiring {
            net: *net,
            name: names.get(net).cloned().unwrap_or_default(),
            segs,
            dots,
            label: None,
            with_level: false,
            rail: rails.contains_key(net),
        });
    }
    let lines: Vec<(usize, Rect)> = out
        .nets
        .iter()
        .flat_map(|n| n.segs.iter().map(|s| (n.net, seg_rect(s.0, s.1, 1.0))))
        .collect();

    // probe flags on their wire
    for (p, net) in probes.iter().zip(&probe_nets) {
        if project.schematic.contains_key(&p.placed.uid) {
            continue;
        }
        let text = tag_text(p);
        let w = measure(&text, LABEL_TEXT) + 14.0;
        let mut segs = net
            .and_then(|n| out.nets.iter().find(|w| w.net == n))
            .map(|n| n.segs.clone())
            .unwrap_or_default();
        // a rail may have no wire at all: onto one of its pins
        segs.extend(
            out.symbols
                .iter()
                .flat_map(|s| &s.pins)
                .filter(|p| p.net.is_some() && p.net == *net)
                .map(|p| (p.tip, p.root)),
        );
        let mut found = None;
        'search: for len in [20.0, 30.0, 40.0, 60.0, 80.0, 110.0, 150.0] {
            for s in &segs {
                let level = s.0.1 == s.1.1;
                let run = (s.1.0 - s.0.0).abs() + (s.1.1 - s.0.1).abs();
                let k = (run / G) as i32;
                // from the middle of the wire outwards
                for i in 0..=k {
                    let i = (k / 2 + if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 }).clamp(0, k);
                    let t = if k == 0 { 0.0 } else { i as f32 / k as f32 };
                    let at = (s.0.0 + (s.1.0 - s.0.0) * t, s.0.1 + (s.1.1 - s.0.1) * t);
                    for dir in [-1.0, 1.0] {
                        let (end, r) = if level {
                            let y = at.1 + dir * len;
                            let (y0, y1) = if dir < 0.0 {
                                (y - 18.0, y)
                            } else {
                                (y, y + 18.0)
                            };
                            ((at.0, y), (at.0 - w / 2.0, y0, at.0 + w / 2.0, y1))
                        } else {
                            let x = at.0 + dir * len;
                            let (x0, x1) = if dir < 0.0 { (x - w, x) } else { (x, x + w) };
                            ((x, at.1), (x0, at.1 - 9.0, x1, at.1 + 9.0))
                        };
                        let stem = seg_rect(
                            (at.0 + (end.0 - at.0) * 0.2, at.1 + (end.1 - at.1) * 0.2),
                            end,
                            1.0,
                        );
                        let clear =
                            |x: Rect| !hits(x, &solid) && !lines.iter().any(|l| overlaps(x, l.1));
                        if clear(grown(r, 2.0)) && clear(stem) {
                            found = Some((at, r, stem));
                            break 'search;
                        }
                    }
                }
            }
        }
        let (at, r) = match found {
            Some((at, r, stem)) => {
                solid.push(stem);
                (at, r)
            }
            // clipped to nothing: parked under the sheet
            None => {
                let low = solid.iter().map(|r| r.3).fold(0.0, f32::max) + 24.0;
                let x = out.tags.len() as f32 * (w + 12.0);
                ((x, low), (x, low, x + w, low + 18.0))
            }
        };
        solid.push(r);
        out.tags.push(Tag {
            uid: p.placed.uid,
            channel: channel(p),
            text,
            at,
            rect: r,
        });
    }

    // net labels above their wire
    for i in 0..out.nets.len() {
        if out.nets[i].rail {
            continue;
        }
        let widths = [("HIGH · 00.00 V", true), ("-00.0V", false)].map(|(v, level)| {
            (
                measure(&format!("{} · {v}", out.nets[i].name), LABEL_TEXT),
                level,
            )
        });
        let mut segs = out.nets[i].segs.clone();
        segs.sort_by(|a, b| crate::ui::dist(b.0, b.1).total_cmp(&crate::ui::dist(a.0, a.1)));
        let mut spot = None;
        'label: for ((w, level), s) in widths
            .iter()
            .flat_map(|w| segs.iter().map(move |s| (*w, s)))
        {
            let (x0, x1) = (s.0.0.min(s.1.0), s.0.0.max(s.1.0));
            let y = s.0.1;
            let mut tries: Vec<Rect> = Vec::new();
            if s.0.1 == s.1.1 {
                let mid = (x0 + x1 - w) / 2.0;
                let mut xs = vec![mid];
                let room = ((x1 - x0 - w).max(0.0) / G) as i32;
                xs.extend((0..=room).map(|k| x0 + k as f32 * G + 2.0));
                xs.extend([x0 + 2.0, x1 - w - 2.0]);
                for x in xs {
                    tries.push((x, y - 16.0, x + w, y - 3.0));
                }
                tries.push((mid, y + 3.0, mid + w, y + 16.0));
            } else {
                let (y0, y1) = (s.0.1.min(s.1.1), s.0.1.max(s.1.1));
                for k in 0..=((y1 - y0) / G) as i32 {
                    let y = y0 + k as f32 * G;
                    tries.push((x0 + 4.0, y - 7.0, x0 + 4.0 + w, y + 6.0));
                    tries.push((x0 - 4.0 - w, y - 7.0, x0 - 4.0, y + 6.0));
                }
            }
            for r in tries {
                if !hits(r, &solid) && !lines.iter().any(|l| overlaps(r, l.1)) {
                    spot = Some((r, level));
                    break 'label;
                }
            }
        }
        if let Some((r, level)) = spot {
            solid.push(r);
            out.nets[i].label = Some(r);
            out.nets[i].with_level = level;
        }
    }
    let mut b: Option<Rect> = None;
    for r in solid.iter().chain(lines.iter().map(|l| &l.1)) {
        b = Some(b.map_or(*r, |b| union(b, *r)));
    }
    out.bounds = b.unwrap_or((0.0, 0.0, 1.0, 1.0));
    out
}

/// `NET_D13`: after the board pin on the net, else a part's pin.
fn net_label(net: usize, netlist: &Netlist, all: &[Item]) -> String {
    let on = |i: &Item| {
        i.def
            .pins
            .iter()
            .find(|p| netlist.net(i.placed.uid, &p.id) == Some(net))
            .map(|p| p.name.clone())
    };
    if let Some(n) = all.iter().filter(|i| i.def.mcu.is_some()).find_map(on) {
        return format!("NET_{n}");
    }
    all.iter()
        .find_map(|i| on(i).map(|p| format!("NET_{}_{p}", i.refdes)))
        .unwrap_or_else(|| format!("NET_{net}"))
}

/// Merge a net's paths into straight pieces and find where three meet.
fn tidy(paths: &[Vec<Pt>], symbols: &[Symbol], net: usize) -> (Vec<(Pt, Pt)>, Vec<Pt>) {
    let key = |p: Pt| ((p.0 / G).round() as i32, (p.1 / G).round() as i32);
    let mut edges: BTreeSet<((i32, i32), bool)> = BTreeSet::new();
    for path in paths {
        for s in path.windows(2) {
            let (a, b) = (key(s[0]).min(key(s[1])), key(s[0]).max(key(s[1])));
            if a.1 == b.1 {
                edges.extend((a.0..b.0).map(|x| ((x, a.1), false)));
            } else {
                edges.extend((a.1..b.1).map(|y| ((a.0, y), true)));
            }
        }
    }
    let mut degree: BTreeMap<(i32, i32), u32> = BTreeMap::new();
    let mut segs = Vec::new();
    for &(n, down) in &edges {
        let next = if down { (n.0, n.1 + 1) } else { (n.0 + 1, n.1) };
        *degree.entry(n).or_default() += 1;
        *degree.entry(next).or_default() += 1;
        let before = if down { (n.0, n.1 - 1) } else { (n.0 - 1, n.1) };
        if edges.contains(&(before, down)) {
            continue;
        }
        let mut end = next;
        while edges.contains(&(end, down)) {
            end = if down {
                (end.0, end.1 + 1)
            } else {
                (end.0 + 1, end.1)
            };
        }
        let at = |p: (i32, i32)| (p.0 as f32 * G, p.1 as f32 * G);
        segs.push((at(n), at(end)));
    }
    // the pin's own lead counts too
    for p in symbols.iter().flat_map(|s| &s.pins) {
        if p.net == Some(net)
            && let Some(d) = degree.get_mut(&key(p.tip))
        {
            *d += 1;
        }
    }
    let dots = degree
        .into_iter()
        .filter(|(_, d)| *d > 2)
        .map(|(n, _)| (n.0 as f32 * G, n.1 as f32 * G))
        .collect();
    (segs, dots)
}

impl App {
    pub fn update_schematic(&mut self, fonts: &mut crate::gfx::Fonts) {
        if self.schematic.key == Some(self.generation) {
            return;
        }
        let l = layout(
            &self.project,
            &self.netlist,
            &|id| self.def(id),
            &mut |s, px| fonts.width(s, px),
        );
        self.schematic.layout = l;
        self.schematic.key = Some(self.generation);
    }

    pub fn draw_schematic(&mut self, g: &mut Gfx, r: (f32, f32, f32, f32), hits: &mut Hits) {
        let pal = self.pal;
        self.update_schematic(g.fonts);
        if self.schematic.view.fit {
            let b = self.schematic.layout.bounds;
            self.schematic.view.fit_to(grown(b, 10.0), (r.2, r.3), 1.6);
        }
        g.rect(r.0, r.1, r.2, r.3, pal.canvas);
        let cam = self.schematic.view.cam;
        let l = &self.schematic.layout;
        if l.symbols.is_empty() && l.tags.is_empty() {
            g.text(
                r.0 + r.2 / 2.0,
                r.1 + r.3 / 2.0,
                12.5,
                pal.muted,
                "Place parts on the Breadboard tab; the schematic follows live.",
                Align::Center,
            );
            return;
        }
        g.xf = Transform::from_translate(r.0, r.1)
            .pre_scale(cam.z, cam.z)
            .pre_translate(-cam.x, -cam.y);
        let volts = |net: usize| self.view.net_volts.get(net).copied().unwrap_or(0.0);
        let ink = pal.fg;
        let wire = pal.accent.mix(pal.fg, 0.25);
        for n in &l.nets {
            let v = volts(n.net);
            // a live net is brighter
            let c = if n.rail {
                ink.mix(pal.canvas, 0.25)
            } else if self.view.running && v > 1.0 {
                pal.ok
            } else {
                wire
            };
            let hovered = self.hover_net == Some(n.net);
            for s in &n.segs {
                if hovered {
                    g.line(s.0.0, s.0.1, s.1.0, s.1.1, pal.accent, 4.0);
                }
                g.line(s.0.0, s.0.1, s.1.0, s.1.1, c, 1.6);
            }
            for d in &n.dots {
                g.circle(d.0, d.1, 3.2, c, 1.0);
            }
            if let Some(b) = n.label {
                let value = if n.with_level {
                    self.level_text(n.net)
                } else {
                    format!("{v:.1}V")
                };
                let t = format!("{} · {value}", n.name);
                let ink = pal.accent2.readable_on(pal.canvas);
                g.text(b.0, b.1, LABEL_TEXT, ink, &t, Align::Left);
            }
        }
        for s in &l.symbols {
            if self.sel == Sel::Part(s.uid) {
                let b = grown(s.body, 6.0);
                g.rounded(b.0, b.1, b.2 - b.0, b.3 - b.1, 5.0, pal.accent, 0.12);
                g.rounded_stroke(b.0, b.1, b.2 - b.0, b.3 - b.1, 5.0, pal.accent, 1.2);
            }
            for p in &s.pins {
                let c = if p.net.is_some() {
                    ink
                } else {
                    ink.mix(pal.canvas, 0.55)
                };
                g.line(p.root.0, p.root.1, p.tip.0, p.tip.1, c, 1.4);
            }
            let st = self.view.states.get(&s.uid);
            let glow = st.map_or(0.0, |x| x.glow[0]);
            let part = self.project.part(s.uid);
            let color = part
                .and_then(|p| Some((p, self.def(&p.part)?)))
                .and_then(|(p, d)| prop(p, d, "color"))
                .unwrap_or("red");
            draw_symbol(
                g,
                s,
                ink,
                pal.elev,
                led_rgb(color),
                glow,
                st.is_some_and(|x| x.pressed),
            );
            let t = s.text_at;
            g.text(
                (t.0 + t.2) / 2.0,
                t.1,
                NAME_TEXT,
                ink,
                &s.text,
                Align::Center,
            );
        }
        for f in &l.flags {
            let (x, y) = f.at;
            match f.kind {
                FlagKind::Plus => {
                    let c = Rgb::hex(0xEF5350).readable_on(pal.canvas);
                    g.line(x, y, x, y - 8.0, c, 1.6);
                    g.line(x - 9.0, y - 8.0, x + 9.0, y - 8.0, c, 2.2);
                    g.text(x, y - 23.0, LABEL_TEXT, c, &f.text, Align::Center);
                }
                FlagKind::Ground => {
                    let c = ink;
                    g.line(x, y, x, y + 5.0, c, 1.6);
                    g.polygon(
                        &[(x - 8.0, y + 5.0), (x + 8.0, y + 5.0), (x, y + 13.0)],
                        c,
                        0.9,
                    );
                    g.text(x, y + 13.0, LABEL_TEXT, pal.muted, &f.text, Align::Center);
                }
                FlagKind::Net => {
                    let b = f.rect;
                    g.rounded_stroke(b.0, b.1, b.2 - b.0, b.3 - b.1 - 2.0, 3.0, wire, 1.2);
                    g.text(x, b.1 + 1.5, LABEL_TEXT, wire, &f.text, Align::Center);
                }
            }
        }
        for t in &l.tags {
            let c = CHANNEL[t.channel - 1];
            let b = t.rect;
            // the stem ends at the nearest edge of the flag
            let end = (t.at.0.clamp(b.0, b.2), t.at.1.clamp(b.1, b.3));
            g.line(t.at.0, t.at.1, end.0, end.1, c, 1.4);
            g.circle(t.at.0, t.at.1, 2.6, c, 1.0);
            g.rounded(b.0, b.1, b.2 - b.0, b.3 - b.1, 4.0, c, 0.95);
            if self.sel == Sel::Part(t.uid) {
                let b = grown(b, 3.0);
                g.rounded_stroke(b.0, b.1, b.2 - b.0, b.3 - b.1, 6.0, pal.fg, 1.4);
            }
            g.text(
                (b.0 + b.2) / 2.0,
                b.1 + 3.5,
                LABEL_TEXT,
                Rgb(12, 14, 18),
                &t.text,
                Align::Center,
            );
        }
        g.xf = Transform::identity();
        self.sheet_toolbar(
            g,
            r,
            &[
                ("Auto-Layout Schematic", Action::SchematicLayout, false),
                ("Fit", Action::ResetZoom, self.schematic.view.fit),
            ],
            "drag symbols · R rotates · wheel zooms",
            hits,
        );
        if let Some(net) = self.hover_net.filter(|n| *n < self.netlist.nets.len()) {
            self.net_badge(g, r, net, None);
        }
    }
}

/// One symbol; `st` numbers are its live state.
fn draw_symbol(g: &mut Gfx, s: &Symbol, ink: Rgb, fill: Rgb, led: Rgb, glow: f32, pressed: bool) {
    let t = |x: f32, y: f32| {
        let p = turn((x, y), s.spot.rot, s.block);
        (p.0 + s.spot.x, p.1 + s.spot.y)
    };
    let line = |g: &mut Gfx, a: Pt, b: Pt, w: f32| {
        let (a, b) = (t(a.0, a.1), t(b.0, b.1));
        g.line(a.0, a.1, b.0, b.1, ink, w);
    };
    let arrow = |g: &mut Gfx, a: Pt, b: Pt| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let n = dx.hypot(dy).max(0.1);
        let (ux, uy) = (dx / n, dy / n);
        let base = (b.0 - ux * 5.0, b.1 - uy * 5.0);
        let p = [
            t(b.0, b.1),
            t(base.0 - uy * 2.8, base.1 + ux * 2.8),
            t(base.0 + uy * 2.8, base.1 - ux * 2.8),
        ];
        let (q, e) = (t(a.0, a.1), t(base.0, base.1));
        g.line(q.0, q.1, e.0, e.1, ink, 1.4);
        g.polygon(&p, ink, 1.0);
    };
    let zigzag = |g: &mut Gfx| {
        let mut pts = vec![t(-30.0, 0.0)];
        for i in 0..6 {
            let x = -25.0 + i as f32 * 10.0;
            pts.push(t(x, if i % 2 == 0 { -7.0 } else { 7.0 }));
        }
        pts.push(t(30.0, 0.0));
        g.polyline(&pts, ink, 1.7, 1.0);
    };
    if s.block {
        let b = s.body;
        g.rounded(b.0, b.1, b.2 - b.0, b.3 - b.1, 3.0, fill, 1.0);
        g.rounded_stroke(b.0, b.1, b.2 - b.0, b.3 - b.1, 3.0, ink, 1.6);
        for p in &s.pins {
            let c = if p.net.is_some() {
                ink
            } else {
                ink.mix(fill, 0.45)
            };
            if p.root.0 < s.spot.x {
                g.text(
                    p.root.0 + 6.0,
                    p.root.1 - 7.0,
                    PIN_TEXT,
                    c,
                    &p.name,
                    Align::Left,
                );
            } else {
                g.text(
                    p.root.0 - 6.0,
                    p.root.1 - 7.0,
                    PIN_TEXT,
                    c,
                    &p.name,
                    Align::Right,
                );
            }
        }
        if matches!(s.kind, Kind::Servo | Kind::Stepper) {
            g.ring(s.spot.x, s.spot.y, 13.0, ink, 1.6);
            g.text(s.spot.x, s.spot.y - 8.0, 13.0, ink, "M", Align::Center);
        }
        return;
    }
    match s.kind {
        Kind::Resistor => zigzag(g),
        Kind::Ldr => {
            zigzag(g);
            arrow(g, (-16.0, -26.0), (-6.0, -12.0));
            arrow(g, (-4.0, -26.0), (6.0, -12.0));
        }
        Kind::Pot => {
            zigzag(g);
            arrow(g, (0.0, -20.0), (0.0, -7.0));
        }
        Kind::Led => {
            if glow > 0.02 {
                let c = t(0.0, 0.0);
                g.glow(c.0, c.1, 30.0, led, glow.clamp(0.25, 1.0));
            }
            let tri = [t(-11.0, -11.0), t(-11.0, 11.0), t(9.0, 0.0)];
            g.polygon(&tri, if glow > 0.02 { led } else { fill }, 1.0);
            g.polyline(&[tri[0], tri[1], tri[2], tri[0]], ink, 1.6, 1.0);
            line(g, (9.0, -11.0), (9.0, 11.0), 1.8);
            line(g, (-14.0, 0.0), (-11.0, 0.0), 1.4);
            line(g, (9.0, 0.0), (18.0, 0.0), 1.4);
            arrow(g, (0.0, -13.0), (8.0, -23.0));
            arrow(g, (8.0, -13.0), (16.0, -23.0));
        }
        Kind::Capacitor => {
            line(g, (-4.0, -13.0), (-4.0, 13.0), 2.0);
            line(g, (4.0, -13.0), (4.0, 13.0), 2.0);
        }
        Kind::Button => {
            let y = if pressed { -3.0 } else { -9.0 };
            line(g, (-18.0, y), (18.0, y), 1.8);
            line(g, (0.0, y), (0.0, y - 7.0), 1.8);
            for x in [-17.0, 17.0] {
                let c = t(x, 0.0);
                g.ring(c.0, c.1, 3.0, ink, 1.4);
            }
        }
        Kind::Switch => {
            line(g, (-17.0, 0.0), (15.0, -9.0), 1.8);
            for p in [(-17.0, 0.0), (17.0, -10.0), (17.0, 10.0)] {
                let c = t(p.0, p.1);
                g.ring(c.0, c.1, 3.0, ink, 1.4);
            }
        }
        Kind::DcMotor | Kind::Buzzer => {
            let c = t(0.0, 0.0);
            let motor = s.kind == Kind::DcMotor;
            g.ring(c.0, c.1, if motor { 20.0 } else { 16.0 }, ink, 1.7);
            let label = if motor { "M" } else { "BZ" };
            let size = if motor { 17.0 } else { 12.0 };
            g.text(c.0, c.1 - size * 0.62, size, ink, label, Align::Center);
        }
        Kind::Supply => {
            line(g, (-3.0, -7.0), (-3.0, 7.0), 2.6);
            line(g, (3.0, -14.0), (3.0, 14.0), 1.8);
            line(g, (-8.0, 0.0), (-3.0, 0.0), 1.4);
            line(g, (3.0, 0.0), (8.0, 0.0), 1.4);
            let p = t(15.0, -9.0);
            g.text(p.0, p.1 - 7.0, 11.0, ink, "+", Align::Center);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;
    use lowlvl_sim_core::part::catalog;

    fn build(p: &Project) -> Layout {
        let defs = catalog();
        let find = |id: &str| defs.iter().find(|d| d.id == id);
        let n = Netlist::build(p, &find);
        let mut fonts = crate::gfx::Fonts::new();
        layout(p, &n, &find, &mut |s, px| fonts.width(s, px))
    }

    /// Everything that must keep clear of everything else.
    fn check(name: &str, l: &Layout) {
        let mut boxes: Vec<(String, Rect)> = Vec::new();
        for s in &l.symbols {
            boxes.push((s.refdes.clone(), s.body));
            boxes.push((s.text.clone(), s.text_at));
        }
        boxes.extend(l.flags.iter().map(|f| (f.text.clone(), f.rect)));
        boxes.extend(l.tags.iter().map(|t| (t.text.clone(), t.rect)));
        boxes.extend(
            l.nets
                .iter()
                .filter_map(|n| Some((n.name.clone(), n.label?))),
        );
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                assert!(!overlaps(a.1, b.1), "{name}: {a:?} on {b:?}");
            }
        }
        for n in &l.nets {
            for s in &n.segs {
                assert!(s.0.0 == s.1.0 || s.0.1 == s.1.1, "{name}: slanted {s:?}");
                let r = seg_rect(s.0, s.1, 0.5);
                for b in boxes
                    .iter()
                    .filter(|b| !l.flags.iter().any(|f| f.rect == b.1))
                {
                    assert!(!overlaps(r, b.1), "{name}: {} through {b:?}", n.name);
                }
                // different nets may cross, never share a line
                for m in l.nets.iter().filter(|m| m.net != n.net) {
                    for t in &m.segs {
                        let level = |s: &(Pt, Pt)| s.0.1 == s.1.1;
                        if level(s) == level(t) {
                            let q = seg_rect(t.0, t.1, 0.5);
                            assert!(!overlaps(r, q), "{name}: {} on {}", n.name, m.name);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_example_gives_a_clean_sheet() {
        let examples = templates::EXAMPLES.iter().enumerate();
        let sheets = examples.map(|(i, e)| (e.title, templates::build(i)));
        for (name, p) in sheets.chain(templates::lessons()) {
            let l = build(&p);
            check(name, &l);
            for n in l.nets.iter().filter(|n| !n.rail) {
                assert!(n.label.is_some(), "{name}: {} has no label", n.name);
            }
            let named = l.flags.iter().filter(|f| f.kind == FlagKind::Net).count();
            assert_eq!(named, 0, "{name}: a wire found no way");
        }
    }

    #[test]
    fn pin_labels_never_touch() {
        let mut fonts = crate::gfx::Fonts::new();
        for d in catalog().iter().filter(|d| d.kind != Kind::Breadboard) {
            let s = shape(d, &mut |s, px| fonts.width(s, px));
            let ids: usize = s.pins.iter().map(|p| p.0.len()).sum();
            if d.kind != Kind::Probe {
                assert_eq!(ids, d.pins.len(), "{}: every pin once", d.id);
            }
            for p in &s.pins {
                assert!(p.2.0 % G == 0.0 && p.2.1 % G == 0.0, "{} {p:?}", d.id);
            }
            if !s.block {
                continue;
            }
            let labels: Vec<Rect> = s
                .pins
                .iter()
                .map(|p| {
                    let w = fonts.width(&p.1, PIN_TEXT);
                    let x = if p.3.0 < 0.0 {
                        p.3.0 + 6.0
                    } else {
                        p.3.0 - 6.0 - w
                    };
                    (x, p.3.1 - 7.0, x + w, p.3.1 + 7.0)
                })
                .collect();
            for (i, a) in labels.iter().enumerate() {
                for b in &labels[i + 1..] {
                    assert!(!overlaps(*a, *b), "{}: {a:?} {b:?}", d.id);
                }
            }
        }
    }

    #[test]
    fn a_board_has_supply_and_analog_left_and_digital_right() {
        let defs = catalog();
        let uno = defs.iter().find(|d| d.id == "arduino-uno-r3").unwrap();
        let s = shape(uno, &mut |s, px| s.len() as f32 * px * 0.6);
        let side = |n: &str| s.pins.iter().find(|p| p.1 == n).unwrap().2.0;
        for n in ["5V", "3.3V", "VIN", "GND", "A0", "A4 / SDA"] {
            assert!(side(n) < 0.0, "{n}");
        }
        for n in ["D0", "D2", "D13"] {
            assert!(side(n) > 0.0, "{n}");
        }
    }

    #[test]
    fn probes_are_flags_and_boards_are_u1() {
        let l = build(&templates::build(0));
        assert_eq!(l.symbols[0].refdes, "U1");
        assert!(l.symbols.iter().all(|s| s.kind != Kind::Probe));
        assert!(l.symbols.iter().all(|s| s.kind != Kind::Breadboard));
        let mut tags: Vec<&str> = l.tags.iter().map(|t| t.text.as_str()).collect();
        tags.sort();
        assert_eq!(tags, ["TP1 · CH1", "TP2 · CH2"]);
        // each on its own net's wire
        for t in &l.tags {
            let on = l.nets.iter().any(|n| {
                n.segs
                    .iter()
                    .any(|s| overlaps(seg_rect(s.0, s.1, 0.5), seg_rect(t.at, t.at, 0.5)))
            });
            assert!(on, "{}", t.text);
        }
    }

    #[test]
    fn a_probe_on_a_rail_is_clipped_to_one_of_its_pins() {
        let mut p = templates::build(1);
        // onto the XIAO's 3V3 pin
        let probe = p
            .parts
            .iter_mut()
            .find(|x| x.part == "scope-probe")
            .unwrap();
        (probe.x, probe.y) = (3.0, 6.0);
        let l = build(&p);
        check("rail probe", &l);
        let at = l.tags[0].at;
        let on = l.symbols.iter().flat_map(|s| &s.pins).any(|q| {
            q.net.is_some() && overlaps(seg_rect(q.root, q.tip, 0.5), seg_rect(at, at, 0.5))
        });
        assert!(on, "{at:?}");
    }

    #[test]
    fn three_way_joints_get_a_dot() {
        let paths = vec![
            vec![(0.0, 0.0), (40.0, 0.0)],
            vec![(20.0, 0.0), (20.0, 30.0)],
        ];
        let (segs, dots) = tidy(&paths, &[], 0);
        assert_eq!(segs.len(), 2);
        assert_eq!(dots, [(20.0, 0.0)]);
    }

    #[test]
    fn a_dragged_symbol_keeps_its_wires_and_its_place() {
        let mut p = templates::build(0);
        let l = build(&p);
        let led = l.symbols.iter().find(|s| s.kind == Kind::Led).unwrap();
        for (dx, dy, rot) in [(60.0, 90.0, 1), (-700.0, 40.0, 0), (30.0, -160.0, 3)] {
            let to = Spot {
                x: led.spot.x + dx,
                y: led.spot.y + dy,
                rot,
            };
            p.schematic.insert(led.uid, to);
            let m = build(&p);
            let s = m.symbols.iter().find(|s| s.uid == led.uid).unwrap();
            assert_eq!(s.spot, to);
            for pin in &s.pins {
                let n = m.nets.iter().find(|n| Some(n.net) == pin.net).unwrap();
                assert!(
                    n.segs.iter().any(|q| q.0 == pin.tip || q.1 == pin.tip),
                    "{dx},{dy}: {} is loose",
                    pin.name
                );
            }
        }
    }
}
