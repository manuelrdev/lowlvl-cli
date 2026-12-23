// SPDX-License-Identifier: Apache-2.0
//! What the Schematic and PCB Layout tabs share: which parts they show,
//! reference designators and values, the camera, and moving things around.

use crate::app::{Action, App, Cam, Drag, Hits, Sel, Tab, inside};
use crate::gfx::{Align, Gfx};
use lowlvl_sim_core::color;
use lowlvl_sim_core::part::{Kind, PartDef};
use lowlvl_sim_core::project::{Netlist, Placed, Project, Spot, prop, prop_f32};
use std::collections::BTreeMap;

pub type Pt = (f32, f32);
/// x0, y0, x1, y1
pub type Rect = (f32, f32, f32, f32);

pub fn overlaps(a: Rect, b: Rect) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

pub fn union(a: Rect, b: Rect) -> Rect {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

pub fn grown(r: Rect, m: f32) -> Rect {
    (r.0 - m, r.1 - m, r.2 + m, r.3 + m)
}

/// The camera of a sheet; it fits the content until the user moves it.
#[derive(Debug, Clone, Copy)]
pub struct SheetCam {
    pub cam: Cam,
    pub fit: bool,
}

impl Default for SheetCam {
    fn default() -> Self {
        Self {
            cam: Cam::default(),
            fit: true,
        }
    }
}

impl SheetCam {
    pub fn fit_to(&mut self, b: Rect, view: (f32, f32), max: f32) {
        let (w, h) = ((b.2 - b.0).max(1.0), (b.3 - b.1).max(1.0));
        let z = ((view.0 - 40.0) / w)
            .min((view.1 - 90.0) / h)
            .clamp(0.05, max);
        self.cam = Cam {
            x: (b.0 + b.2) / 2.0 - view.0 / z / 2.0,
            // the toolbar takes the top
            y: (b.1 + b.3) / 2.0 - (view.1 + 44.0) / z / 2.0,
            z,
        };
    }
}

/// A part on a sheet.
pub struct Item<'a> {
    pub placed: &'a Placed,
    pub def: &'a PartDef,
    pub refdes: String,
}

fn prefix(k: Kind) -> &'static str {
    match k {
        Kind::Resistor | Kind::Ldr => "R",
        Kind::Led | Kind::RgbLed | Kind::NeoPixel => "D",
        Kind::Capacitor => "C",
        Kind::Button | Kind::Switch => "SW",
        Kind::Pot => "RV",
        Kind::Servo | Kind::DcMotor | Kind::Stepper => "M",
        Kind::Buzzer => "BZ",
        Kind::Lcd1602 | Kind::Oled => "DS",
        Kind::Supply => "PS",
        Kind::Probe => "TP",
        _ => "U",
    }
}

/// Every part but the breadboards (which are wiring, not components), in
/// placement order, with its reference designator.
pub fn items<'a>(
    project: &'a Project,
    defs: &dyn Fn(&str) -> Option<&'a PartDef>,
) -> Vec<Item<'a>> {
    let mut v: Vec<(&Placed, &PartDef)> = project
        .parts
        .iter()
        .filter_map(|p| Some((p, defs(&p.part)?)))
        .filter(|(_, d)| d.kind != Kind::Breadboard)
        .collect();
    // boards first, so that the board is U1
    v.sort_by_key(|(p, d)| (d.mcu.is_none(), p.uid));
    let mut count: BTreeMap<&str, u32> = BTreeMap::new();
    v.into_iter()
        .map(|(placed, def)| {
            let pre = prefix(def.kind);
            let n = count.entry(pre).or_default();
            *n += 1;
            Item {
                placed,
                def,
                refdes: format!("{pre}{n}"),
            }
        })
        .collect()
}

/// A title without its parenthetical (`LED (Red/Green/…)` → `LED`).
pub fn short_title(t: &str) -> String {
    t.split(" (").next().unwrap_or(t).to_string()
}

/// What stands next to the reference designator.
pub fn value(p: &Placed, d: &PartDef) -> String {
    let ohms = || {
        prop(p, d, "ohms")
            .and_then(color::parse_ohms)
            .map(color::format_ohms)
            .unwrap_or_default()
    };
    match d.kind {
        Kind::Resistor | Kind::Pot => ohms(),
        Kind::Capacitor => crate::draw_parts::farads(prop_f32(p, d, "farads", 1e-4)),
        Kind::Led => prop(p, d, "color").unwrap_or("red").to_string(),
        Kind::Supply => format!("{} V", prop(p, d, "volts").unwrap_or("5")),
        Kind::MotorDriver => prop(p, d, "chip").unwrap_or("L298N").to_string(),
        Kind::Probe => format!("CH{}", prop(p, d, "channel").unwrap_or("1")),
        Kind::Button => "Pushbutton".into(),
        Kind::Servo => "Servo".into(),
        Kind::Ldr => "LDR".into(),
        _ => short_title(&d.title),
    }
}

/// How a net is shown when it is a supply rail.
pub fn rail(net: usize, netlist: &Netlist, project: &Project, defs: &DefFn) -> Option<String> {
    let mut plus = None;
    let board = project
        .parts
        .iter()
        .any(|p| defs(&p.part).is_some_and(|d| d.mcu.is_some()));
    for r in netlist.nets.get(net)? {
        let Some(p) = project.part(r.uid) else {
            continue;
        };
        let Some(d) = defs(&p.part) else { continue };
        if d.mcu.is_some() {
            match crate::ui::base_pin_name(&r.pin) {
                "GND" => return Some("GND".into()),
                "5V" => plus = Some("+5V".to_string()),
                "3V3" => plus = Some("+3.3V".to_string()),
                _ => {}
            }
        } else if d.kind == Kind::Supply {
            if r.pin == "-" && !board {
                return Some("GND".into());
            }
            if r.pin == "+" && plus.is_none() {
                plus = Some(format!("+{}V", prop(p, d, "volts").unwrap_or("5")));
            }
        }
    }
    plus
}

pub type DefFn<'a> = dyn Fn(&str) -> Option<&'a PartDef> + 'a;

impl App {
    pub fn sheet_cam(&mut self) -> Option<&mut Cam> {
        let v = match self.tab {
            Tab::Schematic => &mut self.schematic.view,
            Tab::Pcb => &mut self.board.view,
            _ => return None,
        };
        // from here on the user is in charge
        v.fit = false;
        Some(&mut v.cam)
    }

    fn sheet_world(&self) -> Pt {
        let cam = match self.tab {
            Tab::Pcb => self.board.view.cam,
            _ => self.schematic.view.cam,
        };
        let c = self.canvas_rect();
        (
            (self.mouse.0 - c.0) / cam.z + cam.x,
            (self.mouse.1 - c.1) / cam.z + cam.y,
        )
    }

    /// Part at the pointer and where it stands on this sheet.
    fn sheet_hit(&self) -> Option<(u32, Spot)> {
        let w = self.sheet_world();
        match self.tab {
            Tab::Schematic => self.schematic.hit(w),
            Tab::Pcb => self.board.hit(w),
            _ => None,
        }
    }

    /// The schematic net under the cursor.
    pub fn sheet_net(&self) -> Option<usize> {
        let (x, y) = self.mouse;
        if self.tab != Tab::Schematic || !inside(self.canvas_rect(), x, y) {
            return None;
        }
        let w = self.sheet_world();
        let reach = 6.0 / self.schematic.view.cam.z.max(0.1);
        let nets = self.schematic.layout.nets.iter();
        nets.flat_map(|n| n.segs.iter().map(move |s| (n.net, s)))
            .map(|(n, s)| (n, crate::app::seg_dist(s.0, s.1, w)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n)
    }

    fn spots(&mut self) -> &mut BTreeMap<u32, Spot> {
        if self.tab == Tab::Pcb {
            &mut self.project.pcb
        } else {
            &mut self.project.schematic
        }
    }

    pub fn sheet_down(&mut self) {
        if self.space {
            return self.sheet_pan();
        }
        let w = self.sheet_world();
        let Some((uid, spot)) = self.sheet_hit() else {
            self.sel = Sel::None;
            return self.sheet_pan();
        };
        self.sel = Sel::Part(uid);
        self.drag = Drag::Sheet {
            uid,
            grab: (w.0 - spot.x, w.1 - spot.y),
            before: Box::new(self.project.clone()),
        };
    }

    pub fn sheet_pan(&mut self) {
        let from = self.mouse;
        if let Some(c) = self.sheet_cam() {
            let cam = (c.x, c.y);
            self.drag = Drag::SheetPan { from, cam };
        }
    }

    pub fn sheet_drag(&mut self, uid: u32, grab: Pt) {
        let w = self.sheet_world();
        // the schematic's grid is 10 units, the board's 0.05"
        let (step, limit) = if self.tab == Tab::Pcb {
            (0.5, 150.0)
        } else {
            (10.0, 3000.0)
        };
        let snap = |v: f32| ((v / step).round() * step).clamp(-limit, limit);
        let to = (snap(w.0 - grab.0), snap(w.1 - grab.1));
        let now = match self.tab {
            Tab::Pcb => self.board.spot(uid),
            _ => self.schematic.spot(uid),
        };
        let Some(now) = now else { return };
        if (now.x, now.y) != to {
            // the picture must not rescale under the pointer
            self.sheet_cam();
            self.spots().insert(
                uid,
                Spot {
                    x: to.0,
                    y: to.1,
                    rot: now.rot,
                },
            );
            self.generation += 1;
        }
    }

    pub fn sheet_rotate(&mut self) {
        let Sel::Part(uid) = self.sel else { return };
        let now = match self.tab {
            Tab::Pcb => self.board.spot(uid),
            _ => self.schematic.spot(uid),
        };
        let Some(mut s) = now else { return };
        // a box with pins on its sides is mirrored, not turned
        let by = if self.tab == Tab::Schematic && self.schematic.is_block(uid) {
            2
        } else {
            1
        };
        s.rot = (s.rot + by) % 4;
        let before = self.project.clone();
        self.spots().insert(uid, s);
        self.commit(before);
    }

    pub fn sheet_zoom(&mut self, f: f32, sx: f32, sy: f32) {
        let c = self.canvas_rect();
        let max = if self.tab == Tab::Pcb { 80.0 } else { 6.0 };
        if let Some(cam) = self.sheet_cam() {
            let (wx, wy) = ((sx - c.0) / cam.z + cam.x, (sy - c.1) / cam.z + cam.y);
            cam.z = (cam.z * f).clamp(0.1, max);
            cam.x = wx - (sx - c.0) / cam.z;
            cam.y = wy - (sy - c.1) / cam.z;
        }
    }

    /// A row of buttons along the top of a sheet; the flag marks the ones
    /// that are switched on.
    pub fn sheet_toolbar(
        &self,
        g: &mut Gfx,
        r: (f32, f32, f32, f32),
        buttons: &[(&str, Action, bool)],
        note: &str,
        hits: &mut Hits,
    ) {
        let pal = self.pal;
        let size = 11.5;
        let (mut x, y, h) = (r.0 + 12.0, r.1 + 10.0, 24.0);
        g.push_region((r.0, r.1, r.2, 44.0), "sheet toolbar");
        for (label, action, on) in buttons {
            let w = g.text_width(label, size) + 20.0;
            if x + w > r.0 + r.2 - 8.0 {
                break;
            }
            let hover = inside((x, y, w, h), self.mouse.0, self.mouse.1);
            let fill = if *on {
                pal.accent.mix(pal.panel, 0.65)
            } else if hover {
                pal.selection
            } else {
                pal.elev
            };
            g.rounded(x, y, w, h, 6.0, fill, 0.97);
            let edge = if *on { pal.accent } else { pal.border };
            g.rounded_stroke(x, y, w, h, 6.0, edge, 1.0);
            g.text(x + w / 2.0, y + 5.5, size, pal.fg, label, Align::Center);
            hits.buttons.push((x, y, w, h, *action));
            x += w + 6.0;
        }
        let room = r.0 + r.2 - 12.0 - x - 8.0;
        if room > 80.0 {
            let t = g.fit(note, 11.0, room);
            g.text(r.0 + r.2 - 12.0, y + 6.0, 11.0, pal.muted, &t, Align::Right);
        }
        g.pop_region();
    }
}
