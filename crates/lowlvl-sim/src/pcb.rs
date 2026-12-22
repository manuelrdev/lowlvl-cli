// SPDX-License-Identifier: Apache-2.0
//! The PCB Layout tab: real footprints packed on a board that fits them,
//! and copper on two layers from a small maze router (0.05" grid, 45°
//! corners, vias). Units are 0.1", as on the breadboard.

use crate::app::{Action, App, Hits, Sel};
use crate::gfx::{Align, Gfx, Rgb};
use crate::sheet::{DefFn, Pt, Rect, SheetCam, grown, items, overlaps, union, value};
use lowlvl_sim_core::part::{Kind, PartDef};
use lowlvl_sim_core::project::{Netlist, Project, Spot};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use tiny_skia::Transform;

const GRID: f32 = 0.5;
pub const PAD_R: f32 = 0.31;
const DRILL_R: f32 = 0.16;
const TRACK: f32 = 0.2;
const VIA_R: f32 = 0.24;
/// Board edge to the parts; the mounting holes stand in the corners.
const EDGE: f32 = 2.6;
const HOLE_R: f32 = 0.63;
const SILK: f32 = 0.95;

#[derive(Debug, Clone)]
pub struct Pad {
    pub at: Pt,
    pub net: Option<usize>,
    pub first: bool,
    pub name: String,
}

/// What the silkscreen draws inside a courtyard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Silk {
    Resistor,
    Led,
    Round,
    Box,
}

#[derive(Debug, Clone)]
pub struct Footprint {
    pub uid: u32,
    pub refdes: String,
    pub value: String,
    pub spot: Spot,
    pub silk: Silk,
    pub court: Rect,
    pub pads: Vec<Pad>,
    /// Where the designator is printed.
    pub text_at: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub net: usize,
    /// 0 = F.Cu, 1 = B.Cu
    pub layer: usize,
    pub pts: Vec<Pt>,
}

#[derive(Debug, Clone, Default)]
pub struct Copper {
    pub tracks: Vec<Track>,
    pub vias: Vec<(usize, Pt)>,
    /// Connections that found no way.
    pub open: Vec<(usize, Pt, Pt)>,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub parts: Vec<Footprint>,
    pub outline: Rect,
    /// Every connection as the crow flies.
    pub air: Vec<(usize, Pt, Pt)>,
    pub copper: Copper,
    pub names: BTreeMap<usize, String>,
}

pub struct Board {
    pub view: SheetCam,
    pub ratsnest: bool,
    pub routed: bool,
    /// 0 = both, 1 = top, 2 = bottom.
    pub layers: u8,
    pub layout: Layout,
    key: Option<(u64, bool)>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            view: SheetCam::default(),
            ratsnest: false,
            routed: true,
            layers: 0,
            layout: Layout::default(),
            key: None,
        }
    }
}

impl Board {
    pub fn refit(&mut self) {
        self.view.fit = true;
        self.key = None;
    }

    pub fn hit(&self, w: Pt) -> Option<(u32, Spot)> {
        // the smallest one: a part may lie inside a shield's outline
        self.layout
            .parts
            .iter()
            .filter(|p| {
                let r = grown(p.court, 0.2);
                w.0 >= r.0 && w.0 <= r.2 && w.1 >= r.1 && w.1 <= r.3
            })
            .min_by(|a, b| {
                let area = |p: &Footprint| (p.court.2 - p.court.0) * (p.court.3 - p.court.1);
                area(a).total_cmp(&area(b))
            })
            .map(|p| (p.uid, p.spot))
    }

    pub fn spot(&self, uid: u32) -> Option<Spot> {
        self.layout
            .parts
            .iter()
            .find(|p| p.uid == uid)
            .map(|p| p.spot)
    }
}

/// Pads (relative to pad 1), courtyard and outline style of a part.
struct Shape {
    pads: Vec<(String, String, Pt)>,
    court: Rect,
    silk: Silk,
}

fn shape(d: &PartDef) -> Option<Shape> {
    let first = d.pins.first()?;
    let snap = |v: f32| (v / GRID).round() * GRID;
    let rel = |x: f32, y: f32| (snap(x - first.x), snap(y - first.y));
    // parts at the end of a cable get a connector: pads in one row
    let header = |pitch: f32| -> Vec<(String, String, Pt)> {
        let mut pins: Vec<_> = d.pins.iter().collect();
        pins.sort_by(|a, b| {
            (a.x, a.y)
                .partial_cmp(&(b.x, b.y))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        pins.iter()
            .enumerate()
            .map(|(i, p)| (p.id.clone(), p.name.clone(), (i as f32 * pitch, 0.0)))
            .collect()
    };
    let as_drawn = || -> Vec<(String, String, Pt)> {
        d.pins
            .iter()
            .map(|p| (p.id.clone(), p.name.clone(), rel(p.x, p.y)))
            .collect()
    };
    let around = |pads: &[(String, String, Pt)], m: f32| {
        let mut b = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for p in pads {
            b = union(b, (p.2.0, p.2.1, p.2.0, p.2.1));
        }
        grown(b, m)
    };
    let (pads, court, silk) = match d.kind {
        Kind::Resistor => {
            let p = as_drawn();
            let c = around(&p, 0.5);
            (p, c, Silk::Resistor)
        }
        Kind::Led => {
            let p = as_drawn();
            let mid = p.iter().map(|q| q.2.0).sum::<f32>() / p.len() as f32;
            (p, (mid - 1.15, -1.15, mid + 1.15, 1.15), Silk::Led)
        }
        Kind::Capacitor | Kind::Ldr | Kind::Buzzer if d.pins.len() == 2 => {
            let p = as_drawn();
            let mid = p.iter().map(|q| q.2.0).sum::<f32>() / 2.0;
            let r = if d.kind == Kind::Buzzer { 2.0 } else { 1.5 };
            (p, (mid - r, -r, mid + r, r), Silk::Round)
        }
        Kind::Servo | Kind::Stepper => {
            let p = header(1.0);
            let c = around(&p, 0.6);
            (p, c, Silk::Box)
        }
        Kind::DcMotor | Kind::Supply => {
            let p = header(2.0);
            let c = around(&p, 1.0);
            (p, c, Silk::Box)
        }
        _ => {
            // modules: their own outline
            let p = as_drawn();
            let o = rel(0.0, 0.0);
            let body = (o.0, o.1, o.0 + d.size.0, o.1 + d.size.1);
            let c = union(body, around(&p, 0.6));
            (p, c, Silk::Box)
        }
    };
    Some(Shape { pads, court, silk })
}

fn turn(p: Pt, rot: u8) -> Pt {
    match rot % 4 {
        1 => (-p.1, p.0),
        2 => (-p.0, -p.1),
        3 => (p.1, -p.0),
        _ => p,
    }
}

fn turn_rect(r: Rect, rot: u8) -> Rect {
    let (a, b) = (turn((r.0, r.1), rot), turn((r.2, r.3), rot));
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// Pack the footprints: the largest at the left, the others in columns
/// beside it, with room for a designator above each and tracks between.
fn arrange(shapes: &[Shape]) -> Vec<Spot> {
    let gap = 1.0;
    let above = SILK + 0.5;
    let size = |s: &Shape| (s.court.2 - s.court.0, s.court.3 - s.court.1);
    let mut order: Vec<usize> = (0..shapes.len()).collect();
    let area = |i: usize| {
        let (w, h) = size(&shapes[i]);
        w * h
    };
    order.sort_by(|a, b| area(*b).total_cmp(&area(*a)).then(a.cmp(b)));
    let total: f32 = order
        .iter()
        .map(|i| {
            let (w, h) = size(&shapes[*i]);
            (w + gap) * (h + gap + above)
        })
        .sum();
    let tallest = order
        .iter()
        .map(|i| size(&shapes[*i]).1 + above)
        .fold(0.0, f32::max);
    let limit = tallest.max((total * 0.8).sqrt());
    let mut out = vec![Spot::default(); shapes.len()];
    let (mut x, mut y, mut wide) = (0.0f32, 0.0f32, 0.0f32);
    for i in order {
        let s = &shapes[i];
        let (w, h) = size(s);
        if y > 0.0 && y + above + h > limit + 0.01 {
            x += wide + gap;
            y = 0.0;
            wide = 0.0;
        }
        let up = |v: f32| (v / GRID).ceil() * GRID;
        out[i] = Spot {
            x: up(x - s.court.0),
            y: up(y + above - s.court.1),
            rot: 0,
        };
        y += above + h + gap;
        wide = wide.max(w);
    }
    out
}

/// Prim's minimum spanning tree over points (edges as index pairs).
pub fn mst(pts: &[Pt]) -> Vec<(usize, usize)> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let mut in_tree = vec![false; n];
    let mut best = vec![(f32::MAX, 0usize); n];
    in_tree[0] = true;
    for (j, b) in best.iter_mut().enumerate().skip(1) {
        *b = (crate::ui::dist(pts[0], pts[j]), 0);
    }
    let mut edges = Vec::new();
    for _ in 1..n {
        let Some(k) = (0..n)
            .filter(|&i| !in_tree[i])
            .min_by(|&a, &b| best[a].0.total_cmp(&best[b].0))
        else {
            break;
        };
        in_tree[k] = true;
        edges.push((best[k].1, k));
        for j in 0..n {
            if !in_tree[j] {
                let d = crate::ui::dist(pts[k], pts[j]);
                if d < best[j].0 {
                    best[j] = (d, k);
                }
            }
        }
    }
    edges
}

const DIRS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Copper on the routing grid: net + 1 per node and layer (0 = free,
/// `u32::MAX` = nobody's), with what kind of copper it is.
struct Maze {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    pad: Vec<u32>,
    track: [Vec<u32>; 2],
    via: Vec<u32>,
}

type Node = (usize, usize);

impl Maze {
    fn node(&self, p: Pt) -> Option<usize> {
        let x = (p.0 / GRID).round() as i32 - self.x0;
        let y = (p.1 / GRID).round() as i32 - self.y0;
        self.index(x, y)
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h)
            .then(|| y as usize * self.w + x as usize)
    }

    fn at(&self, n: usize) -> Pt {
        (
            ((n % self.w) as i32 + self.x0) as f32 * GRID,
            ((n / self.w) as i32 + self.y0) as f32 * GRID,
        )
    }

    fn near(&self, n: usize, dx: i32, dy: i32) -> Option<usize> {
        self.index((n % self.w) as i32 + dx, (n / self.w) as i32 + dy)
    }

    fn free(&self, l: usize, n: usize, net: u32) -> bool {
        [self.pad[n], self.track[l][n], self.via[n]]
            .iter()
            .all(|v| *v == 0 || *v == net)
    }

    /// Room for a via: nothing of another net on or right beside it.
    fn via_fits(&self, n: usize, net: u32) -> bool {
        self.pad[n] == 0
            && (0..2).all(|l| self.free(l, n, net))
            && DIRS.iter().all(|d| {
                self.near(n, d.0, d.1).is_some_and(|m| {
                    let ok = |v: u32| v == 0 || v == net;
                    ok(self.pad[m]) && ok(self.via[m])
                })
            })
    }

    /// A 45° step passes 0.035" from two nodes: no other net's pad or via
    /// may stand there, nor a track cross between them.
    fn diagonal_fits(&self, l: usize, n: usize, d: (i32, i32), net: u32) -> bool {
        let (Some(a), Some(b)) = (self.near(n, d.0, 0), self.near(n, 0, d.1)) else {
            return false;
        };
        let ok = |v: u32| v == 0 || v == net;
        let round = |m: usize| ok(self.pad[m]) && ok(self.via[m]);
        let (ta, tb) = (self.track[l][a], self.track[l][b]);
        round(a) && round(b) && (ok(ta) || ok(tb) || ta != tb)
    }

    fn route(&self, from: &BTreeSet<Node>, to: usize, net: u32) -> Option<Vec<Node>> {
        let cells = self.w * self.h;
        // state: layer, node, direction of travel (8 = just started)
        let id = |l: usize, n: usize, d: usize| (l * cells + n) * 9 + d;
        let mut cost = vec![u32::MAX; cells * 18];
        let mut prev = vec![u32::MAX; cells * 18];
        let mut heap = BinaryHeap::new();
        let goal = self.at(to);
        // octile distance: never more than the real cost
        let ahead = |n: usize| {
            let p = self.at(n);
            let (dx, dy) = ((p.0 - goal.0).abs() / GRID, (p.1 - goal.1).abs() / GRID);
            (dx.max(dy) * 10.0 + dx.min(dy) * 4.0) as u32
        };
        for &(l, n) in from {
            let s = id(l, n, 8);
            cost[s] = 0;
            heap.push(Reverse((ahead(n), s)));
        }
        while let Some(Reverse((f, s))) = heap.pop() {
            let (ln, d) = (s / 9, s % 9);
            let (l, n) = (ln / cells, ln % cells);
            let c = cost[s];
            if f > c.saturating_add(ahead(n)) {
                continue;
            }
            if n == to {
                let mut path = vec![(l, n)];
                let mut s = s;
                while prev[s] != u32::MAX {
                    s = prev[s] as usize;
                    path.push((s / 9 / cells, s / 9 % cells));
                }
                path.reverse();
                return Some(path);
            }
            let mut push = |t: usize, m: usize, nc: u32| {
                if nc < cost[t] {
                    cost[t] = nc;
                    prev[t] = s as u32;
                    heap.push(Reverse((nc + ahead(m), t)));
                }
            };
            for (k, dir) in DIRS.iter().enumerate() {
                let turn = if d == 8 {
                    0
                } else {
                    let t = (k as i32 - d as i32).rem_euclid(8);
                    t.min(8 - t)
                };
                // 45° bends only
                if turn > 1 {
                    continue;
                }
                let Some(m) = self.near(n, dir.0, dir.1) else {
                    continue;
                };
                if !self.free(l, m, net) {
                    continue;
                }
                let slant = dir.0 != 0 && dir.1 != 0;
                if slant && !self.diagonal_fits(l, n, *dir, net) {
                    continue;
                }
                let mut nc = c + if slant { 14 } else { 10 } + turn as u32 * 4;
                // the top prefers to run across, the bottom up and down
                if (l == 0 && dir.0 == 0) || (l == 1 && dir.1 == 0) {
                    nc += 2;
                }
                push(id(l, m, k), m, nc);
            }
            if self.via_fits(n, net) {
                push(id(1 - l, n, 8), n, c + 45);
            } else if self.pad[n] == net {
                // a through-hole pad is on both layers
                push(id(1 - l, n, 8), n, c);
            }
        }
        None
    }

    fn lay(&mut self, path: &[Node], net: u32) {
        for (i, &(l, n)) in path.iter().enumerate() {
            self.track[l][n] = net;
            if i > 0 && path[i - 1].1 == n && path[i - 1].0 != l && self.pad[n] == 0 {
                self.via[n] = net;
            }
        }
    }
}

/// Route every net, shortest connections first; nets that found no way go
/// first in the next round.
fn autoroute(parts: &[Footprint], area: Rect, holes: &[Pt]) -> Copper {
    let mut nets: BTreeMap<usize, Vec<Pt>> = BTreeMap::new();
    for p in parts.iter().flat_map(|p| &p.pads) {
        if let Some(n) = p.net {
            nets.entry(n).or_default().push(p.at);
        }
    }
    nets.retain(|_, v| v.len() > 1);
    let (x0, y0) = ((area.0 / GRID).ceil() as i32, (area.1 / GRID).ceil() as i32);
    let w = ((area.2 / GRID).floor() as i32 - x0 + 1).max(1) as usize;
    let h = ((area.3 / GRID).floor() as i32 - y0 + 1).max(1) as usize;
    let cells = w * h;
    let mut fresh = Maze {
        x0,
        y0,
        w,
        h,
        pad: vec![0; cells],
        track: [vec![0; cells], vec![0; cells]],
        via: vec![0; cells],
    };
    for p in parts.iter().flat_map(|p| &p.pads) {
        if let Some(n) = fresh.node(p.at) {
            let id = p.net.map_or(u32::MAX, |n| n as u32 + 1);
            // two parts on the same spot: nobody may use it
            let same = fresh.pad[n] == 0 || fresh.pad[n] == id;
            fresh.pad[n] = if same { id } else { u32::MAX };
        }
    }
    for n in 0..cells {
        let p = fresh.at(n);
        if holes.iter().any(|h| crate::ui::dist(*h, p) < HOLE_R + 0.4) {
            fresh.pad[n] = u32::MAX;
        }
    }
    let length = |pts: &[Pt]| -> f32 {
        mst(pts)
            .iter()
            .map(|(a, b)| crate::ui::dist(pts[*a], pts[*b]))
            .sum()
    };
    let mut order: Vec<usize> = nets.keys().copied().collect();
    order.sort_by(|a, b| length(&nets[a]).total_cmp(&length(&nets[b])));
    let mut best: Option<Copper> = None;
    for _ in 0..6 {
        let mut maze = Maze {
            pad: fresh.pad.clone(),
            track: fresh.track.clone(),
            via: fresh.via.clone(),
            ..fresh
        };
        let mut out = Copper::default();
        for &net in &order {
            let pts = &nets[&net];
            let id = net as u32 + 1;
            let mut tree: BTreeSet<Node> = BTreeSet::new();
            let both = |t: &mut BTreeSet<Node>, n: usize| {
                t.insert((0, n));
                t.insert((1, n));
            };
            if let Some(n) = maze.node(pts[0]) {
                both(&mut tree, n);
            }
            for (a, b) in mst(pts) {
                let path = maze
                    .node(pts[b])
                    .filter(|n| maze.pad[*n] == id)
                    .and_then(|to| maze.route(&tree, to, id));
                let Some(path) = path else {
                    out.open.push((net, pts[a], pts[b]));
                    if let Some(n) = maze.node(pts[b]) {
                        both(&mut tree, n);
                    }
                    continue;
                };
                maze.lay(&path, id);
                // one track per layer change, straight runs merged
                let mut run: Vec<Pt> = Vec::new();
                for (i, &(l, n)) in path.iter().enumerate() {
                    let p = maze.at(n);
                    if i > 0 && path[i - 1].0 != l {
                        if maze.via[n] == id && !out.vias.contains(&(net, p)) {
                            out.vias.push((net, p));
                        }
                        push_track(&mut out, net, path[i - 1].0, std::mem::take(&mut run));
                    }
                    run.push(p);
                    tree.insert((l, n));
                    if maze.via[n] == id || maze.pad[n] == id {
                        both(&mut tree, n);
                    }
                }
                if let Some(last) = path.last() {
                    push_track(&mut out, net, last.0, run);
                }
            }
        }
        let failed: Vec<usize> = out.open.iter().map(|o| o.0).collect();
        let better = best.as_ref().is_none_or(|b| out.open.len() < b.open.len());
        if better {
            best = Some(out);
        }
        if failed.is_empty() {
            break;
        }
        order.sort_by_key(|n| !failed.contains(n));
    }
    best.unwrap_or_default()
}

fn push_track(out: &mut Copper, net: usize, layer: usize, run: Vec<Pt>) {
    let mut pts: Vec<Pt> = Vec::new();
    for p in run {
        if pts.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = pts[..] {
            let (u, v) = ((b.0 - a.0, b.1 - a.1), (p.0 - b.0, p.1 - b.1));
            if (u.0 * v.1 - u.1 * v.0).abs() < 1e-3 && u.0 * v.0 + u.1 * v.1 > 0.0 {
                pts.pop();
            }
        }
        pts.push(p);
    }
    if pts.len() > 1 {
        out.tracks.push(Track { net, layer, pts });
    }
}

/// The four mounting holes of a board outline.
pub fn holes(o: Rect) -> [Pt; 4] {
    let m = 1.25;
    [
        (o.0 + m, o.1 + m),
        (o.2 - m, o.1 + m),
        (o.2 - m, o.3 - m),
        (o.0 + m, o.3 - m),
    ]
}

pub fn layout<'a>(
    project: &'a Project,
    netlist: &Netlist,
    defs: &DefFn<'a>,
    routed: bool,
    text_w: &mut dyn FnMut(&str, f32) -> f32,
) -> Layout {
    let mut out = Layout::default();
    let list: Vec<_> = items(project, defs)
        .into_iter()
        .filter(|i| i.def.kind != Kind::Probe)
        .filter_map(|i| shape(i.def).map(|s| (i, s)))
        .collect();
    if list.is_empty() {
        return out;
    }
    let (list, shapes): (Vec<_>, Vec<_>) = list.into_iter().unzip();
    let auto = arrange(&shapes);
    for ((i, s), spot) in list.iter().zip(&shapes).zip(auto) {
        let spot = project.pcb.get(&i.placed.uid).copied().unwrap_or(spot);
        let c = turn_rect(s.court, spot.rot);
        out.parts.push(Footprint {
            uid: i.placed.uid,
            refdes: i.refdes.clone(),
            value: value(i.placed, i.def),
            spot,
            silk: s.silk,
            court: (c.0 + spot.x, c.1 + spot.y, c.2 + spot.x, c.3 + spot.y),
            pads: s
                .pads
                .iter()
                .enumerate()
                .map(|(k, p)| {
                    let t = turn(p.2, spot.rot);
                    Pad {
                        at: (t.0 + spot.x, t.1 + spot.y),
                        net: netlist.net(i.placed.uid, &p.0),
                        first: k == 0,
                        name: p.1.clone(),
                    }
                })
                .collect(),
            text_at: Rect::default(),
        });
    }
    // a net inside one part (GND/GND2 of a board) needs no copper
    let mut users: BTreeMap<usize, BTreeSet<u32>> = BTreeMap::new();
    for p in &out.parts {
        for pad in &p.pads {
            if let Some(n) = pad.net {
                users.entry(n).or_default().insert(p.uid);
            }
        }
    }
    for p in out.parts.iter_mut().flat_map(|p| &mut p.pads) {
        p.net = p.net.filter(|n| users[n].len() > 1);
    }
    // pads joined inside a module need one connection, not one each: keep
    // the pad that is nearest to the others
    let mut spare: Vec<Pt> = Vec::new();
    for (net, _) in users.iter().filter(|(_, u)| u.len() > 1) {
        for (k, i) in list.iter().enumerate() {
            let on = |k: usize| {
                out.parts[k]
                    .pads
                    .iter()
                    .filter(|p| p.net == Some(*net))
                    .map(|p| p.at)
                    .collect::<Vec<Pt>>()
            };
            let mine = on(k);
            if mine.len() < 2 || i.def.buses.is_empty() {
                continue;
            }
            let others: Vec<Pt> = (0..list.len()).filter(|j| *j != k).flat_map(on).collect();
            let far = |p: &Pt| {
                others
                    .iter()
                    .map(|o| crate::ui::dist(*p, *o))
                    .fold(f32::MAX, f32::min)
            };
            let keep = mine
                .iter()
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .copied();
            spare.extend(mine.into_iter().filter(|p| Some(*p) != keep));
        }
    }
    let mut unused: Vec<(Pt, usize)> = Vec::new();
    for p in out.parts.iter_mut().flat_map(|p| &mut p.pads) {
        if let Some(n) = p.net.filter(|_| spare.contains(&p.at)) {
            unused.push((p.at, n));
            p.net = None;
        }
    }

    // designators: beside the courtyard, off every pad and other text
    let mut solid: Vec<Rect> = Vec::new();
    for p in &out.parts {
        solid.push(p.court);
        solid.extend(
            p.pads
                .iter()
                .map(|q| grown((q.at.0, q.at.1, q.at.0, q.at.1), PAD_R)),
        );
    }
    for i in 0..out.parts.len() {
        let c = out.parts[i].court;
        let w = text_w(&out.parts[i].refdes, 100.0) / 100.0 * SILK + 0.2;
        let h = SILK * 1.2;
        let (cx, cy) = ((c.0 + c.2) / 2.0, (c.1 + c.3) / 2.0);
        let mut tries: Vec<Rect> = Vec::new();
        for m in [0.15, 1.2, 2.4, 3.6] {
            for x in [c.0, cx - w / 2.0, c.2 - w] {
                tries.push((x, c.1 - m - h, x + w, c.1 - m));
                tries.push((x, c.3 + m, x + w, c.3 + m + h));
            }
            for y in [cy - h / 2.0, c.1, c.3 - h] {
                tries.push((c.2 + m, y, c.2 + m + w, y + h));
                tries.push((c.0 - m - w, y, c.0 - m, y + h));
            }
        }
        // last resort: inside a large outline
        for k in 0..8 {
            let y = c.1 + 0.4 + k as f32 * h;
            tries.push((cx - w / 2.0, y, cx + w / 2.0, y + h));
        }
        let pads: Vec<Rect> = out
            .parts
            .iter()
            .flat_map(|p| &p.pads)
            .map(|q| grown((q.at.0, q.at.1, q.at.0, q.at.1), PAD_R))
            .collect();
        let n = tries.len();
        let r = tries
            .iter()
            .enumerate()
            .find(|(k, r)| {
                let list = if *k + 8 >= n { &pads } else { &solid };
                !list.iter().any(|s| overlaps(**r, *s))
            })
            .map_or(tries[0], |(_, r)| *r);
        solid.push(r);
        out.parts[i].text_at = r;
    }
    let mut b = solid[0];
    for r in &solid {
        b = union(b, *r);
    }
    out.outline = grown(b, EDGE);

    let mut nets: BTreeMap<usize, Vec<Pt>> = BTreeMap::new();
    for p in out.parts.iter().flat_map(|p| &p.pads) {
        if let Some(n) = p.net {
            nets.entry(n).or_default().push(p.at);
        }
    }
    for (n, pts) in &nets {
        out.air
            .extend(mst(pts).into_iter().map(|(a, b)| (*n, pts[a], pts[b])));
    }
    if routed {
        let area = grown(out.outline, -0.5);
        out.copper = autoroute(&out.parts, area, &holes(out.outline));
    }
    // the spare pads are still on their net
    for p in out.parts.iter_mut().flat_map(|p| &mut p.pads) {
        if let Some((_, n)) = unused.iter().find(|(at, _)| *at == p.at) {
            p.net = Some(*n);
        }
    }
    out
}

impl App {
    pub fn update_pcb(&mut self, fonts: &mut crate::gfx::Fonts) {
        let key = Some((self.generation, self.board.routed));
        if self.board.key == key {
            return;
        }
        let mut l = layout(
            &self.project,
            &self.netlist,
            &|id| self.def(id),
            self.board.routed,
            &mut |s, px| fonts.width(s, px),
        );
        let nets: BTreeSet<usize> = l.air.iter().map(|a| a.0).collect();
        l.names = nets.into_iter().map(|n| (n, self.net_name(n))).collect();
        self.board.layout = l;
        self.board.key = key;
    }

    pub fn draw_pcb(&mut self, g: &mut Gfx, r: (f32, f32, f32, f32), hits: &mut Hits) {
        let pal = self.pal;
        self.update_pcb(g.fonts);
        if self.board.view.fit {
            let b = self.board.layout.outline;
            self.board.view.fit_to(grown(b, 1.0), (r.2, r.3), 40.0);
        }
        let shade = Rgb::hex(0x0B1410);
        g.rect(r.0, r.1, r.2, r.3, shade);
        let l = &self.board.layout;
        if l.parts.is_empty() {
            g.text(
                r.0 + r.2 / 2.0,
                r.1 + r.3 / 2.0,
                12.5,
                Rgb(200, 230, 200),
                "Footprints appear here as you build the circuit.",
                Align::Center,
            );
            return;
        }
        let cam = self.board.view.cam;
        g.xf = Transform::from_translate(r.0, r.1)
            .pre_scale(cam.z, cam.z)
            .pre_translate(-cam.x, -cam.y);
        let o = l.outline;
        let (w, h) = (o.2 - o.0, o.3 - o.1);
        g.rounded(o.0, o.1, w, h, 1.0, Rgb::hex(0x134E2A), 1.0);
        g.rounded_stroke(o.0, o.1, w, h, 1.0, Rgb::hex(0xF2D54B), 0.16);
        for c in holes(o) {
            g.circle(c.0, c.1, HOLE_R + 0.28, Rgb::hex(0xC9A227), 1.0);
            g.circle(c.0, c.1, HOLE_R, shade, 1.0);
        }
        let (top, bottom) = (Rgb::hex(0xE5484D), Rgb::hex(0x3E7BFA));
        let show =
            |layer: usize| self.board.layers == 0 || usize::from(self.board.layers) == layer + 1;
        for layer in [1, 0] {
            if !show(layer) {
                continue;
            }
            let c = if layer == 0 { top } else { bottom };
            for t in l.copper.tracks.iter().filter(|t| t.layer == layer) {
                g.polyline(&t.pts, c, TRACK, 0.95);
            }
        }
        let silk = Rgb::hex(0xF1F5F0);
        for p in &l.parts {
            let c = p.court;
            let (w, h) = (c.2 - c.0, c.3 - c.1);
            if self.sel == Sel::Part(p.uid) {
                g.rounded(
                    c.0 - 0.3,
                    c.1 - 0.3,
                    w + 0.6,
                    h + 0.6,
                    0.4,
                    pal.accent,
                    0.22,
                );
                g.rounded_stroke(
                    c.0 - 0.3,
                    c.1 - 0.3,
                    w + 0.6,
                    h + 0.6,
                    0.4,
                    pal.accent,
                    0.12,
                );
            }
            let (cx, cy) = ((c.0 + c.2) / 2.0, (c.1 + c.3) / 2.0);
            match p.silk {
                Silk::Resistor => {
                    // body between the leads
                    let b = if w > h {
                        (c.0 + 1.3, cy - 0.42, w - 2.6, 0.84)
                    } else {
                        (cx - 0.42, c.1 + 1.3, 0.84, h - 2.6)
                    };
                    g.rounded_stroke(b.0, b.1, b.2, b.3, 0.12, silk, 0.09);
                    if w > h {
                        g.line(c.0 + 0.95, cy, b.0, cy, silk, 0.09);
                        g.line(b.0 + b.2, cy, c.2 - 0.95, cy, silk, 0.09);
                    } else {
                        g.line(cx, c.1 + 0.95, cx, b.1, silk, 0.09);
                        g.line(cx, b.1 + b.3, cx, c.3 - 0.95, silk, 0.09);
                    }
                }
                Silk::Led => {
                    g.ring(cx, cy, w / 2.0, silk, 0.09);
                    // the flat marks the cathode's side
                    let k = p
                        .pads
                        .iter()
                        .find(|q| q.name.starts_with(['c', 'C', 'K', '-']));
                    if let Some(k) = k {
                        let (dx, dy) = ((k.at.0 - cx).signum(), (k.at.1 - cy).signum());
                        if (k.at.0 - cx).abs() > 0.1 {
                            let x = cx + dx * w * 0.42;
                            g.line(x, cy - 0.6, x, cy + 0.6, silk, 0.14);
                        } else {
                            let y = cy + dy * w * 0.42;
                            g.line(cx - 0.6, y, cx + 0.6, y, silk, 0.14);
                        }
                    }
                }
                Silk::Round => g.ring(cx, cy, w / 2.0, silk, 0.09),
                Silk::Box => g.rounded_stroke(c.0, c.1, w, h, 0.15, silk, 0.09),
            }
            let t = p.text_at;
            g.text(t.0 + 0.1, t.1, SILK, silk, &p.refdes, Align::Left);
        }
        let gold = Rgb::hex(0xD9A93A);
        for q in l.parts.iter().flat_map(|p| &p.pads) {
            let (x, y) = q.at;
            if q.first {
                g.rounded(
                    x - PAD_R,
                    y - PAD_R,
                    PAD_R * 2.0,
                    PAD_R * 2.0,
                    0.04,
                    gold,
                    1.0,
                );
            } else {
                g.circle(x, y, PAD_R, gold, 1.0);
            }
            g.circle(x, y, DRILL_R, shade, 1.0);
        }
        for (_, p) in &l.copper.vias {
            g.circle(p.0, p.1, VIA_R, Rgb::hex(0xC0C7CF), 1.0);
            g.circle(p.0, p.1, 0.11, shade, 1.0);
        }
        // airwires: all of them on request, and always what has no copper
        let open: &[(usize, Pt, Pt)] = if self.board.ratsnest || !self.board.routed {
            &l.air
        } else {
            &l.copper.open
        };
        for (_, a, b) in open {
            g.line(a.0, a.1, b.0, b.1, Rgb::hex(0xFFE45C), 0.07);
        }
        g.xf = Transform::identity();
        // the part under the pointer, by name and net
        let note = {
            let c = self.canvas_rect();
            let at = (
                (self.mouse.0 - c.0) / cam.z + cam.x,
                (self.mouse.1 - c.1) / cam.z + cam.y,
            );
            let pad = l.parts.iter().find_map(|p| {
                let q = p
                    .pads
                    .iter()
                    .find(|q| crate::ui::dist(q.at, at) < PAD_R + 0.1)?;
                let net = q.net.and_then(|n| l.names.get(&n));
                Some(match net {
                    Some(n) => format!("{}.{} · net {n}", p.refdes, q.name),
                    None => format!("{}.{} · not connected", p.refdes, q.name),
                })
            });
            let part = || {
                let (uid, _) = self.board.hit(at)?;
                let p = l.parts.iter().find(|p| p.uid == uid)?;
                Some(format!("{} · {}", p.refdes, p.value))
            };
            pad.or_else(part)
        };
        let status = note.unwrap_or_else(|| {
            let mm = |v: f32| v * 2.54;
            let mut s = format!("{:.0} × {:.0} mm", mm(w), mm(h));
            if self.board.routed {
                s += &format!(
                    " · {} of {} connections routed · vias: {}",
                    l.air.len() - l.copper.open.len(),
                    l.air.len(),
                    l.copper.vias.len()
                );
            }
            s
        });
        let layers = self.board.layers;
        self.sheet_toolbar(
            g,
            r,
            &[
                ("Show Ratsnest", Action::Ratsnest, self.board.ratsnest),
                ("Autoroute Traces", Action::Autoroute, self.board.routed),
                ("Both Layers", Action::Layers(0), layers == 0),
                ("Top", Action::Layers(1), layers == 1),
                ("Bottom", Action::Layers(2), layers == 2),
                ("Auto-Place", Action::PcbLayout, false),
            ],
            &status,
            hits,
        );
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
        layout(p, &n, &find, true, &mut |s, px| fonts.width(s, px))
    }

    fn dist_to(p: Pt, a: Pt, b: Pt) -> f32 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-6);
        let t = t.clamp(0.0, 1.0);
        crate::ui::dist(p, (a.0 + dx * t, a.1 + dy * t))
    }

    fn cross(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
        let side = |p: Pt, q: Pt, r: Pt| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        side(a, b, c) * side(a, b, d) < -1e-4 && side(c, d, a) * side(c, d, b) < -1e-4
    }

    /// The design rules: clearances, 45° corners, nothing over the edge.
    fn drc(name: &str, l: &Layout) {
        let segs: Vec<(usize, usize, Pt, Pt)> = l
            .copper
            .tracks
            .iter()
            .flat_map(|t| t.pts.windows(2).map(|w| (t.net, t.layer, w[0], w[1])))
            .collect();
        for (i, s) in segs.iter().enumerate() {
            let (dx, dy) = ((s.3.0 - s.2.0).abs(), (s.3.1 - s.2.1).abs());
            assert!(
                dx < 1e-3 || dy < 1e-3 || (dx - dy).abs() < 1e-3,
                "{name}: odd angle {s:?}"
            );
            for p in [s.2, s.3] {
                let o = l.outline;
                assert!(p.0 > o.0 && p.0 < o.2 && p.1 > o.1 && p.1 < o.3);
            }
            for q in l.parts.iter().flat_map(|p| &p.pads) {
                if q.net != Some(s.0) {
                    let d = dist_to(q.at, s.2, s.3) - PAD_R - TRACK / 2.0;
                    assert!(d > 0.04, "{name}: {s:?} {d} from pad {q:?}");
                }
            }
            for v in l.copper.vias.iter().filter(|v| v.0 != s.0) {
                let d = dist_to(v.1, s.2, s.3) - VIA_R - TRACK / 2.0;
                assert!(d > 0.01, "{name}: {s:?} {d} from via {v:?}");
            }
            for t in &segs[i + 1..] {
                if t.0 != s.0 && t.1 == s.1 {
                    assert!(!cross(s.2, s.3, t.2, t.3), "{name}: {s:?} x {t:?}");
                    let d = [
                        dist_to(s.2, t.2, t.3),
                        dist_to(s.3, t.2, t.3),
                        dist_to(t.2, s.2, s.3),
                        dist_to(t.3, s.2, s.3),
                    ]
                    .into_iter()
                    .fold(f32::MAX, f32::min);
                    assert!(d - TRACK > 0.05, "{name}: {s:?} {d} from {t:?}");
                }
            }
        }
        for t in &l.copper.tracks {
            for w in t.pts.windows(3) {
                let (u, v) = (
                    (w[1].0 - w[0].0, w[1].1 - w[0].1),
                    (w[2].0 - w[1].0, w[2].1 - w[1].1),
                );
                assert!(u.0 * v.0 + u.1 * v.1 > 0.0, "{name}: sharp corner {w:?}");
            }
        }
    }

    #[test]
    fn every_example_routes_completely_and_passes_drc() {
        for i in 0..templates::EXAMPLES.len() {
            let name = templates::EXAMPLES[i].title;
            let p = templates::build(i);
            let l = build(&p);
            let kinds = |uid: u32| p.part(uid).unwrap().part.clone();
            for f in &l.parts {
                let id = kinds(f.uid);
                assert!(!id.starts_with("breadboard") && id != "scope-probe", "{id}");
            }
            assert!(l.copper.open.is_empty(), "{name}: {:?}", l.copper.open);
            drc(name, &l);
        }
    }

    #[test]
    fn silkscreen_stays_on_the_board_and_off_everything() {
        for i in 0..templates::EXAMPLES.len() {
            let name = templates::EXAMPLES[i].title;
            let l = build(&templates::build(i));
            let o = l.outline;
            for (k, p) in l.parts.iter().enumerate() {
                for r in [p.court, p.text_at] {
                    let inside = r.0 > o.0 && r.1 > o.1 && r.2 < o.2 && r.3 < o.3;
                    assert!(inside, "{name}: {} leaves the board", p.refdes);
                }
                for q in l.parts.iter().flat_map(|p| &p.pads) {
                    let pad = grown((q.at.0, q.at.1, q.at.0, q.at.1), PAD_R);
                    assert!(!overlaps(p.text_at, pad), "{name}: {} on a pad", p.refdes);
                }
                for q in &l.parts[k + 1..] {
                    assert!(!overlaps(p.court, q.court), "{name}");
                    assert!(!overlaps(p.text_at, q.text_at), "{name}");
                    assert!(!overlaps(p.text_at, q.court), "{name}");
                    assert!(!overlaps(p.court, q.text_at), "{name}");
                }
                for h in holes(o) {
                    let h = grown((h.0, h.1, h.0, h.1), HOLE_R);
                    assert!(!overlaps(h, p.court) && !overlaps(h, p.text_at), "{name}");
                }
            }
        }
    }

    #[test]
    fn a_moved_footprint_is_rerouted() {
        let mut p = templates::build(0);
        let led = build(&p)
            .parts
            .iter()
            .find(|f| f.silk == Silk::Led)
            .cloned();
        let led = led.unwrap();
        for (dx, dy, rot) in [(4.0, 3.5, 1), (-12.0, 25.0, 2), (8.5, -6.0, 3)] {
            let to = Spot {
                x: led.spot.x + dx,
                y: led.spot.y + dy,
                rot,
            };
            p.pcb.insert(led.uid, to);
            let l = build(&p);
            let f = l.parts.iter().find(|f| f.uid == led.uid).unwrap();
            assert_eq!(f.spot, to);
            assert!(l.copper.open.is_empty());
            drc("moved", &l);
            for q in &f.pads {
                let on = l.copper.tracks.iter().any(|t| {
                    t.net == q.net.unwrap() && (t.pts[0] == q.at || t.pts[t.pts.len() - 1] == q.at)
                });
                assert!(on, "{} has no copper", q.name);
            }
        }
    }

    #[test]
    fn spanning_tree_connects_every_pin_once() {
        let pts = [(0.0, 0.0), (10.0, 0.0), (0.0, 1.0), (10.0, 1.0)];
        let e = mst(&pts);
        assert_eq!(e.len(), 3);
        let total: f32 = e
            .iter()
            .map(|(a, b)| crate::ui::dist(pts[*a], pts[*b]))
            .sum();
        assert!((total - 12.0).abs() < 1e-4, "{total}");
    }
}
