// SPDX-License-Identifier: Apache-2.0
//! Moving, turning and resizing parts so that what is connected stays
//! connected: a breadboard takes along everything plugged into it, a part
//! takes the scope probes clipped to its pins, and wires follow their ends
//! without losing their right angles.

use crate::part::{Kind, PartDef};
use crate::project::{
    MAX_SCALE, MIN_SCALE, Placed, Project, SNAP, Wire, body_pos, body_rect, has_leads, pin_pos,
    transform,
};
use std::collections::BTreeSet;

pub type Defs<'a> = &'a dyn Fn(&str) -> Option<&'a PartDef>;

fn pins(p: &Placed, d: &PartDef) -> Vec<(f32, f32)> {
    d.pins
        .iter()
        .map(|pin| transform(p, d, pin.x, pin.y))
        .collect()
}

fn touch(a: &[(f32, f32)], b: &[(f32, f32)]) -> bool {
    a.iter().any(|p| {
        b.iter()
            .any(|q| (p.0 - q.0).abs() < SNAP && (p.1 - q.1).abs() < SNAP)
    })
}

/// `uid` and every part that has to move with it.
pub fn carried(project: &Project, defs: Defs, uid: u32) -> BTreeSet<u32> {
    type Pins<'a> = (&'a Placed, &'a PartDef, Vec<(f32, f32)>);
    let all: Vec<Pins> = project
        .parts
        .iter()
        .filter_map(|p| {
            let d = defs(&p.part)?;
            Some((p, d, pins(p, d)))
        })
        .collect();
    let mut set = BTreeSet::from([uid]);
    let Some((start, d, at)) = all.iter().find(|(p, ..)| p.uid == uid) else {
        return set;
    };
    let is_board = |d: &PartDef| d.kind == Kind::Breadboard;
    let on_other_board = |pts: &[(f32, f32)]| {
        all.iter()
            .any(|(p, d, holes)| is_board(d) && p.uid != uid && touch(pts, holes))
    };
    if !is_board(d) {
        // the probes on its pins, unless they are clipped into a breadboard
        for (p, pd, pts) in &all {
            if pd.kind == Kind::Probe && touch(pts, at) && !on_other_board(pts) {
                set.insert(p.uid);
            }
        }
        return set;
    }
    let r = body_rect(start, d);
    let mut queue = Vec::new();
    for (p, pd, pts) in &all {
        if is_board(pd) {
            continue;
        }
        let c = body_pos(p, pd, pd.size.0 / 2.0, pd.size.1 / 2.0);
        let over = c.0 > r.0 && c.0 < r.2 && c.1 > r.1 && c.1 < r.3;
        if touch(pts, at) || over && !on_other_board(pts) {
            set.insert(p.uid);
            queue.push(pts);
        }
    }
    // whatever is clipped to those parts comes too
    while let Some(on) = queue.pop() {
        for (p, pd, pts) in &all {
            if !is_board(pd) && !set.contains(&p.uid) && touch(pts, on) && !on_other_board(pts) {
                set.insert(p.uid);
                queue.push(pts);
            }
        }
    }
    set
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

/// Keep a hand-routed wire square after one of its ends went from `was` to
/// `now`: the corners next to that end slide along.
fn slide(pts: &mut Vec<(f32, f32)>, was: (f32, f32), now: (f32, f32), fixed: (f32, f32)) {
    let (mut old, mut new) = (was, now);
    let mut moved_last = false;
    for b in pts.iter_mut() {
        let before = *b;
        if near(before.0, old.0) {
            b.0 = new.0;
        }
        if near(before.1, old.1) {
            b.1 = new.1;
        }
        moved_last = *b != before;
        (old, new) = (before, *b);
        if !moved_last {
            break;
        }
    }
    // the last corner was in line with the far end and no longer is
    if moved_last && !near(new.0, fixed.0) && !near(new.1, fixed.1) {
        let corner = if near(old.0, fixed.0) {
            (fixed.0, new.1)
        } else {
            (new.0, fixed.1)
        };
        pts.push(corner);
    }
}

/// Make every wire of `project` follow its ends, which were moved from
/// where they are in `before`. `inside` maps a corner of a wire whose two
/// ends moved together.
fn follow(
    project: &mut Project,
    before: &Project,
    defs: Defs,
    set: &BTreeSet<u32>,
    inside: &dyn Fn((f32, f32)) -> (f32, f32),
) {
    let end = |p: &Project, uid: u32, pin: &str| {
        let part = p.part(uid)?;
        pin_pos(part, defs(&part.part)?, pin)
    };
    let mut wires: Vec<Wire> = std::mem::take(&mut project.wires);
    for w in wires.iter_mut().filter(|w| !w.bends.is_empty()) {
        match (set.contains(&w.a.uid), set.contains(&w.b.uid)) {
            (true, true) => w.bends.iter_mut().for_each(|b| *b = inside(*b)),
            (false, false) => {}
            (first, _) => {
                let (moved, still) = if first { (&w.a, &w.b) } else { (&w.b, &w.a) };
                let ends = (
                    end(before, moved.uid, &moved.pin),
                    end(project, moved.uid, &moved.pin),
                    end(project, still.uid, &still.pin),
                );
                let (Some(was), Some(now), Some(fixed)) = ends else {
                    continue;
                };
                if !first {
                    w.bends.reverse();
                }
                slide(&mut w.bends, was, now, fixed);
                if !first {
                    w.bends.reverse();
                }
            }
        }
    }
    project.wires = wires;
}

/// `base` with the parts in `set` moved by `(dx, dy)`.
pub fn shifted(base: &Project, defs: Defs, set: &BTreeSet<u32>, dx: f32, dy: f32) -> Project {
    let mut p = base.clone();
    for x in p.parts.iter_mut().filter(|x| set.contains(&x.uid)) {
        x.x += dx;
        x.y += dy;
    }
    follow(&mut p, base, defs, set, &|b| (b.0 + dx, b.1 + dy));
    p
}

/// `base` with `uid` turned a quarter (or flipped) and what it carries
/// turned with it.
pub fn turned(base: &Project, defs: Defs, uid: u32, flip: bool) -> Project {
    let mut p = base.clone();
    let (Some(lead), set) = (base.part(uid), carried(base, defs, uid)) else {
        return p;
    };
    let Some(d) = defs(&lead.part) else { return p };
    let (cx, cy) = (lead.x + d.size.0 / 2.0, lead.y + d.size.1 / 2.0);
    let odd = lead.rot % 2 == 1;
    let map = |(x, y): (f32, f32)| {
        let (dx, dy) = (x - cx, y - cy);
        if !flip {
            (cx - dy, cy + dx)
        } else if odd {
            (cx + dx, cy - dy)
        } else {
            (cx - dx, cy + dy)
        }
    };
    // a quarter turn of an even-by-odd part lands between the holes
    let mut fix = (0.0, 0.0);
    for x in p.parts.iter_mut().filter(|x| set.contains(&x.uid)) {
        let Some(d) = defs(&x.part) else { continue };
        let (w, h) = d.size;
        let c = map((x.x + w / 2.0, x.y + h / 2.0));
        (x.x, x.y) = (c.0 - w / 2.0, c.1 - h / 2.0);
        if flip {
            x.flip = !x.flip;
            x.rot = (if odd { 6 - x.rot } else { 4 - x.rot }) % 4;
        } else {
            x.rot = (x.rot + 1) % 4;
        }
    }
    if let (Some(was), Some(now), Some(pin)) = (base.part(uid), p.part(uid), d.pins.first()) {
        let (a, b) = (
            transform(was, d, pin.x, pin.y),
            transform(now, d, pin.x, pin.y),
        );
        let off = |a: f32, b: f32| {
            let f = (a - a.round()) - (b - b.round());
            if f.abs() > 0.01 { f } else { 0.0 }
        };
        fix = (off(a.0, b.0), off(a.1, b.1));
    }
    for x in p.parts.iter_mut().filter(|x| set.contains(&x.uid)) {
        x.x += fix.0;
        x.y += fix.1;
    }
    // a wire leaving the group is routed afresh
    for w in &mut p.wires {
        if set.contains(&w.a.uid) != set.contains(&w.b.uid) {
            w.bends.clear();
        }
    }
    follow(&mut p, base, defs, &set, &|b| {
        let m = map(b);
        (m.0 + fix.0, m.1 + fix.1)
    });
    p
}

/// `base` with a part drawn at `scale`; `anchor` (part-local) stays where it
/// is if the part moves freely. A plugged-in part keeps its pins in their
/// holes and only its body changes size.
pub fn resized(
    base: &Project,
    defs: Defs,
    uid: u32,
    scale: f32,
    anchor: Option<(f32, f32)>,
) -> Project {
    let mut p = base.clone();
    let Some(d) = base.part(uid).and_then(|x| defs(&x.part)) else {
        return p;
    };
    if d.kind == Kind::Breadboard || !scale.is_finite() {
        // its holes have to match the parts' pins
        return p;
    }
    let grip = grips(base, defs, uid);
    let probes = carried(base, defs, uid);
    let Some(x) = p.part_mut(uid) else { return p };
    let hold = anchor.map(|a| (a, body_pos(x, d, a.0, a.1)));
    x.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
    x.grip = grip;
    if !grip && let Some((a, was)) = hold {
        let now = body_pos(x, d, a.0, a.1);
        x.x += was.0 - now.0;
        x.y += was.1 - now.1;
    }
    let now = x.clone();
    follow_pins(&mut p, base, defs, &now, d, &probes);
    follow(&mut p, base, defs, &BTreeSet::from([uid]), &|b| b);
    p
}

/// Move the probes clipped to `part`'s pins to where those pins went.
fn follow_pins(
    p: &mut Project,
    base: &Project,
    defs: Defs,
    part: &Placed,
    d: &PartDef,
    probes: &BTreeSet<u32>,
) {
    let Some(was) = base.part(part.uid) else {
        return;
    };
    for x in p.parts.iter_mut() {
        if x.uid == part.uid || !probes.contains(&x.uid) {
            continue;
        }
        let Some(tip) = defs(&x.part).and_then(|pd| pins(x, pd).first().copied()) else {
            continue;
        };
        let on = d
            .pins
            .iter()
            .find(|pin| touch(&[transform(was, d, pin.x, pin.y)], &[tip]));
        if let Some(pin) = on {
            let (a, b) = (
                transform(was, d, pin.x, pin.y),
                transform(part, d, pin.x, pin.y),
            );
            x.x += b.0 - a.0;
            x.y += b.1 - a.1;
        }
    }
}

/// Does this part keep its pins at their real pitch when it is resized?
pub fn grips(project: &Project, defs: Defs, uid: u32) -> bool {
    let Some((x, d)) = project.part(uid).and_then(|x| Some((x, defs(&x.part)?))) else {
        return false;
    };
    if has_leads(d.kind) {
        return true;
    }
    let c = body_pos(x, d, d.size.0 / 2.0, d.size.1 / 2.0);
    project.parts.iter().any(|b| {
        defs(&b.part).is_some_and(|bd| {
            let r = body_rect(b, bd);
            bd.kind == Kind::Breadboard && c.0 > r.0 && c.0 < r.2 && c.1 > r.1 && c.1 < r.3
        })
    })
}

/// After a part was dropped somewhere: a resized module takes its real pin
/// pitch back over a breadboard, so that it plugs in.
pub fn regrip(project: &mut Project, defs: Defs, uid: u32) {
    let grip = grips(project, defs, uid);
    if let Some(x) = project.part_mut(uid)
        && x.scale != 1.0
    {
        x.grip = grip;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::catalog;
    use crate::project::{Netlist, PinRef};

    struct Fx {
        cat: Vec<PartDef>,
        p: Project,
    }

    impl Fx {
        fn def(&self, id: &str) -> Option<&PartDef> {
            self.cat.iter().find(|d| d.id == id)
        }
        fn add(&mut self, part: &str, x: f32, y: f32, rot: u8) -> u32 {
            let uid = self.p.uid();
            self.p.parts.push(Placed {
                uid,
                part: part.into(),
                x,
                y,
                rot,
                ..Default::default()
            });
            uid
        }
        fn wire(&mut self, a: (u32, &str), b: (u32, &str), bends: &[(f32, f32)]) {
            let uid = self.p.uid();
            let pin = |r: (u32, &str)| PinRef {
                uid: r.0,
                pin: r.1.into(),
            };
            self.p.wires.push(Wire {
                uid,
                a: pin(a),
                b: pin(b),
                bends: bends.to_vec(),
                color: Default::default(),
            });
        }
        /// Which pins are connected, independent of net numbers.
        fn nets(&self, p: &Project) -> Vec<Vec<PinRef>> {
            let mut n = Netlist::build(p, &|id| self.def(id)).nets;
            n.iter_mut().for_each(|v| v.sort());
            n.retain(|v| v.len() > 1);
            n.sort();
            n
        }
    }

    /// UNO → breadboard with an LED, a resistor, two probes and two wires.
    fn blink() -> (Fx, u32, u32) {
        let mut f = Fx {
            cat: catalog(),
            p: Project::default(),
        };
        let uno = f.add("arduino-uno-r3", 0.0, 0.0, 0);
        let bb = f.add("breadboard-830", 34.0, 1.0, 0);
        f.add("led", 49.0, 9.0, 2);
        f.add("resistor", 50.0, 14.0, 0);
        f.add("scope-probe", 49.0, 15.0, 0);
        f.add("scope-probe", 16.0, 1.0, 0);
        f.wire(
            (uno, "D13"),
            (bb, "A13"),
            &[(12.0, -0.5), (31.0, -0.5), (31.0, 23.0), (49.0, 23.0)],
        );
        f.wire((bb, "A18"), (bb, "BN15"), &[(54.0, 20.0)]);
        (f, uno, bb)
    }

    fn square(f: &Fx, p: &Project) -> bool {
        p.wires.iter().all(|w| {
            let end = |r: &PinRef| {
                let x = p.part(r.uid).unwrap();
                pin_pos(x, f.def(&x.part).unwrap(), &r.pin).unwrap()
            };
            let mut pts = vec![end(&w.a)];
            pts.extend(&w.bends);
            pts.push(end(&w.b));
            w.bends.is_empty()
                || pts
                    .windows(2)
                    .all(|s| near(s[0].0, s[1].0) || near(s[0].1, s[1].1))
        })
    }

    #[test]
    fn a_breadboard_takes_its_parts_probes_and_wires_along() {
        let (f, uno, bb) = blink();
        let defs = |id: &str| f.def(id);
        let set = carried(&f.p, &defs, bb);
        // everything but the UNO and the probe clipped to it
        assert_eq!(set.len(), 4, "{set:?}");
        assert!(!set.contains(&uno));
        let nets = f.nets(&f.p);
        for (dx, dy) in [(10.0, 0.0), (-3.0, 17.0), (0.0, -30.0), (25.5, 6.5)] {
            let p = shifted(&f.p, &defs, &set, dx, dy);
            assert_eq!(f.nets(&p), nets, "moved by {dx}, {dy}");
            assert!(
                square(&f, &p),
                "slanted wire after {dx}, {dy}: {:?}",
                p.wires
            );
            // a wire on the breadboard keeps its shape
            assert_eq!(p.wires[1].bends[0], (54.0 + dx, 20.0 + dy));
        }
        // the UNO takes only the probe on D9
        assert_eq!(carried(&f.p, &defs, uno).len(), 2);
    }

    #[test]
    fn turning_and_flipping_a_breadboard_keeps_the_circuit() {
        let (f, _, bb) = blink();
        let nets = f.nets(&f.p);
        let defs = |id: &str| f.def(id);
        let mut p = f.p.clone();
        for step in 0..12 {
            p = turned(&p, &defs, bb, step % 3 == 2);
            assert_eq!(f.nets(&p), nets, "step {step}");
            assert!(square(&f, &p), "step {step}");
        }
    }

    #[test]
    fn resizing_keeps_connections() {
        let (mut f, uno, bb) = blink();
        let xiao = f.add("seeed-xiao-esp32c6", 60.0, 8.0, 0);
        let nets = f.nets(&f.p);
        let defs = |id: &str| f.def(id);
        for x in f.p.parts.clone() {
            for s in [0.5, 1.15, 1.6, 3.0] {
                if x.uid == uno && s > 1.2 {
                    continue; // it would reach into the breadboard's holes
                }
                let p = resized(&f.p, &defs, x.uid, s, Some((0.0, 0.0)));
                assert_eq!(f.nets(&p), nets, "{} at {s}", x.part);
                assert!(square(&f, &p), "{} at {s}", x.part);
                let now = p.part(x.uid).unwrap();
                assert_eq!(now.scale, if x.uid == bb { 1.0 } else { s });
                let back = Project::parse(&p.to_json()).unwrap();
                assert_eq!(back, p);
            }
        }
        // a board on its own grows pins and all, from the held corner
        let p = resized(&f.p, &defs, uno, 2.0, Some((0.0, 0.0)));
        let d = f.def("arduino-uno-r3").unwrap();
        assert_eq!(body_rect(p.part(uno).unwrap(), d), (0.0, 0.0, 56.0, 42.0));
        assert_eq!(pin_pos(p.part(uno).unwrap(), d, "D13"), Some((24.0, 2.0)));
        // a module in a breadboard keeps its pins there, and lets go outside
        let mut p = resized(&f.p, &defs, xiao, 1.5, None);
        assert!(p.part(xiao).unwrap().grip);
        p = shifted(&p, &defs, &BTreeSet::from([xiao]), 0.0, 60.0);
        regrip(&mut p, &defs, xiao);
        assert!(!p.part(xiao).unwrap().grip);
        assert_eq!(
            resized(&f.p, &defs, uno, 99.0, None)
                .part(uno)
                .unwrap()
                .scale,
            3.0
        );
        assert!(Project::parse(&p.to_json().replace("\"scale\": 1.5", "\"scale\": 9.0")).is_err());
    }
}
