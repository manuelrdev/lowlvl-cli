// SPDX-License-Identifier: Apache-2.0
//! The window chrome around the canvas: menu bar, tab bar, control bar, the
//! parts palette and inspector dock, the status bar, the in-canvas scope
//! overlay and the popups. Every label is measured with the real font and
//! drawn inside a named region, so the layout test can prove nothing clips.

use crate::app::{
    Action, App, CTRL_H, Drag, Dropdown, Focus, Hits, LinkState, MENU_H, MenuItem, SPEEDS,
    STATUS_H, Sel, TAB_H, TIMEBASES, Tab, TriggerSet, ZOOM_STEPS, inside,
};
use crate::draw_parts::{CHANNEL, thumbnail};
use crate::gfx::{Align, Gfx, Rgb};
use crate::templates;
use crate::theme::Performance;
use crate::views::speed_text;
use lowlvl_sim_core::color;
use lowlvl_sim_core::part::{Brand, Kind};
use lowlvl_sim_core::project::{WireColor, prop};
use lowlvl_sim_core::scope::{Slope, Sweep};

/// A vector icon drawn at (x, y) with size and colour.
type Icon = fn(&mut Gfx, f32, f32, f32, Rgb);
pub const FS: f32 = 12.5;
const SMALL: f32 = 11.0;
const PAD: f32 = 12.0;
const INSPECTOR_PAD: f32 = 14.0;
const CARD_H: f32 = 92.0;
const ROW_H: f32 = 22.0;

/// Text on a filled accent: near-black where it reads, else lighter.
fn on(c: Rgb) -> Rgb {
    Rgb::hex(0x0B0F16).readable_on(c)
}

// ----------------------------------------------------------------- icons

fn icon_play(g: &mut Gfx, x: f32, y: f32, s: f32, c: Rgb) {
    g.polygon(&[(x, y), (x + s * 0.85, y + s / 2.0), (x, y + s)], c, 1.0);
}

fn icon_pause(g: &mut Gfx, x: f32, y: f32, s: f32, c: Rgb) {
    g.rect(x, y, s * 0.32, s, c);
    g.rect(x + s * 0.58, y, s * 0.32, s, c);
}

fn icon_reset(g: &mut Gfx, x: f32, y: f32, s: f32, c: Rgb) {
    let (cx, cy, r) = (x + s / 2.0, y + s / 2.0, s * 0.4);
    let pts: Vec<(f32, f32)> = (0..=14)
        .map(|i| {
            let a = (-60.0 + i as f32 * 20.0f32).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect();
    g.polyline(&pts, c, 1.6, 1.0);
    let (ex, ey) = pts[0];
    g.polygon(
        &[
            (ex - 3.5, ey - 1.0),
            (ex + 2.0, ey - 3.5),
            (ex + 1.0, ey + 2.5),
        ],
        c,
        1.0,
    );
}

fn icon_search(g: &mut Gfx, x: f32, y: f32, s: f32, c: Rgb) {
    g.ring(x + s * 0.42, y + s * 0.42, s * 0.3, c, 1.5);
    g.line(
        x + s * 0.64,
        y + s * 0.64,
        x + s * 0.95,
        y + s * 0.95,
        c,
        1.8,
    );
}

fn icon_tab(g: &mut Gfx, t: Tab, x: f32, y: f32, c: Rgb) {
    let s = 14.0;
    match t {
        Tab::Breadboard => {
            g.rounded_stroke(x, y + 1.0, s, s - 2.0, 2.0, c, 1.2);
            for r in 0..3 {
                for k in 0..4 {
                    g.rect(
                        x + 2.5 + k as f32 * 3.0,
                        y + 3.5 + r as f32 * 3.0,
                        1.4,
                        1.4,
                        c,
                    );
                }
            }
        }
        Tab::Schematic => {
            let pts: Vec<(f32, f32)> = [0.0, 3.0, 4.5, 6.5, 8.5, 10.5, 12.0, 14.0]
                .iter()
                .enumerate()
                .map(|(i, px)| {
                    let dy = match i {
                        2 | 4 => -3.5,
                        3 | 5 => 3.5,
                        _ => 0.0,
                    };
                    (x + px, y + s / 2.0 + dy)
                })
                .collect();
            g.polyline(&pts, c, 1.4, 1.0);
        }
        Tab::Pcb => {
            g.rounded_stroke(x + 3.0, y + 3.0, 8.0, 8.0, 1.0, c, 1.3);
            for k in 0..3 {
                let o = 4.5 + k as f32 * 2.5;
                g.line(x + o, y, x + o, y + 3.0, c, 1.0);
                g.line(x + o, y + 11.0, x + o, y + 14.0, c, 1.0);
                g.line(x, y + o, x + 3.0, y + o, c, 1.0);
                g.line(x + 11.0, y + o, x + 14.0, y + o, c, 1.0);
            }
        }
        Tab::Bridge => {
            g.text(x - 1.0, y, SMALL, c, "</>", Align::Left);
        }
        Tab::Scope => {
            g.polyline(
                &[
                    (x, y + 11.0),
                    (x + 3.0, y + 11.0),
                    (x + 3.0, y + 3.0),
                    (x + 7.0, y + 3.0),
                    (x + 7.0, y + 11.0),
                    (x + 11.0, y + 11.0),
                    (x + 11.0, y + 3.0),
                    (x + 14.0, y + 3.0),
                ],
                c,
                1.4,
                1.0,
            );
        }
    }
}

impl App {
    pub fn menus(&self) -> Vec<(&'static str, Vec<MenuItem>)> {
        let item = |label: &str, keys: &'static str, action: Action| MenuItem {
            label: label.into(),
            keys,
            action,
            checked: None,
        };
        let check = |label: &str, on: bool, action: Action| MenuItem {
            label: label.into(),
            keys: "",
            action,
            checked: Some(on),
        };
        let s = &self.settings;
        let mut file = vec![
            item("New", "Ctrl+N", Action::New),
            item("Open .lsim…", "Ctrl+O", Action::Open),
            item("Save", "Ctrl+S", Action::Save),
            item("Save As…", "Ctrl+Shift+S", Action::SaveAs),
        ];
        if s.last_project.is_some() {
            file.push(item("Open Last Circuit", "", Action::OpenLast));
        }
        file.push(item("Examples…", "E", Action::Examples));
        file.push(item("Exit", "Ctrl+Q", Action::Exit));
        let mut sim = vec![
            item("Run", "F5", Action::Run),
            item("Pause", "F5", Action::Pause),
            item("Step 1 ms", "F6", Action::Step),
            item("Reset", "", Action::Reset),
        ];
        for sp in SPEEDS {
            sim.push(check(
                &format!("Speed {}×", speed_text(f32::from(sp) / 100.0)),
                (self.view.speed * 100.0).round() as u8 == sp,
                Action::Speed(sp),
            ));
        }
        let examples = templates::EXAMPLES
            .iter()
            .enumerate()
            .map(|(i, e)| item(e.title, "", Action::Template(i)))
            .chain([item("Browse Examples…", "E", Action::Examples)])
            .collect();
        let mode = match (s.snap, s.fine) {
            (true, false) => 0,
            (true, true) => 1,
            _ => 2,
        };
        let mut window: Vec<MenuItem> = Tab::ALL
            .iter()
            .enumerate()
            .map(|(i, t)| check(t.label(), self.tab == *t, Action::Tab(i as u8)))
            .collect();
        window.push(MenuItem {
            keys: "Ctrl+B",
            ..check("Right Dock", s.dock_open, Action::Dock)
        });
        window.push(check("Scope Overlay", s.scope_dock, Action::ScopeDock));
        window.push(item("Themes…", "T", Action::Themes));
        vec![
            ("File", file),
            (
                "Edit",
                vec![
                    item("Undo", "Ctrl+Z", Action::Undo),
                    item("Redo", "Ctrl+Shift+Z", Action::Redo),
                    item("Duplicate", "Ctrl+D", Action::Duplicate),
                    item("Delete", "Del", Action::Delete),
                    item("Lock Position", "", Action::Lock),
                    item("Add a Note", "N", Action::AddNote),
                ],
            ),
            (
                "Part",
                vec![
                    item("Import Part (.fzpz / .json)…", "Ctrl+I", Action::ImportPart),
                    item("Export Selected Part…", "", Action::ExportPart),
                    item("Rotate 90°", "R", Action::Rotate),
                    item("Flip", "F", Action::Flip),
                    item("Larger", "+", Action::Resize(1)),
                    item("Smaller", "-", Action::Resize(-1)),
                    item("Original Size", "", Action::Resize(0)),
                    check("Probe Tool", self.probe_tool, Action::ProbeTool),
                ],
            ),
            (
                "View",
                vec![
                    item("Zoom 100%", "", Action::Zoom(100)),
                    item("Fit Canvas", "Ctrl+0", Action::ResetZoom),
                    MenuItem {
                        // macOS keeps F11 for itself
                        keys: if cfg!(target_os = "macos") {
                            "Ctrl+Shift+B"
                        } else {
                            "F11"
                        },
                        ..check("Focus Canvas", self.focus_canvas, Action::FocusCanvas)
                    },
                    check("Show Grid", s.grid, Action::Grid),
                    check("Snap 0.1\"", mode == 0, Action::GridMode(0)),
                    check("Snap 0.05\" (fine)", mode == 1, Action::GridMode(1)),
                    check("Free placement", mode == 2, Action::GridMode(2)),
                    check("Show Current Flow", s.current_flow, Action::Flow),
                    check(
                        "High Quality",
                        s.performance == Performance::High,
                        Action::Perf(Performance::High),
                    ),
                    check(
                        "Legacy / Low-Spec",
                        s.performance == Performance::Legacy,
                        Action::Perf(Performance::Legacy),
                    ),
                ],
            ),
            ("Simulation", sim),
            ("Examples", examples),
            (
                "Tools",
                vec![
                    item(
                        if self.link.is_some() {
                            "Disconnect lowlvl-cli"
                        } else {
                            "Connect lowlvl-cli"
                        },
                        "",
                        Action::LinkToggle,
                    ),
                    item("Launch lowlvl-cli", "", Action::LaunchCli),
                    item("Launch lowlvl-desktop", "", Action::LaunchDesktop),
                    item(
                        "Load Firmware (.hex / .elf / sketch)…",
                        "",
                        Action::LoadFirmware,
                    ),
                    check(
                        "Sync theme with lowlvl-cli",
                        s.sync_theme,
                        Action::SyncTheme,
                    ),
                ],
            ),
            ("Window", window),
            (
                "Help",
                vec![
                    item("Keyboard Shortcuts", "F1", Action::Shortcuts),
                    item("About lowlvl-sim", "", Action::About),
                ],
            ),
        ]
    }

    /// Everything around the canvas, drawn after it.
    pub fn chrome(&mut self, g: &mut Gfx, hits: &mut Hits) {
        self.control_bar(g, hits);
        if !self.focus_canvas {
            self.tab_bar(g, hits);
            self.dock(g, hits);
            self.status_bar(g, hits);
            self.menu_bar(g, hits);
        }
        self.popups(g, hits);
    }

    fn menu_bar(&mut self, g: &mut Gfx, hits: &mut Hits) {
        let pal = self.pal;
        let w = self.size.0;
        g.rect(0.0, 0.0, w, MENU_H, pal.panel);
        g.rect(0.0, MENU_H - 1.0, w, 1.0, pal.border);
        g.push_region((0.0, 0.0, w, MENU_H), "menu bar");
        let menus = self.menus();
        let mut x = 6.0;
        let mut open_at = None;
        for (i, (title, _)) in menus.iter().enumerate() {
            let mw = g.text_width(title, FS) + 18.0;
            let open = self.menu == Some(i);
            let hover = inside((x, 0.0, mw, MENU_H), self.mouse.0, self.mouse.1);
            if open || hover {
                g.rounded(x, 3.0, mw, MENU_H - 6.0, 4.0, pal.selection, 1.0);
            }
            g.text(x + 9.0, 6.5, FS, pal.fg, title, Align::Left);
            hits.menus.push((x, 0.0, mw, MENU_H, i));
            if open {
                open_at = Some((i, x));
            }
            x += mw;
        }
        // the document title, right-aligned in whatever room is left
        let title = format!(
            "{}{} — lowlvl-sim",
            self.path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("{}.lsim", self.project.name.replace(' ', "_"))),
            if self.dirty { " •" } else { "" }
        );
        let room = w - x - 2.0 * PAD;
        if room > 60.0 {
            let t = g.fit(&title, FS, room);
            g.text(w - PAD, 6.5, FS, pal.muted, &t, Align::Right);
        }
        g.pop_region();
        if let Some((i, x)) = open_at {
            let items = &menus[i].1;
            self.dropdown_list(g, hits, x, MENU_H, items);
        }
    }

    /// A dropdown list of menu items at (x, y), kept inside the window.
    fn dropdown_list(&self, g: &mut Gfx, hits: &mut Hits, x: f32, y: f32, items: &[MenuItem]) {
        let pal = self.pal;
        let keys: Vec<String> = items.iter().map(|it| crate::ui::os_keys(it.keys)).collect();
        let iw = items
            .iter()
            .zip(&keys)
            .map(|(it, k)| g.text_width(&it.label, FS) + g.text_width(k, SMALL) + 64.0)
            .fold(200.0, f32::max)
            .min(self.size.0 - 8.0);
        let ih = 24.0;
        let h = ih * items.len() as f32 + 8.0;
        let y = y.min(self.size.1 - h - 4.0).max(4.0);
        let x = x.min(self.size.0 - iw - 4.0).max(4.0);
        g.rounded(x + 2.0, y + 4.0, iw, h, 6.0, Rgb(0, 0, 0), 0.28);
        g.rounded(x, y, iw, h, 6.0, pal.elev, 1.0);
        g.rounded_stroke(x, y, iw, h, 6.0, pal.border, 1.0);
        g.push_region((x, y, iw, h), "dropdown");
        for (k, (it, keys)) in items.iter().zip(&keys).enumerate() {
            let iy = y + 4.0 + k as f32 * ih;
            if inside((x, iy, iw, ih), self.mouse.0, self.mouse.1) {
                g.rounded(x + 4.0, iy, iw - 8.0, ih, 4.0, pal.selection, 1.0);
            }
            if it.checked == Some(true) {
                g.text(x + 10.0, iy + 5.0, FS, pal.accent, "✓", Align::Left);
            }
            let kw = if keys.is_empty() {
                0.0
            } else {
                g.text(
                    x + iw - 12.0,
                    iy + 6.0,
                    SMALL,
                    pal.muted,
                    keys,
                    Align::Right,
                ) + 16.0
            };
            let label = g.fit(&it.label, FS, iw - 40.0 - kw);
            g.text(x + 28.0, iy + 5.0, FS, pal.fg, &label, Align::Left);
            hits.menu_items.push((x, iy, iw, ih, it.action));
        }
        g.pop_region();
    }

    fn tab_bar(&mut self, g: &mut Gfx, hits: &mut Hits) {
        let pal = self.pal;
        let (w, y) = (self.size.0, MENU_H);
        g.rect(0.0, y, w, TAB_H, pal.panel);
        g.rect(0.0, y + TAB_H - 1.0, w, 1.0, pal.border);
        g.push_region((0.0, y, w, TAB_H), "tab bar");
        let mut x = 8.0;
        for t in Tab::ALL {
            let label = t.label();
            let tw = 14.0 + 7.0 + g.text_width(label, FS) + 24.0;
            if x + tw > w - 8.0 {
                break;
            }
            let active = self.tab == t;
            let hover = inside((x, y, tw, TAB_H), self.mouse.0, self.mouse.1);
            if active {
                g.rounded(x, y + 4.0, tw, TAB_H - 4.0, 6.0, pal.canvas, 1.0);
                g.rect(x + 6.0, y + TAB_H - 2.0, tw - 12.0, 2.0, pal.accent);
            } else if hover {
                g.rounded(x, y + 4.0, tw, TAB_H - 8.0, 6.0, pal.elev, 1.0);
            }
            let c = if active { pal.accent } else { pal.muted };
            icon_tab(g, t, x + 12.0, y + 9.0, c);
            g.text(
                x + 12.0 + 14.0 + 7.0,
                y + 9.0,
                FS,
                if active { pal.fg } else { pal.muted },
                label,
                Align::Left,
            );
            hits.tabs.push((x, y, tw, TAB_H, t));
            x += tw + 2.0;
        }
        g.pop_region();
    }

    /// A control-bar button; returns its width.
    #[allow(clippy::too_many_arguments)]
    fn ctrl_button(
        &self,
        g: &mut Gfx,
        hits: &mut Hits,
        x: f32,
        label: &str,
        icon: Option<Icon>,
        fill: Option<Rgb>,
        action: Action,
    ) -> f32 {
        let pal = self.pal;
        let y = self.ctrl_y() + 6.0;
        let h = CTRL_H - 12.0;
        let iw = if icon.is_some() { 16.0 } else { 0.0 };
        let w = iw + g.text_width(label, FS) + 22.0;
        let hover = inside((x, y, w, h), self.mouse.0, self.mouse.1);
        let (bg, fg) = match fill {
            Some(c) => (
                if hover {
                    c.mix(Rgb(255, 255, 255), 0.12)
                } else {
                    c
                },
                on(c),
            ),
            None => (if hover { pal.selection } else { pal.elev }, pal.fg),
        };
        g.rounded(x, y, w, h, h / 2.0, bg, 1.0);
        if fill.is_none() {
            g.rounded_stroke(x, y, w, h, h / 2.0, pal.border, 1.0);
        }
        if let Some(f) = icon {
            f(g, x + 11.0, y + h / 2.0 - 5.0, 10.0, fg);
        }
        g.text(x + 11.0 + iw, y + 5.0, FS, fg, label, Align::Left);
        hits.buttons.push((x, y, w, h, action));
        w
    }

    fn control_bar(&mut self, g: &mut Gfx, hits: &mut Hits) {
        let pal = self.pal;
        let (w, y) = (self.size.0, self.ctrl_y());
        g.rect(0.0, y, w, CTRL_H, pal.panel.mix(pal.bg, 0.4));
        g.rect(0.0, y + CTRL_H - 1.0, w, 1.0, pal.border);
        g.push_region((0.0, y, w, CTRL_H), "control bar");
        let running = self.view.running;
        // long labels while they fit, short ones in narrow windows
        let speed = speed_text(self.view.speed);
        let run_long = format!("Run (Simulation Live - {speed}x)");
        let run_short = format!("Running {speed}x");
        let needed =
            g.text_width(&run_long, FS) + g.text_width("● Linked · ATmega328P", FS) + 790.0;
        let run_label = if !running {
            "Run".to_string()
        } else if needed <= w {
            run_long
        } else {
            run_short
        };
        let mut x = PAD;
        x += self.ctrl_button(
            g,
            hits,
            x,
            &run_label,
            Some(icon_play),
            running.then_some(pal.ok),
            Action::Run,
        ) + 6.0;
        x += self.ctrl_button(g, hits, x, "Pause", Some(icon_pause), None, Action::Pause) + 6.0;
        x += self.ctrl_button(g, hits, x, "Reset", Some(icon_reset), None, Action::Reset) + 14.0;
        g.rect(x - 8.0, y + 9.0, 1.0, CTRL_H - 18.0, pal.border);
        // narrow windows need the room for the link
        let narrow = w < 900.0;
        let zoom = format!("Zoom: {}% ▾", self.zoom_pct());
        let zoom = zoom.trim_start_matches(if narrow { "Zoom: " } else { "" });
        if self.dropdown == Some(Dropdown::Zoom) {
            hits.dropdown_at = (x, y + CTRL_H - 2.0);
        }
        let zw = self.ctrl_button(
            g,
            hits,
            x,
            zoom,
            None,
            None,
            Action::OpenDropdown(Dropdown::Zoom),
        );
        x += zw + 6.0;
        let grid = match (self.settings.snap, self.settings.fine) {
            (true, false) => "Grid: 0.1\" ▾",
            (true, true) => "Grid: 0.05\" ▾",
            _ => "Grid: Off ▾",
        };
        let grid = grid.trim_start_matches(if narrow { "Grid: " } else { "" });
        if self.dropdown == Some(Dropdown::Grid) {
            hits.dropdown_at = (x, y + CTRL_H - 2.0);
        }
        x += self.ctrl_button(
            g,
            hits,
            x,
            grid,
            None,
            None,
            Action::OpenDropdown(Dropdown::Grid),
        ) + 6.0;
        let probe = if self.probe_tool {
            "● Probe Active"
        } else {
            "○ Probe"
        };
        x += self.ctrl_button(
            g,
            hits,
            x,
            probe,
            None,
            self.probe_tool.then_some(pal.accent2),
            Action::ProbeTool,
        ) + 6.0;
        x += self.ctrl_button(g, hits, x, "Examples", None, None, Action::Examples);
        let mut right = w - PAD;
        if self.focus_canvas {
            let label = "Exit Focus";
            let bw = g.text_width(label, FS) + 22.0;
            self.ctrl_button(g, hits, right - bw, label, None, None, Action::FocusCanvas);
            right -= bw + 6.0;
        }
        self.link_pill(g, hits, x + 12.0, right);
        g.pop_region();
    }

    /// The link's state, right-aligned at `right`; the longest text that
    /// starts after `left`. A click opens the Bridge tab.
    fn link_pill(&self, g: &mut Gfx, hits: &mut Hits, left: f32, right: f32) {
        let pal = self.pal;
        let (c, texts) = match self.link_state() {
            LinkState::Off => (pal.muted, vec!["○ Link IDE".to_string()]),
            LinkState::Waiting => (
                pal.warn,
                vec!["◌ Waiting for IDE…".into(), "◌ Waiting…".into()],
            ),
            LinkState::Linked => {
                let chip = self.chip().map(|c| format!("● Linked · {c}"));
                let short = ["● Linked".to_string()];
                (pal.ok, chip.into_iter().chain(short).collect())
            }
            LinkState::Flashing => (pal.accent, vec!["⚡ Flashing…".into()]),
        };
        let y = self.ctrl_y() + 6.0;
        let h = CTRL_H - 12.0;
        for t in texts {
            let w = g.text_width(&t, FS) + 22.0;
            let x = right - w;
            if x < left {
                continue;
            }
            let hover = inside((x, y, w, h), self.mouse.0, self.mouse.1);
            let fill = if hover { pal.selection } else { pal.elev };
            g.rounded(x, y, w, h, h / 2.0, fill, 1.0);
            g.rounded_stroke(x, y, w, h, h / 2.0, c.mix(pal.panel, 0.3), 1.0);
            let ink = c.readable_on(fill);
            g.text(x + 11.0, y + 5.0, FS, ink, &t, Align::Left);
            hits.buttons.push((x, y, w, h, Action::LinkPill));
            return;
        }
    }

    /// The tab on the dock's edge that hides it or brings it back.
    fn dock_handle(&self, g: &mut Gfx, hits: &mut Hits, x0: f32, top: f32, h: f32) {
        let pal = self.pal;
        let r = (x0 - 15.0, top + (h - 48.0) / 2.0, 15.0, 48.0);
        let hover = inside(r, self.mouse.0, self.mouse.1);
        let fill = if hover { pal.selection } else { pal.elev };
        g.rounded(r.0, r.1, r.2, r.3, 4.0, fill, 1.0);
        let edge = if hover { pal.accent } else { pal.border };
        g.rounded_stroke(r.0, r.1, r.2, r.3, 4.0, edge, 1.0);
        let arrow = if self.dock_shown() { "›" } else { "‹" };
        g.text(
            r.0 + 7.5,
            r.1 + 15.0,
            FS + 2.0,
            pal.fg,
            arrow,
            Align::Center,
        );
        hits.buttons.push((r.0, r.1, r.2, r.3, Action::Dock));
    }

    fn dock(&mut self, g: &mut Gfx, hits: &mut Hits) {
        let pal = self.pal;
        let top = self.ctrl_y() + CTRL_H;
        let h = self.size.1 - top - STATUS_H;
        if !self.dock_shown() {
            self.dock_handle(g, hits, self.size.0, top, h);
            return;
        }
        let dw = self.dock_w();
        let x0 = self.size.0 - dw;
        self.dock_handle(g, hits, x0, top, h);
        g.rect(x0, top, dw, h, pal.panel);
        let split_hover = matches!(self.drag, Drag::Splitter { .. })
            || inside((x0 - 3.0, top, 6.0, h), self.mouse.0, self.mouse.1);
        g.rect(
            x0,
            top,
            if split_hover { 2.0 } else { 1.0 },
            h,
            if split_hover { pal.accent } else { pal.border },
        );
        hits.splitter = (x0 - 3.0, top, 6.0, h);
        // a tiling window manager may ignore the minimum window size
        let ph_max = (h - 140.0).max(160.0);
        let ph = (h * self.settings.palette_frac).clamp(ph_max.min(220.0), ph_max);
        self.palette(g, hits, (x0, top, dw, ph));
        let iy = top + ph;
        let ihover = matches!(self.drag, Drag::DockSplit { .. })
            || inside((x0, iy - 3.0, dw, 6.0), self.mouse.0, self.mouse.1);
        g.rect(
            x0,
            iy,
            dw,
            if ihover { 2.0 } else { 1.0 },
            if ihover { pal.accent } else { pal.border },
        );
        hits.dock_split = (x0, iy - 3.0, dw, 6.0);
        self.inspector(g, hits, (x0, iy + 1.0, dw, top + h - iy - 1.0));
    }

    fn palette(&mut self, g: &mut Gfx, hits: &mut Hits, r: (f32, f32, f32, f32)) {
        let pal = self.pal;
        let (x0, top, dw, ph) = r;
        g.push_region((x0 + PAD, top, dw - 2.0 * PAD, ph), "palette");
        // header with the import button
        let bw = g.text_width("+ Import", SMALL) + 18.0;
        let (bx, by) = (x0 + dw - PAD - bw, top + 8.0);
        let hover = inside((bx, by, bw, 22.0), self.mouse.0, self.mouse.1);
        g.rounded(
            bx,
            by,
            bw,
            22.0,
            11.0,
            if hover { pal.accent } else { pal.elev },
            1.0,
        );
        g.rounded_stroke(bx, by, bw, 22.0, 11.0, pal.accent.mix(pal.panel, 0.35), 1.0);
        g.text(
            bx + bw / 2.0,
            by + 5.0,
            SMALL,
            if hover { on(pal.accent) } else { pal.accent },
            "+ Import",
            Align::Center,
        );
        hits.buttons.push((bx, by, bw, 22.0, Action::ImportPart));
        let head = g.fit("PARTS PALETTE", SMALL, bx - x0 - PAD - 8.0);
        g.text(x0 + PAD, top + 12.0, SMALL, pal.accent2, &head, Align::Left);
        // search
        let sy = top + 38.0;
        let sw = dw - 2.0 * PAD;
        hits.search = (x0 + PAD, sy, sw, 28.0);
        let focused = self.focus == Focus::Search;
        g.rounded(x0 + PAD, sy, sw, 28.0, 6.0, pal.elev, 1.0);
        g.rounded_stroke(
            x0 + PAD,
            sy,
            sw,
            28.0,
            6.0,
            if focused { pal.accent } else { pal.border },
            1.0,
        );
        icon_search(g, x0 + PAD + 9.0, sy + 7.0, 13.0, pal.muted);
        let (text, col) = if self.search.is_empty() && !focused {
            ("Search parts...".to_string(), pal.muted)
        } else {
            (
                format!("{}{}", self.search, if focused { "▏" } else { "" }),
                pal.fg,
            )
        };
        let text = g.fit(&text, FS, sw - 40.0);
        g.text(x0 + PAD + 30.0, sy + 7.0, FS, col, &text, Align::Left);
        // brand pills, wrapping
        let mut px = x0 + PAD;
        let mut py = sy + 36.0;
        let mut pills: Vec<(String, Option<Brand>)> = vec![("All".into(), None)];
        pills.extend(Brand::ALL.iter().map(|b| (b.label().to_string(), Some(*b))));
        for (label, b) in pills {
            let w = g.text_width(&label, SMALL) + 16.0;
            if px + w > x0 + dw - PAD {
                px = x0 + PAD;
                py += 26.0;
            }
            let on_ = self.brand == b;
            let hover = inside((px, py, w, 21.0), self.mouse.0, self.mouse.1);
            g.rounded(
                px,
                py,
                w,
                21.0,
                10.5,
                if on_ {
                    pal.accent
                } else if hover {
                    pal.selection
                } else {
                    pal.elev
                },
                1.0,
            );
            g.text(
                px + w / 2.0,
                py + 4.5,
                SMALL,
                if on_ { on(pal.accent) } else { pal.fg },
                &label,
                Align::Center,
            );
            hits.pills.push((px, py, w, 21.0, b));
            px += w + 6.0;
        }
        g.pop_region();
        // the card grid, grouped by brand and scrolled
        let list_top = py + 30.0;
        let area = (x0, list_top, dw, top + ph - list_top - 4.0);
        hits.palette_area = area;
        if area.3 < 30.0 {
            return;
        }
        // only what straddles the list's edges is drawn through a clip mask:
        // a mask moves tiny-skia off its fast path
        let clip_if = |g: &mut Gfx, y0: f32, h: f32| {
            let partial = y0 < area.1 || y0 + h > area.1 + area.3;
            if partial {
                g.set_clip(Some(area));
            }
            partial
        };
        g.push_region(
            (x0 + PAD, area.1 - 200.0, dw - 2.0 * PAD, area.3 + 400.0),
            "palette cards",
        );
        let cols = 3usize;
        let gap = 8.0;
        let card_w = ((dw - 2.0 * PAD - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let parts: Vec<_> = self
            .lib
            .filtered(&self.search, self.brand)
            .into_iter()
            .cloned()
            .collect();
        let groups: Vec<Brand> = if self.brand == Some(Brand::Imported) {
            vec![Brand::Imported]
        } else {
            self.lib.brands()
        };
        let selected_id = match self.sel {
            Sel::Part(u) => self.project.part(u).map(|p| p.part.clone()),
            _ => None,
        };
        let card_bg = if pal.light {
            pal.elev
        } else {
            Rgb::hex(0x1B2230).mix(pal.panel, 0.25)
        };
        let mut y = list_top - self.palette_scroll;
        let visible = |y0: f32, h: f32| y0 + h > area.1 && y0 < area.1 + area.3;
        for b in groups {
            let items: Vec<_> = parts
                .iter()
                .filter(|p| {
                    if b == Brand::Imported {
                        crate::library::Library::is_imported(p)
                            && self.brand == Some(Brand::Imported)
                    } else {
                        p.brand == b
                    }
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            let collapsed = self.collapsed.contains(&b);
            if visible(y, 22.0) {
                let clipped = clip_if(g, y, 22.0);
                let arrow = if collapsed { "▸" } else { "▾" };
                g.text(x0 + PAD, y + 4.0, SMALL, pal.muted, arrow, Align::Left);
                let label = format!("{}  {}", b.label().to_uppercase(), items.len());
                let label = g.fit(&label, SMALL, dw - 2.0 * PAD - 18.0);
                g.text(
                    x0 + PAD + 16.0,
                    y + 4.0,
                    SMALL,
                    pal.muted,
                    &label,
                    Align::Left,
                );
                g.rect(
                    x0 + PAD,
                    y + 20.0,
                    dw - 2.0 * PAD,
                    1.0,
                    pal.border.mix(pal.panel, 0.4),
                );
                let vy = y.max(area.1);
                hits.brand_headers
                    .push((x0, vy, dw, (y + 22.0).min(area.1 + area.3) - vy, b));
                if clipped {
                    g.set_clip(None);
                }
            }
            y += 28.0;
            if collapsed {
                continue;
            }
            for (i, d) in items.iter().enumerate() {
                let cx = x0 + PAD + (i % cols) as f32 * (card_w + gap);
                let cy = y + (i / cols) as f32 * (CARD_H + gap);
                if !visible(cy, CARD_H) {
                    continue;
                }
                let hover = inside((cx, cy, card_w, CARD_H), self.mouse.0, self.mouse.1)
                    && inside(area, self.mouse.0, self.mouse.1);
                let sel = selected_id.as_deref() == Some(d.id.as_str());
                let clipped = clip_if(g, cy, CARD_H);
                g.rounded(cx, cy, card_w, CARD_H, 6.0, card_bg, 1.0);
                g.rounded_stroke(
                    cx,
                    cy,
                    card_w,
                    CARD_H,
                    6.0,
                    if hover || sel {
                        pal.accent
                    } else {
                        pal.border.mix(card_bg, 0.5)
                    },
                    if hover || sel { 1.5 } else { 1.0 },
                );
                let tw = 68.0f32.min(card_w - 12.0);
                thumbnail(
                    g,
                    d,
                    (cx + (card_w - tw) / 2.0, cy + 6.0, tw, 50.0),
                    &mut self.art,
                );
                let name = d
                    .title
                    .replace(" (4/5-Band Color Coded)", "")
                    .replace(" (Red/Green/Blue/Yellow/White)", "")
                    .replace(" (Ch1–Ch4)", "");
                let lines = g.wrap_text_to_px(&name, 10.5, card_w - 10.0);
                for (k, l) in lines.iter().take(2).enumerate() {
                    let l = if k == 1 && lines.len() > 2 {
                        g.fit(
                            &format!("{l} {}", lines[2..].join(" ")),
                            10.5,
                            card_w - 10.0,
                        )
                    } else {
                        l.clone()
                    };
                    g.text(
                        cx + card_w / 2.0,
                        cy + 61.0 + k as f32 * 13.0,
                        10.5,
                        pal.fg,
                        &l,
                        Align::Center,
                    );
                }
                let vy = cy.max(area.1);
                hits.palette_items.push((
                    cx,
                    vy,
                    card_w,
                    (cy + CARD_H).min(area.1 + area.3) - vy,
                    d.id.clone(),
                ));
                if clipped {
                    g.set_clip(None);
                }
            }
            y += items.len().div_ceil(cols) as f32 * (CARD_H + gap) + 6.0;
        }
        g.pop_region();
        let content = y + self.palette_scroll - list_top;
        self.palette_scroll = self.palette_scroll.min((content - area.3).max(0.0));
    }

    fn inspector(&mut self, g: &mut Gfx, hits: &mut Hits, r: (f32, f32, f32, f32)) {
        let pal = self.pal;
        let (x0, top, dw, h) = r;
        g.push_region(
            (x0 + INSPECTOR_PAD, top, dw - 2.0 * INSPECTOR_PAD, h),
            "inspector",
        );
        let head = g.fit("INSPECTOR / PROPERTIES", SMALL, dw - 2.0 * INSPECTOR_PAD);
        g.text(
            x0 + INSPECTOR_PAD,
            top + 8.0,
            SMALL,
            pal.accent2,
            &head,
            Align::Left,
        );
        g.pop_region();
        let body = (
            x0 + INSPECTOR_PAD,
            top + 30.0,
            dw - 2.0 * INSPECTOR_PAD,
            h - 36.0,
        );
        hits.inspector_area = (x0, body.1, dw, body.3);
        if body.3 < 20.0 {
            return;
        }
        g.push_region(body, "inspector");
        let rows = self.inspector_rows(g, body.2);
        // rows scroll; only whole rows are drawn
        let total: f32 = rows.iter().map(|r| r.height()).sum();
        self.inspector_scroll = self
            .inspector_scroll
            .min((total - body.3).max(0.0))
            .max(0.0);
        let mut y = body.1 - self.inspector_scroll;
        let label_w = (body.2 * 0.38).round();
        for row in rows {
            let rh = row.height();
            if y >= body.1 - 0.5 && y + rh <= body.1 + body.3 + 0.5 {
                self.draw_row(g, hits, &row, (body.0, y, body.2, rh), label_w);
            }
            y += rh;
        }
        if total > body.3 {
            let frac = body.3 / total;
            let ty = body.1 + self.inspector_scroll / total * body.3;
            g.rounded(x0 + dw - 5.0, ty, 3.0, body.3 * frac, 1.5, pal.border, 1.0);
        }
        g.pop_region();
    }

    fn status_bar(&mut self, g: &mut Gfx, hits: &mut Hits) {
        let pal = self.pal;
        let (w, y) = (self.size.0, self.size.1 - STATUS_H);
        g.rect(0.0, y, w, STATUS_H, pal.elev.mix(pal.panel, 0.5));
        g.rect(0.0, y, w, 1.0, pal.border);
        g.push_region((0.0, y, w, STATUS_H), "status bar");
        // right: theme picker, then the performance pill, 12 px from the edge
        let theme = format!("● {} ▾", self.theme_name());
        let tw = g.text_width(&theme, SMALL) + 20.0;
        let tx = w - PAD - tw;
        let ph = STATUS_H - 8.0;
        g.rounded(tx, y + 4.0, tw, ph, ph / 2.0, pal.selection, 1.0);
        g.text(tx + 10.0, y + 7.5, SMALL, pal.fg, &theme, Align::Left);
        let dot = g.text_width("●", SMALL) / 2.0;
        g.circle(tx + 10.0 + dot, y + 13.0, 3.5, pal.accent, 1.0);
        hits.buttons.push((tx, y, tw, STATUS_H, Action::Themes));
        let perf = self.settings.performance.pill();
        let pw = g.text_width(perf, SMALL) + 20.0;
        let px = tx - 6.0 - pw;
        g.rounded(px, y + 4.0, pw, ph, ph / 2.0, pal.panel, 1.0);
        g.rounded_stroke(px, y + 4.0, pw, ph, ph / 2.0, pal.border, 1.0);
        g.text(
            px + pw / 2.0,
            y + 7.5,
            SMALL,
            pal.muted,
            perf,
            Align::Center,
        );
        let next = match self.settings.performance {
            Performance::High => Performance::Legacy,
            Performance::Legacy => Performance::High,
        };
        hits.buttons.push((px, y, pw, STATUS_H, Action::Perf(next)));
        // left: version | simulation | link | CPU | RAM
        let v = &self.view;
        let sim = if v.building {
            "Simulation: Compiling…".to_string()
        } else if v.running {
            let speed = speed_text(v.speed);
            if self.fps > 0.5 {
                format!("Simulation: Running {speed}x ({:.0} FPS)", self.fps)
            } else {
                format!("Simulation: Running {speed}x")
            }
        } else if self.project.parts.is_empty() {
            "Simulation: Idle (0% sim CPU)".to_string()
        } else {
            "Simulation: Paused (0% sim CPU)".to_string()
        };
        let link = match &self.link {
            Some(l) if l.clients() > 0 => "Linked to lowlvl-cli".to_string(),
            Some(_) => "Waiting for lowlvl-cli".to_string(),
            None => "lowlvl-cli link off".to_string(),
        };
        let mut segs = vec![
            format!("lowlvl-sim v{}", env!("CARGO_PKG_VERSION")),
            sim,
            link,
        ];
        if self.telemetry.ram > 0 {
            // paused, the window is not redrawn, so a figure would go stale
            segs.push(if v.running {
                format!("CPU: {:.1}%", self.telemetry.cpu)
            } else {
                String::new()
            });
            segs.push(format!(
                "RAM: {:.1} MB",
                self.telemetry.ram as f64 / 1048576.0
            ));
        }
        let room = px - PAD - 12.0;
        // middle items give way first: the link, then CPU and RAM
        let mut drop_order = vec![2usize, 3, 4];
        loop {
            let line = segs
                .iter()
                .filter(|s| !s.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join("  |  ");
            if g.text_width(&line, SMALL) <= room || drop_order.is_empty() {
                let line = g.fit(&line, SMALL, room);
                let col = if v.running { pal.fg } else { pal.muted };
                g.text(PAD, y + 7.5, SMALL, col, &line, Align::Left);
                break;
            }
            let i = drop_order.remove(0);
            if let Some(s) = segs.get_mut(i) {
                s.clear();
            }
        }
        g.pop_region();
    }

    fn popups(&mut self, g: &mut Gfx, hits: &mut Hits) {
        let pal = self.pal;
        if let Some(d) = self.dropdown {
            let item = |label: String, on: bool, action: Action| MenuItem {
                label,
                keys: "",
                action,
                checked: Some(on),
            };
            let items: Vec<MenuItem> = match d {
                Dropdown::Zoom => {
                    let z = self.zoom_pct();
                    let mut v: Vec<MenuItem> = ZOOM_STEPS
                        .iter()
                        .map(|p| item(format!("{p}%"), z == *p, Action::Zoom(*p)))
                        .collect();
                    v.push(item("Fit Canvas".into(), false, Action::ResetZoom));
                    v
                }
                Dropdown::Timebase => {
                    let now = self.scope.window;
                    let mut v: Vec<MenuItem> = TIMEBASES
                        .iter()
                        .enumerate()
                        .map(|(i, ms)| {
                            let on =
                                now.is_some_and(|w| (w as f32 * 100.0 / ms - 1.0).abs() < 0.01);
                            let label = if *ms < 1.0 {
                                format!("{:.0} µs/div", ms * 1000.0)
                            } else {
                                format!("{ms:.0} ms/div")
                            };
                            item(label, on, Action::Timebase(i as u8))
                        })
                        .collect();
                    v.push(item(
                        "Auto-fit the signal".into(),
                        now.is_none(),
                        Action::Timebase(u8::MAX),
                    ));
                    v
                }
                Dropdown::Trigger => {
                    let s = &self.scope;
                    let t = &s.trigger;
                    let set = |t| Action::Trigger(t);
                    let mut v: Vec<MenuItem> = (0..4u8)
                        .map(|c| {
                            item(
                                format!("Channel CH{}", c + 1),
                                t.channel == usize::from(c),
                                set(TriggerSet::Channel(c)),
                            )
                        })
                        .collect();
                    for (label, slope) in
                        [("Rising ↗", Slope::Rising), ("Falling ↘", Slope::Falling)]
                    {
                        v.push(item(
                            label.into(),
                            t.slope == slope,
                            set(TriggerSet::Slope(slope)),
                        ));
                    }
                    for (label, sweep) in [
                        ("Auto", Sweep::Auto),
                        ("Single-Shot", Sweep::Single),
                        ("Free-Run", Sweep::Free),
                    ] {
                        v.push(item(
                            label.into(),
                            s.sweep == sweep,
                            set(TriggerSet::Sweep(sweep)),
                        ));
                    }
                    for (label, mv) in [
                        ("Level 50 % of the signal", 0u16),
                        ("Level 0.8 V", 800),
                        ("Level 1.65 V", 1650),
                        ("Level 2.5 V", 2500),
                    ] {
                        let on = t.level.map_or(0, |v| (v * 1000.0).round() as u16) == mv;
                        v.push(item(label.into(), on, set(TriggerSet::Level(mv))));
                    }
                    v
                }
                Dropdown::Speed => SPEEDS
                    .iter()
                    .map(|s| {
                        item(
                            format!("{}× real time", speed_text(f32::from(*s) / 100.0)),
                            (self.view.speed * 100.0).round() as u8 == *s,
                            Action::Speed(*s),
                        )
                    })
                    .collect(),
                Dropdown::Grid => {
                    let s = &self.settings;
                    vec![
                        item("0.1\" Snap".into(), s.snap && !s.fine, Action::GridMode(0)),
                        item("0.05\" Fine".into(), s.snap && s.fine, Action::GridMode(1)),
                        item("Free / Off".into(), !s.snap, Action::GridMode(2)),
                    ]
                }
            };
            let (x, y) = hits.dropdown_at;
            self.dropdown_list(g, hits, x, y, &items);
        }
        if self.theme_picker {
            let missing = self.theme_missing.iter().map(|n| (n.clone(), false));
            let names: Vec<(String, bool)> = self
                .theme_list
                .iter()
                .map(|n| (n.clone(), true))
                .chain(missing)
                .collect();
            let w = 330.0f32.min(self.size.0 - 20.0);
            let h = (names.len() as f32 * 24.0 + 40.0).min(self.size.1 - STATUS_H - 20.0);
            let x = self.size.0 - w - 10.0;
            let y = self.size.1 - STATUS_H - h - 6.0;
            g.rounded(x + 3.0, y + 4.0, w, h, 8.0, Rgb(0, 0, 0), 0.3);
            g.rounded(x, y, w, h, 8.0, pal.elev, 1.0);
            g.rounded_stroke(x, y, w, h, 8.0, pal.border, 1.0);
            g.push_region((x, y, w, h), "theme picker");
            g.text(
                x + 12.0,
                y + 10.0,
                SMALL,
                pal.accent2,
                "THEME (hover to preview)",
                Align::Left,
            );
            // more themes than fit: the wheel scrolls the list
            let shown = ((h - 32.0) / 24.0) as usize;
            self.theme_scroll = self
                .theme_scroll
                .min(names.len().saturating_sub(shown) as f32);
            let first = self.theme_scroll as usize;
            for (i, (n, installed)) in names.iter().skip(first).enumerate() {
                let ry = y + 32.0 + i as f32 * 24.0;
                if ry + 24.0 > y + h {
                    break;
                }
                if inside((x, ry, w, 24.0), self.mouse.0, self.mouse.1) {
                    g.rounded(x + 4.0, ry, w - 8.0, 24.0, 4.0, pal.selection, 1.0);
                }
                hits.themes.push((x, ry, w, 24.0, n.clone()));
                if !installed {
                    let tag = "(not installed)";
                    let tw = g.text_width(tag, SMALL);
                    let ink = pal.muted.readable_on(pal.elev);
                    g.text(x + w - 12.0, ry + 6.0, SMALL, ink, tag, Align::Right);
                    let label = g.fit(n, FS, w - 90.0 - tw);
                    g.text(x + 66.0, ry + 5.0, FS, ink, &label, Align::Left);
                    continue;
                }
                let p = crate::theme::Palette::named(n, &self.themes);
                for (k, c) in [p.canvas, p.accent, p.accent2, p.ok].iter().enumerate() {
                    g.circle(x + 18.0 + k as f32 * 11.0, ry + 12.0, 5.0, *c, 1.0);
                }
                let mark = if n == self.theme_name() { "✓ " } else { "" };
                let label = g.fit(&format!("{mark}{n}"), FS, w - 80.0);
                g.text(x + 66.0, ry + 5.0, FS, pal.fg, &label, Align::Left);
            }
            g.pop_region();
        }
        if self.shortcuts {
            let lines = [
                (
                    "Wire",
                    "click a pin, click empty space for bends, click a pin",
                ),
                ("Pan / zoom", "middle-drag or Space+drag · wheel or pinch"),
                ("Rotate / flip", "R / F"),
                ("Resize a part", "drag a corner of the selection · + / -"),
                ("Move without its parts", "Shift+drag a breadboard"),
                ("Examples", "E"),
                ("Duplicate", "Ctrl+D"),
                ("Undo / redo", "Ctrl+Z / Ctrl+Shift+Z"),
                ("Delete", "Del, Backspace or right-click a wire"),
                ("Run / pause", "F5 or Ctrl+R · step: F6"),
                ("Tabs", "1–5 or Tab"),
                ("Themes / legacy mode", "T / L"),
                ("Search parts", "/"),
                ("Note", "N · double-click a note to edit it"),
                ("Probe", "P, then click a pin or wire"),
                ("Zoom to fit", "Ctrl+0"),
                ("Hide the right dock", "Ctrl+B"),
                ("Focus Canvas", "F11 or Ctrl+Shift+B · Esc leaves"),
            ];
            let w = 600.0f32.min(self.size.0 - 40.0);
            let h = lines.len() as f32 * 22.0 + 52.0;
            let (x, y) = ((self.size.0 - w) / 2.0, (self.size.1 - h) / 2.0);
            g.rounded(x, y, w, h, 10.0, pal.elev, 0.98);
            g.rounded_stroke(x, y, w, h, 10.0, pal.border, 1.0);
            g.push_region((x, y, w, h), "shortcuts");
            g.text(
                x + 16.0,
                y + 14.0,
                FS + 1.0,
                pal.accent,
                "Keyboard shortcuts",
                Align::Left,
            );
            for (i, (k, v)) in lines.iter().enumerate() {
                let ry = y + 44.0 + i as f32 * 22.0;
                let k = g.fit(k, FS, 170.0);
                g.text(x + 16.0, ry, FS, pal.accent2, &k, Align::Left);
                let v = g.fit(&crate::ui::os_keys(v), FS, w - 210.0);
                g.text(x + 196.0, ry, FS, pal.fg, &v, Align::Left);
            }
            g.pop_region();
        }
        if self.examples {
            self.examples_browser(g, hits);
        }
        if self.confirm.is_some() {
            let (w, h) = (420.0f32.min(self.size.0 - 40.0), 132.0);
            let (x, y) = ((self.size.0 - w) / 2.0, (self.size.1 - h) / 2.0);
            g.rounded(0.0, 0.0, self.size.0, self.size.1, 0.0, Rgb(0, 0, 0), 0.45);
            g.rounded(x, y, w, h, 10.0, pal.elev, 1.0);
            g.rounded_stroke(x, y, w, h, 10.0, pal.border, 1.0);
            g.push_region((x, y, w, h), "unsaved changes");
            let name = self
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "this circuit".into());
            let title = g.fit(&format!("Save your changes to {name}?"), FS + 1.0, w - 36.0);
            g.text(x + 18.0, y + 18.0, FS + 1.0, pal.fg, &title, Align::Left);
            g.text(
                x + 18.0,
                y + 44.0,
                SMALL,
                pal.muted,
                "Otherwise they are lost.",
                Align::Left,
            );
            let mut right = x + w - 18.0;
            // only these buttons work while the question is open
            hits.buttons.clear();
            for (label, action, c) in [
                ("Save", Action::ConfirmSave, pal.accent),
                ("Cancel", Action::ConfirmCancel, pal.border),
                ("Don't Save", Action::ConfirmDiscard, pal.error),
            ] {
                let bw = g.text_width(label, FS) + 28.0;
                let r = (right - bw, y + h - 44.0, bw, 28.0);
                let hover = inside(r, self.mouse.0, self.mouse.1);
                let fill = if hover { pal.selection } else { pal.panel };
                g.rounded(r.0, r.1, r.2, r.3, 6.0, fill, 1.0);
                g.rounded_stroke(r.0, r.1, r.2, r.3, 6.0, c, 1.0);
                g.text(r.0 + bw / 2.0, r.1 + 7.0, FS, pal.fg, label, Align::Center);
                hits.buttons.push((r.0, r.1, r.2, r.3, action));
                right -= bw + 10.0;
            }
            g.pop_region();
        }
        if let Drag::Palette { part } = &self.drag
            && let Some(d) = self.def(part).cloned()
        {
            let (mx, my) = self.mouse;
            g.rounded(mx - 36.0, my - 30.0, 72.0, 60.0, 8.0, pal.elev, 0.85);
            thumbnail(g, &d, (mx - 32.0, my - 26.0, 64.0, 52.0), &mut self.art);
        }
        if let Some((text, _, err)) = self.toast.clone() {
            let c = self.canvas_rect();
            // measured and wrapped, so that it never leaves the canvas
            let lines = g.wrap_text_to_px(&text, FS, (c.2 - 48.0).clamp(60.0, 560.0));
            let widest = lines
                .iter()
                .map(|l| g.text_width(l, FS))
                .fold(0.0, f32::max);
            let w = widest + 28.0;
            let h = lines.len() as f32 * 17.0 + 13.0;
            let x = (c.0 + (c.2 - w) / 2.0).max(c.0 + 4.0);
            let y = c.1 + c.3 - 16.0 - h;
            g.rounded(
                x,
                y,
                w,
                h,
                8.0,
                if err { pal.error } else { pal.elev },
                0.97,
            );
            g.rounded_stroke(x, y, w, h, 8.0, pal.border, 1.0);
            g.push_region((x, y, w, h), "toast");
            let fg = if err { Rgb(255, 255, 255) } else { pal.fg };
            for (i, l) in lines.iter().enumerate() {
                g.text(x + 14.0, y + 7.0 + i as f32 * 17.0, FS, fg, l, Align::Left);
            }
            g.pop_region();
        }
    }

    /// What an empty canvas offers; clicks beside it reach the canvas.
    pub fn quick_start_card(&self, g: &mut Gfx, hits: &mut Hits, c: (f32, f32, f32, f32)) {
        let pal = self.pal;
        let (w, h) = (380.0f32.min(c.2 - 20.0), 216.0);
        let (x, y) = (c.0 + (c.2 - w) / 2.0, c.1 + (c.3 - h) / 2.0);
        g.rounded(x, y, w, h, 12.0, pal.panel, 0.9);
        g.rounded_stroke(x, y, w, h, 12.0, pal.border, 1.0);
        g.push_region((x, y, w, h), "quick start");
        g.text(
            x + w / 2.0,
            y + 16.0,
            FS + 3.0,
            pal.fg,
            "Start a circuit",
            Align::Center,
        );
        let hint = g.fit("or drag a part from the palette", SMALL, w - 20.0);
        g.text(
            x + w / 2.0,
            y + 38.0,
            SMALL,
            pal.muted,
            &hint,
            Align::Center,
        );
        let plus: Icon = |g, x, y, s, c| {
            g.rect(x, y + s * 0.42, s, s * 0.16, c);
            g.rect(x + s * 0.42, y, s * 0.16, s, c);
        };
        let folder: Icon = |g, x, y, s, c| {
            g.rounded(x, y + s * 0.08, s * 0.5, s * 0.4, 1.0, c, 1.0);
            g.rounded(x, y + s * 0.24, s * 1.15, s * 0.7, 1.5, c, 1.0);
        };
        let rows: [(&str, Icon, Action); 3] = [
            ("Start Blank Canvas", plus, Action::Blank),
            ("Open Example Circuit…", folder, Action::Examples),
            ("Open Saved Circuit (.lsim)", folder, Action::Open),
        ];
        for (i, (label, icon, action)) in rows.into_iter().enumerate() {
            let r = (x + 20.0, y + 64.0 + i as f32 * 46.0, w - 40.0, 38.0);
            let hover = inside(r, self.mouse.0, self.mouse.1);
            let fill = if hover { pal.selection } else { pal.elev };
            g.rounded(r.0, r.1, r.2, r.3, 8.0, fill, 1.0);
            let edge = if hover { pal.accent } else { pal.border };
            g.rounded_stroke(r.0, r.1, r.2, r.3, 8.0, edge, 1.0);
            icon(g, r.0 + 14.0, r.1 + 12.5, 13.0, pal.accent);
            let label = g.fit(label, FS, r.2 - 56.0);
            g.text(r.0 + 42.0, r.1 + 11.5, FS, pal.fg, &label, Align::Left);
            hits.buttons.push((r.0, r.1, r.2, r.3, action));
        }
        g.pop_region();
    }

    /// The examples browser.
    fn examples_browser(&self, g: &mut Gfx, hits: &mut Hits) {
        let pal = self.pal;
        let n = templates::EXAMPLES.len() as f32;
        let row = ((self.size.1 - 90.0) / n).clamp(30.0, 46.0);
        let (w, h) = (620.0f32.min(self.size.0 - 40.0), row * n + 62.0);
        let (x, y) = ((self.size.0 - w) / 2.0, ((self.size.1 - h) / 2.0).max(4.0));
        g.rounded(0.0, 0.0, self.size.0, self.size.1, 0.0, Rgb(0, 0, 0), 0.45);
        g.rounded(x, y, w, h, 10.0, pal.elev, 1.0);
        g.rounded_stroke(x, y, w, h, 10.0, pal.border, 1.0);
        g.push_region((x, y, w, h), "examples");
        g.text(
            x + 18.0,
            y + 15.0,
            FS + 2.0,
            pal.accent,
            "Example circuits",
            Align::Left,
        );
        let close = (x + w - 36.0, y + 9.0, 26.0, 26.0);
        if inside(close, self.mouse.0, self.mouse.1) {
            g.rounded(close.0, close.1, close.2, close.3, 5.0, pal.selection, 1.0);
        }
        g.text(
            x + w - 23.0,
            y + 14.0,
            FS + 2.0,
            pal.muted,
            "×",
            Align::Center,
        );
        hits.modal_area = (x, y, w, h);
        hits.modal
            .push((close.0, close.1, close.2, close.3, Action::Examples));
        for (i, e) in templates::EXAMPLES.iter().enumerate() {
            let r = (x + 10.0, y + 46.0 + i as f32 * row, w - 20.0, row - 2.0);
            if inside(r, self.mouse.0, self.mouse.1) {
                g.rounded(r.0, r.1, r.2, r.3, 6.0, pal.selection, 1.0);
            }
            let ready = e.program != templates::Program::None;
            let c = if ready { pal.ok } else { pal.border };
            g.circle(r.0 + 13.0, r.1 + r.3 / 2.0, 4.0, c, 1.0);
            let two = row >= 40.0;
            let top = if two { 5.0 } else { r.3 / 2.0 - 8.0 };
            let title = g.fit(e.title, FS, r.2 - 40.0);
            g.text(r.0 + 28.0, r.1 + top, FS, pal.fg, &title, Align::Left);
            if two {
                let about = g.fit(e.about, SMALL, r.2 - 40.0);
                g.text(
                    r.0 + 28.0,
                    r.1 + 23.0,
                    SMALL,
                    pal.muted,
                    &about,
                    Align::Left,
                );
            }
            hits.modal.push((r.0, r.1, r.2, r.3, Action::Template(i)));
        }
        g.pop_region();
    }

    /// The oscilloscope / logic overlay in the canvas' corner.
    pub fn scope_overlay(&mut self, g: &mut Gfx, hits: &mut Hits) {
        // an instrument screen: dark, with light text, in every theme
        let (accent, muted, border) = (CHANNEL[0], Rgb::hex(0x94A3B8), Rgb::hex(0x334155));
        let r = self.scope_rect();
        let (x, y, w, h) = r;
        let bg = if self.pal.light {
            Rgb::hex(0x161B26)
        } else {
            Rgb::hex(0x0A0E15).mix(self.pal.canvas, 0.25)
        };
        g.rounded(x + 2.0, y + 4.0, w, h, 8.0, Rgb(0, 0, 0), 0.35);
        g.rounded(x, y, w, h, 8.0, bg, 0.96);
        g.rounded_stroke(x, y, w, h, 8.0, border, 1.0);
        hits.scope_body = r;
        hits.scope_header = (x, y, w - 30.0, 24.0);
        g.push_region((x + 8.0, y, w - 16.0, h), "scope overlay");
        g.text(
            x + 10.0,
            y + 6.0,
            SMALL,
            accent,
            "OSCILLOSCOPE / LOGIC",
            Align::Left,
        );
        let arrow = if self.scope_collapsed { "▸" } else { "▾" };
        g.text(x + w - 18.0, y + 5.0, FS, muted, arrow, Align::Center);
        hits.buttons
            .push((x + w - 30.0, y, 30.0, 24.0, Action::ScopeCollapse));
        if self.scope_collapsed {
            g.pop_region();
            hits.scope_grip = (0.0, 0.0, 0.0, 0.0);
            return;
        }
        let below = self.scope_controls(g, hits, (x + 8.0, y + 26.0, w - 16.0), SMALL - 0.5);
        let (px, py) = (x + 8.0, below + 6.0);
        let (pw, ph) = (w - 16.0, (y + h - 8.0 - py).max(12.0));
        self.scope_plot(g, (px, py, pw, ph), bg, (10, 3));
        let active = self.active_channels();
        if active.is_empty() {
            let probed = self.project.parts.iter().any(|p| p.part == "scope-probe");
            let lines = g.wrap_text_to_px(
                if probed {
                    "Press Run (F5) to see the probed signals."
                } else {
                    "Turn on Probe (control bar) and click a pin or wire to attach Ch1–Ch4."
                },
                SMALL,
                pw - 16.0,
            );
            for (i, l) in lines.iter().take(3).enumerate() {
                g.text(
                    px + 8.0,
                    py + 10.0 + i as f32 * 15.0,
                    SMALL,
                    muted,
                    l,
                    Align::Left,
                );
            }
        }
        for (i, &ch) in active.iter().enumerate() {
            let ly = py + 9.0 + i as f32 * 15.0;
            if ly + SMALL > py + ph {
                break;
            }
            let label = self.channel_label(ch);
            let label = g.fit(&label, SMALL - 0.5, pw - 38.0);
            let lw = g.text_width(&label, SMALL - 0.5);
            // beside the pills of the lanes
            let lx = px + crate::views::PILL_W + 3.0;
            g.rounded(lx, ly - 1.0, lw + 8.0, 14.0, 3.0, bg, 1.0);
            g.text(lx + 4.0, ly, SMALL - 0.5, CHANNEL[ch], &label, Align::Left);
        }
        g.pop_region();
        // resize grip
        let (gx, gy) = (x + w - 12.0, y + h - 12.0);
        for k in 0..3 {
            let o = k as f32 * 3.5;
            g.line(gx + o, gy + 9.0, gx + 9.0, gy + o, muted, 1.0);
        }
        hits.scope_grip = (x + w - 16.0, y + h - 16.0, 16.0, 16.0);
    }
}

/// One line of the inspector.
pub enum Row {
    Title(Vec<String>),
    Field {
        label: String,
        value: String,
        key: Option<String>,
    },
    Swatches,
    Buttons(Vec<(&'static str, Action, bool)>),
    Text(String),
    Gap,
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Row::Title(l) => l.len() as f32 * 18.0 + 8.0,
            Row::Field { .. } => ROW_H + 3.0,
            Row::Swatches => 30.0,
            Row::Buttons(_) => 34.0,
            Row::Text(_) => 17.0,
            Row::Gap => 8.0,
        }
    }
}

impl App {
    /// The inspector's content for the current selection, wrapped to `w`.
    fn inspector_rows(&self, g: &mut Gfx, w: f32) -> Vec<Row> {
        // wrapped lines keep a little right padding
        let w = w - 2.0;
        let field = |label: &str, value: String, key: Option<&str>| Row::Field {
            label: label.into(),
            value,
            key: key.map(String::from),
        };
        let help = |g: &mut Gfx, text: &str| -> Vec<Row> {
            g.wrap_text_to_px(text, SMALL, w)
                .into_iter()
                .map(Row::Text)
                .collect()
        };
        let mut rows = Vec::new();
        match &self.sel {
            Sel::Part(u) => {
                let (Some(p), Some(d)) = (
                    self.project.part(*u),
                    self.project.part(*u).and_then(|p| self.def(&p.part)),
                ) else {
                    return rows;
                };
                let title = format!(
                    "{} ({})",
                    d.title.split(" (").next().unwrap_or(&d.title),
                    d.brand.label()
                );
                rows.push(Row::Title(g.wrap_text_to_px(&title, FS + 0.5, w)));
                rows.push(field("Brand", d.brand.label().into(), None));
                rows.push(field("Type", kind_name(d.kind).into(), None));
                rows.push(field("X", format!("{:.1}", p.x), Some("x")));
                rows.push(field("Y", format!("{:.1}", p.y), Some("y")));
                rows.push(field(
                    "Rotation",
                    format!("{}°", p.rot as u32 * 90),
                    Some("rot"),
                ));
                if d.kind != Kind::Breadboard {
                    rows.push(field(
                        "Size %",
                        format!("{:.0}", p.scale * 100.0),
                        Some("scale"),
                    ));
                }
                rows.push(field(
                    "Locked",
                    if p.locked { "yes" } else { "no" }.into(),
                    Some("locked"),
                ));
                let val = |k: &str| prop(p, d, k).unwrap_or("").to_string();
                let props: Vec<(&str, &str, String)> = match d.kind {
                    Kind::Resistor => {
                        let ohms = color::parse_ohms(&val("ohms")).unwrap_or(220.0);
                        let bands = color::bands(ohms, val("bands") == "5")
                            .map(|b| b.iter().map(|c| c.name()).collect::<Vec<_>>().join("-"))
                            .unwrap_or_default();
                        vec![
                            ("Resistance", "ohms", color::format_ohms(ohms)),
                            ("Bands", "bands", format!("{} ({bands})", val("bands"))),
                            ("Wattage (W)", "watts", val("watts")),
                        ]
                    }
                    Kind::Led => vec![
                        ("Color", "color", val("color")),
                        (
                            "Forward V",
                            "vf",
                            format!("{:.1}", lowlvl_sim_core::sim::led_vf(p, d)),
                        ),
                    ],
                    Kind::RgbLed => vec![("Common", "common", val("common"))],
                    Kind::Servo => vec![
                        ("Min pulse µs", "min_us", val("min_us")),
                        ("Max pulse µs", "max_us", val("max_us")),
                    ],
                    Kind::Probe => vec![("Channel", "channel", format!("CH{}", val("channel")))],
                    Kind::Pot => vec![
                        ("Resistance Ω", "ohms", val("ohms")),
                        ("Position", "position", val("position")),
                    ],
                    Kind::Switch => vec![("Position", "position", val("position"))],
                    Kind::Capacitor => vec![("Capacitance F", "farads", val("farads"))],
                    Kind::Supply => vec![("Voltage V", "volts", val("volts"))],
                    Kind::Ldr => vec![("Light (lux)", "lux", val("lux"))],
                    Kind::Ultrasonic | Kind::QwiicUltrasonic => {
                        vec![("Distance cm", "distance_cm", val("distance_cm"))]
                    }
                    Kind::NeoPixel => vec![("LED count", "count", val("count"))],
                    Kind::DcMotor => vec![("RPM per volt", "rpm_per_volt", val("rpm_per_volt"))],
                    Kind::Bme280 => vec![
                        ("Temperature °C", "temp_c", val("temp_c")),
                        ("Humidity %", "humidity", val("humidity")),
                        ("Pressure hPa", "pressure_hpa", val("pressure_hpa")),
                    ],
                    Kind::Imu => vec![
                        ("Accel X g", "ax", val("ax")),
                        ("Accel Y g", "ay", val("ay")),
                        ("Accel Z g", "az", val("az")),
                    ],
                    Kind::MotorDriver => vec![("Chip", "chip", val("chip"))],
                    _ => Vec::new(),
                };
                for (label, key, v) in props {
                    rows.push(field(label, v, Some(key)));
                }
                if let Some(m) = &d.mcu {
                    let active = self.view.board_uid == Some(*u);
                    rows.push(field(
                        "Firmware",
                        format!(
                            "{} · {}",
                            m.engine,
                            if active { self.view.engine } else { "—" }
                        ),
                        None,
                    ));
                    rows.push(field(
                        "CLI link",
                        if active {
                            "● simulated board"
                        } else {
                            "use this board"
                        }
                        .into(),
                        Some("active"),
                    ));
                }
                if let Some(st) = self.view.states.get(u)
                    && st.amps.abs() > 1e-6
                {
                    rows.push(field(
                        "Current",
                        format!("{:.2} mA", st.amps * 1000.0),
                        None,
                    ));
                }
                rows.push(Row::Gap);
                rows.push(Row::Buttons(vec![
                    ("Rotate 90°", Action::Rotate, false),
                    ("Flip", Action::Flip, false),
                    ("Delete", Action::Delete, true),
                ]));
            }
            Sel::Wire(u) => {
                let Some(wire) = self.project.wires.iter().find(|x| x.uid == *u) else {
                    return rows;
                };
                rows.push(Row::Title(vec!["Wire".into()]));
                rows.push(field("Color", wire.color.name().into(), None));
                rows.push(Row::Swatches);
                rows.push(field("Bends", format!("{}", wire.bends.len()), None));
                if let Some(net) = self.netlist.net_of.get(&wire.a).copied() {
                    let v = self.view.net_volts.get(net).copied().unwrap_or(0.0);
                    rows.push(field("Net", self.net_name(net), None));
                    rows.push(field("Voltage", format!("{v:.2} V"), None));
                }
                rows.push(Row::Gap);
                rows.extend(help(
                    g,
                    "Drag a corner handle to move it; click the wire to add a bend.",
                ));
                rows.push(Row::Gap);
                rows.push(Row::Buttons(vec![("Delete", Action::Delete, true)]));
            }
            Sel::Note(_) => {
                rows.push(Row::Title(vec!["Note".into()]));
                rows.extend(help(
                    g,
                    "Double-click the note to edit it. Enter saves, Shift+Enter adds a line, Esc cancels. Drag it to move it.",
                ));
                rows.push(Row::Gap);
                rows.push(Row::Buttons(vec![("Delete", Action::Delete, true)]));
            }
            Sel::None => {
                rows.extend(help(
                    g,
                    "Nothing selected.\n\nDrag a part from the palette onto the breadboard, or click a card to drop it in the middle of the view. Drag a corner of a selected part to resize it. Click a pin to start a wire, click empty space to add a corner, and click another pin to finish.\n\nRun the simulation with F5, then press buttons and turn knobs. Turn on Probe and click a pin or wire to watch it on the scope.\n\nWheel zooms, middle-drag or Space-drag pans. R rotates, F flips, Del deletes, N adds a note.",
                ));
            }
        }
        rows
    }

    fn draw_row(
        &self,
        g: &mut Gfx,
        hits: &mut Hits,
        row: &Row,
        r: (f32, f32, f32, f32),
        label_w: f32,
    ) {
        let pal = self.pal;
        let (x, y, w, _) = r;
        match row {
            Row::Title(lines) => {
                for (i, l) in lines.iter().enumerate() {
                    g.text(x, y + i as f32 * 18.0, FS + 0.5, pal.fg, l, Align::Left);
                }
            }
            Row::Field { label, value, key } => {
                let l = g.fit(label, SMALL, label_w - 8.0);
                g.text(x, y + 5.0, SMALL, pal.muted, &l, Align::Left);
                let (vx, vw) = (x + label_w, w - label_w);
                let editing = key
                    .as_ref()
                    .is_some_and(|k| self.focus == Focus::Field(k.clone()));
                if key.is_some() {
                    let hover = inside((vx, y, vw, ROW_H), self.mouse.0, self.mouse.1);
                    g.rounded(
                        vx,
                        y,
                        vw,
                        ROW_H,
                        4.0,
                        if hover { pal.selection } else { pal.elev },
                        1.0,
                    );
                    g.rounded_stroke(
                        vx,
                        y,
                        vw,
                        ROW_H,
                        4.0,
                        if editing { pal.accent } else { pal.border },
                        1.0,
                    );
                }
                let shown = if editing {
                    format!("{}▏", self.edit)
                } else {
                    value.clone()
                };
                let t = g.fit(&shown, SMALL, vw - 14.0);
                g.text(vx + 7.0, y + 5.0, SMALL, pal.fg, &t, Align::Left);
                if let Some(k) = key {
                    hits.fields.push((vx, y, vw, ROW_H, k.clone()));
                }
            }
            Row::Swatches => {
                let Sel::Wire(u) = self.sel else { return };
                let current = self
                    .project
                    .wires
                    .iter()
                    .find(|x| x.uid == u)
                    .map(|x| x.color);
                let n = WireColor::ALL.len() as f32;
                let sw = ((w - (n - 1.0) * 4.0) / n).min(26.0);
                for (i, c) in WireColor::ALL.iter().enumerate() {
                    let sx = x + i as f32 * (sw + 4.0);
                    g.rounded(sx, y + 4.0, sw, 20.0, 4.0, Rgb::hex(c.rgb()), 1.0);
                    if Some(*c) == current {
                        g.rounded_stroke(sx - 2.0, y + 2.0, sw + 4.0, 24.0, 5.0, pal.accent, 2.0);
                    }
                    hits.swatches.push((sx, y + 4.0, sw, 20.0, *c));
                }
            }
            Row::Buttons(buttons) => {
                let mut bx = x;
                for (label, action, danger) in buttons {
                    let bw = g.text_width(label, SMALL) + 20.0;
                    if bx + bw > x + w {
                        break;
                    }
                    let hover = inside((bx, y + 4.0, bw, 24.0), self.mouse.0, self.mouse.1);
                    let c = if *danger { pal.error } else { pal.accent };
                    g.rounded(
                        bx,
                        y + 4.0,
                        bw,
                        24.0,
                        12.0,
                        if hover {
                            c.mix(pal.panel, 0.7)
                        } else {
                            pal.elev
                        },
                        1.0,
                    );
                    g.rounded_stroke(bx, y + 4.0, bw, 24.0, 12.0, c.mix(pal.panel, 0.4), 1.0);
                    g.text(
                        bx + bw / 2.0,
                        y + 9.5,
                        SMALL,
                        if *danger { pal.error } else { pal.fg },
                        label,
                        Align::Center,
                    );
                    hits.buttons.push((bx, y + 4.0, bw, 24.0, *action));
                    bx += bw + 8.0;
                }
            }
            Row::Text(t) => {
                g.text(x, y + 2.0, SMALL, pal.muted, t, Align::Left);
            }
            Row::Gap => {}
        }
    }
}

pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Mcu => "Microcontroller board",
        Kind::Breadboard => "Breadboard",
        Kind::Resistor => "Resistor",
        Kind::Led => "LED",
        Kind::RgbLed => "RGB LED",
        Kind::Button => "Pushbutton",
        Kind::Switch => "Slide switch",
        Kind::Pot => "Potentiometer",
        Kind::Capacitor => "Capacitor",
        Kind::Servo => "Servo motor",
        Kind::DcMotor => "DC motor",
        Kind::Stepper => "Stepper motor",
        Kind::Buzzer => "Piezo buzzer",
        Kind::Ultrasonic | Kind::QwiicUltrasonic => "Distance sensor",
        Kind::Ldr => "Light sensor",
        Kind::Lcd1602 => "Character LCD",
        Kind::Oled => "OLED display",
        Kind::Supply => "Power supply",
        Kind::Probe => "Scope probe",
        Kind::NeoPixel => "RGB LED ring",
        Kind::Imu => "Motion sensor",
        Kind::Bme280 => "Environment sensor",
        Kind::MotorDriver => "Motor driver",
        _ => "Part",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Settings;
    use tiny_skia::Pixmap;

    fn app(theme: &str, size: (f32, f32)) -> App {
        let settings = Settings {
            theme: theme.into(),
            ..Default::default()
        };
        // the built-ins plus the repository's downloadable themes (Tokyo Night)
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let mut a = App::new(settings, None, None, None, Some(dir), Box::new(|| {}));
        a.size = size;
        a.load_template(0);
        a.toast = None;
        a.fit();
        a
    }

    /// Render one frame with the audit on; every overflowing label.
    fn overflows(a: &mut App) -> Vec<String> {
        let mut pix = Pixmap::new(a.size.0 as u32, a.size.1 as u32).unwrap();
        a.audit = Some(Vec::new());
        // twice: the first frame lays out hit areas the second one uses
        a.render(pix.as_mut(), 1.0);
        a.audit = Some(Vec::new());
        a.render(pix.as_mut(), 1.0);
        a.audit
            .take()
            .unwrap()
            .into_iter()
            .map(|o| format!("{}: “{}” by {:.1} px", o.region, o.text, o.by))
            .collect()
    }

    // one test per window size, so that they run side by side
    #[test]
    fn no_label_clips_at_800x560() {
        no_label_clips((800.0, 560.0));
    }
    #[test]
    fn no_label_clips_at_1280x720() {
        no_label_clips((1280.0, 720.0));
    }
    #[test]
    fn no_label_clips_at_1440x900() {
        no_label_clips((1440.0, 900.0));
    }
    #[test]
    fn no_label_clips_at_1920x1080() {
        no_label_clips((1920.0, 1080.0));
    }

    fn no_label_clips(size: (f32, f32)) {
        {
            for theme in ["Lowlvl Dark", "Tokyo Night", crate::theme::FRITZING_LIGHT] {
                let mut a = app(theme, size);
                assert!(a.theme_list.iter().any(|t| t == theme), "{theme}");
                let wire = a.project.wires[0].uid;
                let note = a.project.notes[0].uid;
                let servo = {
                    a.place("servo-sg90", Some((0.0, 40.0)));
                    a.project.parts.last().unwrap().uid
                };
                type State = (&'static str, Box<dyn Fn(&mut App)>);
                let states: Vec<State> = vec![
                    ("nothing selected", Box::new(|a| a.sel = Sel::None)),
                    ("a part", Box::new(move |a| a.sel = Sel::Part(servo))),
                    ("a wire", Box::new(move |a| a.sel = Sel::Wire(wire))),
                    ("a note", Box::new(move |a| a.sel = Sel::Note(note))),
                    ("the File menu", Box::new(|a| a.menu = Some(0))),
                    ("the Examples menu", Box::new(|a| a.menu = Some(5))),
                    ("the Tools menu", Box::new(|a| a.menu = Some(6))),
                    ("the examples browser", Box::new(|a| a.examples = true)),
                    (
                        "a long message",
                        Box::new(|a| {
                            a.toast(
                                "Could not find lowlvl-cli: choose its executable once and lowlvl-sim remembers it in sim.toml, or install it with the script on the website",
                                true,
                            );
                        }),
                    ),
                    (
                        "the trigger dropdown",
                        Box::new(|a| a.dropdown = Some(Dropdown::Trigger)),
                    ),
                    (
                        "the timebase dropdown",
                        Box::new(|a| a.dropdown = Some(Dropdown::Timebase)),
                    ),
                    (
                        "the zoom dropdown",
                        Box::new(|a| a.dropdown = Some(Dropdown::Zoom)),
                    ),
                    (
                        "the grid dropdown",
                        Box::new(|a| a.dropdown = Some(Dropdown::Grid)),
                    ),
                    ("the theme picker", Box::new(|a| a.theme_picker = true)),
                    ("the shortcuts", Box::new(|a| a.shortcuts = true)),
                    ("no dock", Box::new(|a| a.settings.dock_open = false)),
                    ("a focused canvas", Box::new(|a| a.focus_canvas = true)),
                    (
                        "a long fault",
                        Box::new(|a| {
                            a.view.faults = vec![lowlvl_sim_core::sim::Fault {
                                uid: None,
                                message: "Burnt LED (320 mA > 30 mA max)".into(),
                                fix: "Add a 220 Ω–330 Ω resistor in series, then press Reset."
                                    .into(),
                                severe: true,
                            }];
                        }),
                    ),
                    (
                        "the question about unsaved changes",
                        Box::new(|a| {
                            a.confirm = Some(crate::app::Pending::Action(Action::New));
                        }),
                    ),
                ];
                for (what, set) in states {
                    a.menu = None;
                    a.dropdown = None;
                    a.theme_picker = false;
                    a.shortcuts = false;
                    a.examples = false;
                    a.toast = None;
                    a.settings.dock_open = true;
                    a.focus_canvas = false;
                    a.view.faults.clear();
                    set(&mut a);
                    let bad = overflows(&mut a);
                    assert!(
                        bad.is_empty(),
                        "{size:?} {theme}, {what}:\n{}",
                        bad.join("\n")
                    );
                }
            }
        }
    }

    #[test]
    fn every_part_fits_the_inspector_and_its_card() {
        let mut a = app("Lowlvl Dark", (1280.0, 720.0));
        let ids: Vec<String> = a.lib.parts.iter().map(|d| d.id.clone()).collect();
        for id in ids {
            a.place(&id, Some((0.0, 60.0)));
            let uid = a.project.parts.last().unwrap().uid;
            a.sel = Sel::Part(uid);
            a.inspector_scroll = 0.0;
            let bad = overflows(&mut a);
            assert!(bad.is_empty(), "{id}:\n{}", bad.join("\n"));
            // scrolled to the end, the last rows fit too
            a.inspector_scroll = 1e6;
            let bad = overflows(&mut a);
            assert!(bad.is_empty(), "{id} (scrolled):\n{}", bad.join("\n"));
        }
        // the whole palette, scrolled through, card by card
        a.sel = Sel::None;
        for step in 0..40 {
            a.palette_scroll = step as f32 * 120.0;
            let bad = overflows(&mut a);
            assert!(
                bad.is_empty(),
                "palette at {}:\n{}",
                a.palette_scroll,
                bad.join("\n")
            );
        }
    }

    #[test]
    fn a_second_click_closes_a_dropdown_and_another_switches() {
        let mut a = app("Lowlvl Dark", (1280.0, 720.0));
        a.action(Action::OpenDropdown(Dropdown::Zoom));
        assert_eq!(a.dropdown, Some(Dropdown::Zoom));
        a.action(Action::OpenDropdown(Dropdown::Grid));
        assert_eq!(a.dropdown, Some(Dropdown::Grid));
        a.action(Action::OpenDropdown(Dropdown::Grid));
        assert_eq!(a.dropdown, None);
        a.action(Action::OpenDropdown(Dropdown::Zoom));
        a.action(Action::Zoom(150));
        assert_eq!((a.dropdown, a.zoom_pct()), (None, 150));
    }

    #[test]
    fn the_dock_and_the_bars_make_room_for_the_canvas() {
        let mut a = app("Lowlvl Dark", (800.0, 560.0));
        let full = a.canvas_rect();
        a.ctrl = true;
        a.key(crate::input::Key::Char("b".into()));
        assert_eq!(a.canvas_rect().2, 800.0);
        overflows(&mut a);
        // even the smallest window shows the link
        assert!(a.hits.buttons.iter().any(|b| b.4 == Action::LinkPill));
        // the handle on the edge brings it back
        let h = a.hits.buttons.iter().find(|b| b.4 == Action::Dock).copied();
        let h = h.expect("a handle");
        a.ctrl = false;
        a.mouse_move(h.0 + 4.0, h.1 + 4.0);
        a.mouse_down(crate::input::Button::Left);
        a.mouse_up(crate::input::Button::Left);
        assert_eq!(a.canvas_rect(), full);
        a.key(crate::input::Key::F(11));
        assert_eq!(a.canvas_rect(), (0.0, CTRL_H, 800.0, 560.0 - CTRL_H));
        overflows(&mut a);
        assert!(a.hits.menus.is_empty() && a.hits.tabs.is_empty());
        assert!(a.hits.buttons.iter().any(|b| b.4 == Action::FocusCanvas));
        a.key(crate::input::Key::Escape);
        assert_eq!(a.canvas_rect(), full);
    }

    #[test]
    fn a_missing_theme_is_never_named_as_the_one_in_use() {
        let mut a = app("Tokyo Night", (1280.0, 720.0));
        assert_eq!(a.theme_name(), "Tokyo Night");
        let settings = Settings {
            theme: "Tokyo Night".into(),
            ..Default::default()
        };
        a = App::new(settings, None, None, None, None, Box::new(|| {}));
        assert_eq!(a.theme_name(), "Lowlvl Dark");
        assert!(a.toast.as_ref().is_some_and(|t| t.0.contains("Download")));
        assert_eq!(a.settings.theme, "Tokyo Night", "used once installed");
        // picking it explains instead of repainting
        a.toast = None;
        a.apply_theme("One Dark", false);
        assert!(a.toast.is_some());
        assert_eq!(a.theme_name(), "Lowlvl Dark");
        a.apply_theme("Nord", false);
        assert_eq!(a.theme_name(), "Nord");
    }

    #[test]
    fn the_link_pill_opens_the_bridge() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Some(dir.path().to_path_buf());
        let mut a = App::new(
            Settings::default(),
            None,
            None,
            cache,
            None,
            Box::new(|| {}),
        );
        assert_eq!(a.link_state(), LinkState::Waiting);
        a.disconnect();
        assert_eq!(a.link_state(), LinkState::Off);
        a.action(Action::LinkPill);
        assert_eq!((a.link_state(), a.tab), (LinkState::Waiting, Tab::Bridge));
        a.view.building = true;
        assert_eq!(a.link_state(), LinkState::Flashing);
        a.disconnect();
    }

    #[test]
    fn the_dock_keeps_to_its_bounds_and_the_status_pills_to_the_edge() {
        let mut a = app("Tokyo Night", (1280.0, 720.0));
        assert_eq!(a.dock_w(), crate::app::DOCK_MIN);
        a.size = (1920.0, 1080.0);
        assert_eq!(a.dock_w(), crate::app::DOCK_MAX);
        a.settings.dock_w = Some(350.0);
        assert_eq!(a.dock_w(), 350.0);
        // the theme pill ends 12 px from the right edge
        overflows(&mut a);
        let theme = a
            .hits
            .buttons
            .iter()
            .find(|b| b.4 == Action::Themes)
            .copied()
            .unwrap();
        assert!((a.size.0 - (theme.0 + theme.2) - PAD).abs() < 0.5);
    }
}
