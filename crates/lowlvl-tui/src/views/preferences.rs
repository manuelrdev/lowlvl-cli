// SPDX-License-Identifier: Apache-2.0
use crate::{app::App, overlays::Overlay};
use lowlvl_core::{config::PlotMode, keymap::Action, theme::Slot};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode as K, KeyEvent},
    layout::Rect,
    widgets::{Block, Clear, Paragraph},
};
const GROUPS: [&str; 6] = [
    "Text Editor",
    "Appearance",
    "Braille Plotter",
    "Embedded & Probes",
    "Environment & Packages",
    "Application",
];
const IDS: [&[usize]; 6] = [
    &[15, 6, 7, 8, 5, 1, 2, 3, 4, 16],
    &[0],
    &[17, 18, 19, 20, 21, 22, 23, 39, 40, 24, 25, 26, 27],
    &[12, 28, 29, 30, 31, 32, 33, 34, 35],
    &[36, 37, 10, 11],
    &[9, 13, 14, 38],
];
#[derive(Default)]
pub struct Settings {
    pub group: usize,
    pub tree: bool,
    collapsed: bool,
    query: String,
    search: bool,
    edit: Option<(usize, String)>,
}
fn cycle<T: PartialEq + Clone>(v: &mut T, opts: &[T], dir: i32) {
    let i = opts.iter().position(|x| x == v).unwrap_or(0);
    *v = opts[(i as i32 + dir).rem_euclid(opts.len() as i32) as usize].clone();
}
fn choices(v: &mut String, opts: &[&str], dir: i32) {
    cycle(
        v,
        &opts.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        dir,
    );
}
fn width(w: u16) -> u16 {
    (w / 3).clamp(12, 31)
}
impl App {
    pub fn settings(&mut self, group: usize) {
        self.desk.prefs = Settings {
            group,
            ..Default::default()
        };
        self.overlays.push(Overlay::Prefs { sel: 0 });
    }
    fn settings_rows(&self) -> Vec<(usize, String, String)> {
        let c = &self.config.studio;
        let mut all = self.pref_rows();
        all[0].0 = "Live Theme Picker".into();
        all[9] = (
            "Check Update".into(),
            format!("v{} · manual", env!("CARGO_PKG_VERSION")),
        );
        all.extend(
            [
                ("Syntax highlighting", c.syntax.to_string()),
                ("Split view", c.split.to_string()),
                ("Plotter mode", format!("{:?}", self.config.plotter_mode)),
                ("Numbered axes", c.axes.to_string()),
                ("Graticule", c.grid.to_string()),
                ("Cursors A/B", c.cursors.to_string()),
                ("Pointer zoom", c.wheel.to_string()),
                ("Units", c.units.clone()),
                ("Scale × 0.001", c.scale_mv.to_string()),
                ("Sample interval (µs)", c.sample_us.to_string()),
                ("Sample buffer", c.samples.to_string()),
                ("Trigger", c.trigger.clone()),
                ("Data source", c.source.clone()),
                ("USB auto-detect", c.detect.to_string()),
                ("Probe backend", c.backend.clone()),
                ("Interface", c.interface.clone()),
                ("Clock (kHz)", c.clock_khz.to_string()),
                ("RTT", c.rtt.to_string()),
                ("SWO", c.swo.to_string()),
                ("CMSIS-SVD directory", c.svd.clone()),
                ("Optimization", c.optimization.clone()),
                ("Environment Doctor", "Enter ›".into()),
                ("Packages & Optional Modules", "Enter ›".into()),
                ("About", env!("CARGO_PKG_VERSION").into()),
                ("Current units", c.current_units.clone()),
                ("Current scale × 0.001", c.current_scale.to_string()),
            ]
            .map(|(k, v)| (k.into(), v)),
        );
        let st = &self.desk.prefs;
        let q = st.query.to_lowercase();
        IDS.iter()
            .enumerate()
            .filter(|(g, _)| !q.is_empty() || *g == st.group)
            .flat_map(|(_, ids)| ids.iter())
            .filter_map(|&id| {
                let (k, v) = &all[id];
                k.to_lowercase()
                    .contains(&q)
                    .then(|| (id, k.clone(), v.clone()))
            })
            .collect()
    }
    pub fn settings_key(&mut self, k: &KeyEvent, mut sel: usize) -> Option<Overlay> {
        let rows = self.settings_rows();
        let s = &mut self.desk.prefs;
        if let Some((id, mut value)) = s.edit.take() {
            match k.code {
                K::Enter => {
                    if !value.is_empty() || id == 34 {
                        if id == 39 {
                            self.config.studio.current_units = value;
                        } else if id == 22 {
                            self.config.studio.units = value
                        } else {
                            self.config.studio.svd = value
                        }
                        self.save_config();
                    }
                    return Some(Overlay::Prefs { sel });
                }
                K::Esc => return Some(Overlay::Prefs { sel }),
                K::Backspace => {
                    value.pop();
                }
                K::Char(ch) if !ch.is_control() && value.len() < 512 => value.push(ch),
                _ => {}
            }
            s.edit = Some((id, value));
            return Some(Overlay::Prefs { sel });
        }
        if s.search {
            match k.code {
                K::Esc => {
                    s.query.clear();
                    s.search = false
                }
                K::Enter | K::Down => s.search = false,
                K::Backspace => {
                    s.query.pop();
                }
                K::Char(ch) => s.query.push(ch),
                _ => {}
            }
            return Some(Overlay::Prefs { sel: 0 });
        }
        match k.code {
            K::Esc if !s.query.is_empty() => {
                s.query.clear();
                sel = 0
            }
            K::Esc => return None,
            K::Char('/') => {
                s.search = true;
                s.tree = false;
                s.collapsed = false;
                sel = 0
            }
            K::Tab | K::BackTab => {
                s.tree = !s.tree;
                s.collapsed = false;
            }
            K::Up | K::Down if s.tree => {
                s.group = (s.group + if k.code == K::Down { 1 } else { 5 }) % 6;
                s.query.clear();
                sel = 0
            }
            K::Left if s.tree => s.collapsed = true,
            K::Enter | K::Right | K::Char(' ') if s.tree => {
                s.collapsed = false;
                s.tree = false;
            }
            K::Up => sel = sel.saturating_sub(1),
            K::Down => sel = (sel + 1).min(rows.len().saturating_sub(1)),
            K::Left | K::Right | K::Enter | K::Char(' ') => {
                let &(id, _, ref value) = rows.get(sel)?;
                let dir = if k.code == K::Left { -1 } else { 1 };
                let c = &mut self.config.studio;
                match id {
                    0..=14 => {
                        self.pref_change(id, dir);
                        return Some(Overlay::Prefs { sel });
                    }
                    15 => c.syntax = !c.syntax,
                    16 => c.split = !c.split,
                    17 => cycle(
                        &mut self.config.plotter_mode,
                        &[PlotMode::Minimal, PlotMode::Advanced],
                        dir,
                    ),
                    18 => c.axes = !c.axes,
                    19 => c.grid = !c.grid,
                    20 => c.cursors = !c.cursors,
                    21 => c.wheel = !c.wheel,
                    22 | 34 | 39 => {
                        s.edit = Some((id, value.clone()));
                        return Some(Overlay::Prefs { sel });
                    }
                    40 => cycle(&mut c.current_scale, &[1, 10, 100, 1000, 2000, 5000], dir),
                    23 => cycle(&mut c.scale_mv, &[1, 10, 100, 1000, 2000, 5000], dir),
                    24 => cycle(
                        &mut c.sample_us,
                        &[
                            1, 10, 100, 250, 500, 1000, 2000, 5000, 10000, 50000, 100000, 500000,
                            1000000,
                        ],
                        dir,
                    ),
                    25 => cycle(&mut c.samples, &[256, 512, 1024, 2048, 4096, 8192], dir),
                    26 => choices(
                        &mut c.trigger,
                        &["Auto", "Rising", "Falling", "Single"],
                        dir,
                    ),
                    27 => choices(&mut c.source, &["Serial", "RTT", "Host stdout"], dir),
                    28 => {
                        c.detect = !c.detect;
                        self.detect_ports
                            .store(c.detect, std::sync::atomic::Ordering::Relaxed);
                    }
                    29 => choices(&mut c.backend, &["probe-rs", "OpenOCD", "J-Link"], dir),
                    30 => choices(&mut c.interface, &["SWD", "JTAG"], dir),
                    31 => cycle(&mut c.clock_khz, &[100, 500, 1000, 2000, 4000, 8000], dir),
                    32 => c.rtt = !c.rtt,
                    33 => c.swo = !c.swo,
                    35 => choices(&mut c.optimization, &["-Os", "-O2", "-Og", "-O0"], dir),
                    36 => {
                        self.dispatch(Action::Doctor);
                        return None;
                    }
                    37 => {
                        self.show_packages();
                        return Some(Overlay::Prefs { sel });
                    }
                    38 => {
                        self.dispatch(Action::About);
                        return Some(Overlay::Prefs { sel });
                    }
                    _ => {}
                }
                self.save_config();
            }
            _ => {}
        }
        Some(Overlay::Prefs { sel })
    }
    pub fn settings_click(&mut self, x: u16, y: u16) {
        let n = self.settings_rows().len();
        if y <= 1 {
            self.key_click(K::Char('/'));
            return;
        }
        if y < 3 {
            return;
        }
        let row = (y - 3) as usize;
        let s = &mut self.desk.prefs;
        if let Some(Overlay::Prefs { sel }) = self.overlays.last_mut() {
            s.search = false;
            if x < width(self.screen.width) {
                if row < 6 {
                    s.collapsed = s.group == row && !s.collapsed;
                    s.group = row;
                    s.tree = s.collapsed;
                    s.query.clear();
                    *sel = 0;
                }
            } else if !s.collapsed {
                let i =
                    row + (*sel + 1).saturating_sub(self.screen.height.saturating_sub(5) as usize);
                if i < n {
                    *sel = i;
                    s.tree = false;
                    self.key_click(K::Enter);
                }
            }
        }
    }
    pub fn render_preferences(&self, f: &mut Frame, a: Rect, sel: usize) {
        let p = &self.pal;
        let st = &self.desk.prefs;
        let selected = p.bg(Slot::UiSelectionBg).patch(p.fg(Slot::UiFg));
        let accent = p.fg(Slot::UiAccent);
        f.render_widget(Clear, a);
        f.render_widget(Block::default().style(p.base()), a);
        let w = width(a.width);
        let h = a.height.saturating_sub(5) as usize;
        let input = st.edit.as_ref().map(|(_, v)| v).unwrap_or(&st.query);
        let mut line = |x, y, width, text: String, style| {
            f.render_widget(
                Paragraph::new(text).style(style),
                Rect::new(x, y, width, 1).intersection(a),
            )
        };
        line(
            0,
            0,
            a.width,
            " Preferences   / Search     Tab Categories     ← → Change     Esc Back".into(),
            accent,
        );
        line(
            0,
            1,
            a.width,
            format!(
                " {}  {}{}",
                if st.edit.is_some() { "Edit" } else { "Search" },
                input,
                if st.search || st.edit.is_some() {
                    "▏"
                } else {
                    ""
                }
            ),
            p.bg(Slot::UiBgElev),
        );
        for (i, name) in GROUPS.iter().enumerate() {
            let on = i == st.group;
            line(
                0,
                3 + i as u16,
                w,
                format!(" {} {name}", if on && !st.collapsed { "▾" } else { "›" }),
                if on && st.tree {
                    selected
                } else if on {
                    accent
                } else {
                    p.base()
                },
            );
        }
        if !st.collapsed {
            for (i, (_, name, value)) in self
                .settings_rows()
                .iter()
                .enumerate()
                .skip((sel + 1).saturating_sub(h))
                .take(h)
                .enumerate()
                .map(|(row, (i, v))| ((row, i), v))
            {
                line(
                    w,
                    3 + i.0 as u16,
                    a.width.saturating_sub(w),
                    format!(" {:<30}  {}", name, value),
                    if !st.tree && i.1 == sel {
                        selected
                    } else {
                        p.bg(Slot::UiBgElev)
                    },
                );
            }
        }
        line(
            0,
            a.height.saturating_sub(1),
            a.width,
            " Enter Open / edit    Space Toggle    Changes saved locally".into(),
            accent,
        );
    }
}
