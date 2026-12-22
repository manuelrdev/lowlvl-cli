// SPDX-License-Identifier: Apache-2.0
//! A circuit project (`.lsim`): placed parts, wires and sticky notes, plus
//! the netlist resolver that turns them into electrical nets.

use crate::part::{Kind, PartDef};
use serde::{Deserialize, Serialize};
use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap};

pub const FORMAT: &str = "lowlvl-sim/1";
/// Two pins closer than this (in 0.1" units) are connected (a pin in a hole).
pub const SNAP: f32 = 0.3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub uid: u32,
    pub part: String,
    pub x: f32,
    pub y: f32,
    /// Quarter turns clockwise (0..=3).
    #[serde(default)]
    pub rot: u8,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub props: BTreeMap<String, String>,
    /// Drawn size, 1.0 = real size ([`MIN_SCALE`]..=[`MAX_SCALE`]).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
    /// The pins keep their real 0.1" pitch while the body is scaled: the
    /// part sits in a breadboard, or has leads that bend.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grip: bool,
}

pub const MIN_SCALE: f32 = 0.5;
pub const MAX_SCALE: f32 = 3.0;

fn one() -> f32 {
    1.0
}

fn is_one(v: &f32) -> bool {
    *v == 1.0
}

impl Default for Placed {
    fn default() -> Self {
        Self {
            uid: 0,
            part: String::new(),
            x: 0.0,
            y: 0.0,
            rot: 0,
            flip: false,
            locked: false,
            props: BTreeMap::new(),
            scale: 1.0,
            grip: false,
        }
    }
}

/// Where a part sits on the Schematic or PCB tab, once it was moved there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub rot: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WireColor {
    Red,
    Black,
    #[default]
    Blue,
    Green,
    Yellow,
    Orange,
    Purple,
    White,
    Cyan,
}

impl WireColor {
    pub const ALL: [WireColor; 9] = [
        WireColor::Red,
        WireColor::Black,
        WireColor::Blue,
        WireColor::Green,
        WireColor::Yellow,
        WireColor::Orange,
        WireColor::Purple,
        WireColor::White,
        WireColor::Cyan,
    ];

    pub fn rgb(self) -> u32 {
        match self {
            WireColor::Red => 0xE53935,
            WireColor::Black => 0x262626,
            WireColor::Blue => 0x1E88E5,
            WireColor::Green => 0x43A047,
            WireColor::Yellow => 0xFDD835,
            WireColor::Orange => 0xFB8C00,
            WireColor::Purple => 0x8E24AA,
            WireColor::White => 0xF5F5F5,
            WireColor::Cyan => 0x00ACC1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            WireColor::Red => "Red",
            WireColor::Black => "Black",
            WireColor::Blue => "Blue",
            WireColor::Green => "Green",
            WireColor::Yellow => "Yellow",
            WireColor::Orange => "Orange",
            WireColor::Purple => "Purple",
            WireColor::White => "White",
            WireColor::Cyan => "Cyan",
        }
    }
}

/// A wire end: a pin of a placed part.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PinRef {
    pub uid: u32,
    pub pin: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub uid: u32,
    pub a: PinRef,
    pub b: PinRef,
    #[serde(default)]
    pub bends: Vec<(f32, f32)>,
    #[serde(default)]
    pub color: WireColor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub uid: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub parts: Vec<Placed>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub notes: Vec<Note>,
    /// Hand-placed symbols and footprints, by part uid.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub schematic: BTreeMap<u32, Spot>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pcb: BTreeMap<u32, Spot>,
    /// Imported part definitions used by this project, so it opens anywhere
    /// (stored as validated `lowlvl-part/1` entries, artwork included).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "embedded_parts"
    )]
    pub embedded: Vec<PartDef>,
    #[serde(default)]
    pub next_uid: u32,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            name: "Untitled".into(),
            parts: Vec::new(),
            wires: Vec::new(),
            notes: Vec::new(),
            schematic: BTreeMap::new(),
            pcb: BTreeMap::new(),
            embedded: Vec::new(),
            next_uid: 1,
        }
    }
}

impl Project {
    pub fn parse(src: &str) -> Result<Self, String> {
        if src.len() > 32 * 1024 * 1024 {
            return Err("project file is larger than 32 MiB".into());
        }
        let p: Project =
            serde_json::from_str(src).map_err(|e| format!("invalid .lsim file: {e}"))?;
        if p.format != FORMAT {
            return Err(format!("unknown project format {:?}", p.format));
        }
        let mut p = p;
        // a hand-edited or hostile file must not overflow ids or carry NaN
        const MAX_UID: u32 = 100_000_000;
        let coord = |v: f32| v.is_finite() && v.abs() <= 100_000.0;
        let extent = |v: f32| v.is_finite() && v > 0.0 && v <= 10_000.0;
        let mut seen = std::collections::HashSet::new();
        for x in &p.parts {
            if x.uid == 0 || x.uid > MAX_UID || !seen.insert(x.uid) {
                return Err(format!("invalid or duplicate part id {}", x.uid));
            }
            if !coord(x.x) || !coord(x.y) {
                return Err(format!("part {} has an invalid position", x.uid));
            }
            if !(MIN_SCALE..=MAX_SCALE).contains(&x.scale) {
                return Err(format!("part {} has an invalid size", x.uid));
            }
        }
        for w in &p.wires {
            if w.uid == 0 || w.uid > MAX_UID || w.bends.iter().any(|b| !coord(b.0) || !coord(b.1)) {
                return Err(format!("wire {} is invalid", w.uid));
            }
        }
        for n in &p.notes {
            if n.uid == 0
                || n.uid > MAX_UID
                || !coord(n.x)
                || !coord(n.y)
                || !extent(n.w)
                || !extent(n.h)
            {
                return Err(format!("note {} is invalid", n.uid));
            }
        }
        for spot in p.schematic.values().chain(p.pcb.values()) {
            if !coord(spot.x) || !coord(spot.y) {
                return Err("a symbol or footprint has an invalid position".into());
            }
        }
        let max = p
            .parts
            .iter()
            .map(|x| x.uid)
            .chain(p.wires.iter().map(|w| w.uid))
            .chain(p.notes.iter().map(|n| n.uid))
            .max()
            .unwrap_or(0);
        p.next_uid = p.next_uid.clamp(max + 1, MAX_UID + 1);
        Ok(p)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn uid(&mut self) -> u32 {
        let u = self.next_uid.max(1);
        self.next_uid = u + 1;
        u
    }

    pub fn part(&self, uid: u32) -> Option<&Placed> {
        self.parts.iter().find(|p| p.uid == uid)
    }

    pub fn part_mut(&mut self, uid: u32) -> Option<&mut Placed> {
        self.parts.iter_mut().find(|p| p.uid == uid)
    }

    /// Remove a part and every wire attached to it.
    pub fn remove_part(&mut self, uid: u32) {
        self.parts.retain(|p| p.uid != uid);
        self.wires.retain(|w| w.a.uid != uid && w.b.uid != uid);
        self.schematic.remove(&uid);
        self.pcb.remove(&uid);
    }
}

/// Parts whose leads bend to wherever their holes are: scaling them only
/// ever changes the body.
pub fn has_leads(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Resistor
            | Kind::Led
            | Kind::RgbLed
            | Kind::Button
            | Kind::Switch
            | Kind::Pot
            | Kind::Capacitor
            | Kind::Buzzer
            | Kind::Ldr
            | Kind::Probe
    )
}

/// The local point that stays put when a part is scaled: the middle of the
/// pins when they keep their pitch, else the middle of the part.
fn scale_origin(placed: &Placed, def: &PartDef) -> (f32, f32) {
    if placed.grip && !def.pins.is_empty() {
        let n = def.pins.len() as f32;
        let (sx, sy) = def
            .pins
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.x, a.1 + p.y));
        (sx / n, sy / n)
    } else {
        (def.size.0 / 2.0, def.size.1 / 2.0)
    }
}

/// Canvas position of a point of the part's drawing (scaled with it).
pub fn body_pos(placed: &Placed, def: &PartDef, lx: f32, ly: f32) -> (f32, f32) {
    let (cx, cy) = scale_origin(placed, def);
    let s = placed.scale;
    place(placed, def, cx + (lx - cx) * s, cy + (ly - cy) * s)
}

/// Inverse of [`body_pos`].
pub fn body_local(placed: &Placed, def: &PartDef, x: f32, y: f32) -> (f32, f32) {
    let (cx, cy) = scale_origin(placed, def);
    let (lx, ly) = unplace(placed, def, x, y);
    let s = placed.scale.max(MIN_SCALE);
    (cx + (lx - cx) / s, cy + (ly - cy) / s)
}

/// The canvas rectangle (x0, y0, x1, y1) a part's body covers.
pub fn body_rect(placed: &Placed, def: &PartDef) -> (f32, f32, f32, f32) {
    let a = body_pos(placed, def, 0.0, 0.0);
    let b = body_pos(placed, def, def.size.0, def.size.1);
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// A part's property, falling back to its definition's default.
pub fn prop<'a>(placed: &'a Placed, def: &'a PartDef, key: &str) -> Option<&'a str> {
    placed
        .props
        .get(key)
        .map(String::as_str)
        .or_else(|| def.prop(key))
}

pub fn prop_f32(placed: &Placed, def: &PartDef, key: &str, default: f32) -> f32 {
    prop(placed, def, key)
        .and_then(|v| {
            let v = v.trim();
            v.strip_prefix("0x")
                .map(|h| u32::from_str_radix(h, 16).ok().map(|n| n as f32))
                .unwrap_or_else(|| v.parse().ok())
        })
        .filter(|v: &f32| v.is_finite())
        .unwrap_or(default)
}

/// Canvas position of a pin at a local point.
pub fn transform(placed: &Placed, def: &PartDef, lx: f32, ly: f32) -> (f32, f32) {
    if placed.grip {
        place(placed, def, lx, ly)
    } else {
        body_pos(placed, def, lx, ly)
    }
}

/// Inverse of [`transform`]: canvas point to the part's local coordinates.
pub fn untransform(placed: &Placed, def: &PartDef, cx: f32, cy: f32) -> (f32, f32) {
    if placed.grip {
        unplace(placed, def, cx, cy)
    } else {
        body_local(placed, def, cx, cy)
    }
}

/// Rotate/flip a local point of a part of size `(w, h)` about its center.
fn place(placed: &Placed, def: &PartDef, lx: f32, ly: f32) -> (f32, f32) {
    let (w, h) = def.size;
    let (mut x, y) = (lx - w / 2.0, ly - h / 2.0);
    if placed.flip {
        x = -x;
    }
    let (rx, ry) = match placed.rot % 4 {
        0 => (x, y),
        1 => (-y, x),
        2 => (-x, -y),
        _ => (y, -x),
    };
    (placed.x + w / 2.0 + rx, placed.y + h / 2.0 + ry)
}

fn unplace(placed: &Placed, def: &PartDef, cx: f32, cy: f32) -> (f32, f32) {
    let (w, h) = def.size;
    let (x, y) = (cx - placed.x - w / 2.0, cy - placed.y - h / 2.0);
    let (mut lx, ly) = match placed.rot % 4 {
        0 => (x, y),
        1 => (y, -x),
        2 => (-x, -y),
        _ => (-y, x),
    };
    if placed.flip {
        lx = -lx;
    }
    (lx + w / 2.0, ly + h / 2.0)
}

/// Canvas position of a pin.
pub fn pin_pos(placed: &Placed, def: &PartDef, pin: &str) -> Option<(f32, f32)> {
    let p = def.pin(pin)?;
    Some(transform(placed, def, p.x, p.y))
}

pub type NetId = usize;

/// The electrical connectivity of a project.
#[derive(Debug, Default, Clone)]
pub struct Netlist {
    /// Net of every connected pin.
    pub net_of: HashMap<PinRef, NetId>,
    /// Pins of each net.
    pub nets: Vec<Vec<PinRef>>,
}

impl Netlist {
    pub fn net(&self, uid: u32, pin: &str) -> Option<NetId> {
        self.net_of
            .get(&PinRef {
                uid,
                pin: pin.into(),
            })
            .copied()
    }

    /// Resolve nets: wires, internal buses (breadboard strips, board ground
    /// pins), and pins that sit on top of each other (a lead in a hole).
    pub fn build<D: Borrow<PartDef>>(
        project: &Project,
        defs: &dyn Fn(&str) -> Option<D>,
    ) -> Netlist {
        let mut refs: Vec<PinRef> = Vec::new();
        let mut index: HashMap<PinRef, usize> = HashMap::new();
        let mut positions: Vec<(f32, f32, bool)> = Vec::new();
        let mut buses: Vec<Vec<usize>> = Vec::new();
        for placed in &project.parts {
            let Some(def) = defs(&placed.part) else {
                continue;
            };
            let def: &PartDef = def.borrow();
            let is_board = def.kind == Kind::Breadboard;
            let base = refs.len();
            for p in &def.pins {
                let r = PinRef {
                    uid: placed.uid,
                    pin: p.id.clone(),
                };
                index.insert(r.clone(), refs.len());
                refs.push(r);
                let (x, y) = transform(placed, def, p.x, p.y);
                positions.push((x, y, is_board));
            }
            for bus in &def.buses {
                let ids: Vec<usize> = bus
                    .iter()
                    .filter_map(|id| def.pins.iter().position(|p| &p.id == id))
                    .map(|i| base + i)
                    .collect();
                buses.push(ids);
            }
        }
        let mut uf = UnionFind::new(refs.len());
        for bus in &buses {
            for w in bus.windows(2) {
                uf.union(w[0], w[1]);
            }
        }
        for w in &project.wires {
            if let (Some(&a), Some(&b)) = (index.get(&w.a), index.get(&w.b)) {
                uf.union(a, b);
            }
        }
        // spatial hash: pins of different parts at the same spot connect
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, &(x, y, _)) in positions.iter().enumerate() {
            grid.entry(((x / SNAP).round() as i32, (y / SNAP).round() as i32))
                .or_default()
                .push(i);
        }
        for (i, &(x, y, board)) in positions.iter().enumerate() {
            let (gx, gy) = ((x / SNAP).round() as i32, (y / SNAP).round() as i32);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let Some(cell) = grid.get(&(gx + dx, gy + dy)) else {
                        continue;
                    };
                    for &j in cell {
                        if j <= i || refs[i].uid == refs[j].uid {
                            continue;
                        }
                        let (x2, y2, board2) = positions[j];
                        // breadboards side by side don't short each other
                        if board && board2 {
                            continue;
                        }
                        if (x - x2).abs() < SNAP && (y - y2).abs() < SNAP {
                            uf.union(i, j);
                        }
                    }
                }
            }
        }
        // only nets with more than one pin, or with a wire, matter; keep all
        let mut root_net: HashMap<usize, NetId> = HashMap::new();
        let mut out = Netlist::default();
        for (i, r) in refs.into_iter().enumerate() {
            let root = uf.find(i);
            let id = *root_net.entry(root).or_insert_with(|| {
                out.nets.push(Vec::new());
                out.nets.len() - 1
            });
            out.nets[id].push(r.clone());
            out.net_of.insert(r, id);
        }
        out
    }
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[ra.max(rb)] = ra.min(rb);
        }
    }
}

/// `Project::embedded` on disk: each part as a validated `lowlvl-part/1`.
mod embedded_parts {
    use crate::part::{JsonPart, PartDef};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(parts: &[PartDef], s: S) -> Result<S::Ok, S::Error> {
        parts
            .iter()
            .map(JsonPart::from_def)
            .collect::<Vec<_>>()
            .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<PartDef>, D::Error> {
        let raw = Vec::<JsonPart>::deserialize(d)?;
        if raw.len() > 256 {
            return Err(serde::de::Error::custom("more than 256 embedded parts"));
        }
        raw.into_iter()
            .map(|j| j.into_def().map_err(serde::de::Error::custom))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_projects_are_rejected_and_embedded_art_survives() {
        let base = |extra: &str| format!(r#"{{"format":"{FORMAT}","parts":[{extra}]}}"#);
        let part = |uid: u64, x: &str| {
            format!(
                r#"{{"uid":{uid},"part":"led","x":{x},"y":0,"rot":0,"flip":false,"locked":false,"props":{{}}}}"#
            )
        };
        assert!(
            Project::parse(&base(&part(4_294_967_295, "0"))).is_err(),
            "uid overflow"
        );
        assert!(
            Project::parse(&base(&format!("{},{}", part(3, "0"), part(3, "1")))).is_err(),
            "duplicate uid"
        );
        assert!(
            Project::parse(&base(&part(1, "1e30"))).is_err(),
            "huge coordinate"
        );
        let ok = Project::parse(&base(&part(7, "2"))).unwrap();
        assert_eq!(ok.next_uid, 8);

        // an imported part with artwork round-trips through a saved project
        let mut p = Project::default();
        let mut d = crate::part::catalog()
            .into_iter()
            .find(|d| d.id == "led")
            .unwrap();
        d.id = "fz-knob-1".into();
        d.mcu = None;
        d.svg = Some(std::sync::Arc::new("<svg/>".into()));
        p.embedded.push(d.clone());
        let back = Project::parse(&p.to_json()).unwrap();
        assert_eq!(
            back.embedded[0].svg.as_deref().map(String::as_str),
            Some("<svg/>")
        );
        assert_eq!(back.embedded[0].id, "fz-knob-1");

        // an embedded part with an unsafe id or a fake board is refused / tamed
        let bad = p.to_json().replace("fz-knob-1", "../escape");
        assert!(Project::parse(&bad).is_err());
        let board = p
            .to_json()
            .replace("\"behavior\": \"led\"", "\"behavior\": \"mcu\"");
        let tamed = Project::parse(&board).unwrap();
        assert!(tamed.embedded[0].mcu.is_none());
    }
    use crate::part::catalog;

    fn defs() -> impl Fn(&str) -> Option<PartDef> {
        let all = catalog();
        move |id: &str| all.iter().find(|p| p.id == id).cloned()
    }

    #[test]
    fn transform_round_trips() {
        let d = defs()("resistor").unwrap();
        for rot in 0..4 {
            for flip in [false, true] {
                let p = Placed {
                    uid: 1,
                    part: "resistor".into(),
                    x: 10.0,
                    y: 5.0,
                    rot,
                    flip,
                    locked: false,
                    props: BTreeMap::new(),
                    ..Default::default()
                };
                let (cx, cy) = transform(&p, &d, 4.0, 0.0);
                let (lx, ly) = untransform(&p, &d, cx, cy);
                assert!((lx - 4.0).abs() < 1e-4 && ly.abs() < 1e-4, "{rot} {flip}");
            }
        }
    }

    #[test]
    fn breadboard_strip_joins_parts_and_wires() {
        let mut p = Project::default();
        let bb = p.uid();
        p.parts.push(Placed {
            uid: bb,
            part: "breadboard-830".into(),
            x: 0.0,
            y: 0.0,
            rot: 0,
            flip: false,
            locked: false,
            props: BTreeMap::new(),
            ..Default::default()
        });
        // resistor leads in A1 (x 3, y 15) and A5 (x 7, y 15)
        let r = p.uid();
        p.parts.push(Placed {
            uid: r,
            part: "resistor".into(),
            x: 3.0,
            y: 15.0,
            rot: 0,
            flip: false,
            locked: false,
            props: BTreeMap::new(),
            ..Default::default()
        });
        let w = p.uid();
        p.wires.push(Wire {
            uid: w,
            a: PinRef {
                uid: bb,
                pin: "E1".into(),
            },
            b: PinRef {
                uid: bb,
                pin: "TP1".into(),
            },
            bends: vec![],
            color: WireColor::Red,
        });
        let n = Netlist::build(&p, &defs());
        let r1 = n.net(r, "1").unwrap();
        assert_eq!(n.net(bb, "A1"), Some(r1));
        assert_eq!(n.net(bb, "C1"), Some(r1));
        assert_eq!(n.net(bb, "TP40"), Some(r1), "wire to the rail");
        assert_eq!(n.net(bb, "F1").map(|x| x == r1), Some(false), "center gap");
        assert_eq!(n.net(r, "2"), n.net(bb, "B5"));
        assert_ne!(n.net(r, "2"), Some(r1));
    }

    #[test]
    fn project_round_trip() {
        let mut p = Project::default();
        let u = p.uid();
        p.notes.push(Note {
            uid: u,
            x: 1.0,
            y: 2.0,
            w: 10.0,
            h: 4.0,
            text: "Add a note".into(),
        });
        let back = Project::parse(&p.to_json()).unwrap();
        assert_eq!(back, p);
        assert!(Project::parse("{\"format\":\"x\"}").is_err());
    }
}
