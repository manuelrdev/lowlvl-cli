// SPDX-License-Identifier: Apache-2.0
use crate::{app::App, overlays::Overlay};
use lowlvl_core::{config::PlotMode, keymap::Action, theme::Slot};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode as K, KeyEvent},
    layout::Rect,
    widgets::{Block, Paragraph},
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
    &[17, 43, 44, 18, 19, 20, 21, 22, 23, 39, 40, 24, 25, 26, 27],
    &[42, 12, 28, 29, 30, 31, 32, 33, 34, 35],
    &[36, 49, 50, 37, 10, 11, 41],
    &[9, 45, 47, 48, 46, 13, 14, 38],
];
#[derive(Default)]
pub struct Settings {
    pub group: usize,
    pub tree: bool,
    previous: Vec<(usize, usize)>,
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
    (w / 3).clamp(10, 28)
}
impl App {
    pub fn settings(&mut self, group: usize) {
        self.desk.prefs = Settings {
            group,
            tree: true,
            ..Default::default()
        };
        self.overlays.push(Overlay::Prefs { sel: 0 });
    }
    pub(crate) fn settings_rows(&self) -> Vec<(usize, String, String)> {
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
                ("Check for update", "Enter >".into()),
                ("Additional Boards Manager URLs", "Enter >".into()),
                (
                    "Baud rate match",
                    self.config.plotter.baud_match.label().into(),
                ),
                (
                    "Plotter baud rate",
                    self.config.plotter.baud_rate.to_string(),
                ),
                (
                    "Show update changelog on restart",
                    self.config.updates.show_update_changelog.to_string(),
                ),
                ("Create Desktop Icon", "Enter ›".into()),
                ("Mouse clicks", self.config.mouse_enabled.to_string()),
                ("Storage & Cleanup", "Enter ›".into()),
                ("C/C++ Toolchain", "Enter ›".into()),
                ("RTOS Manager", "Enter ›".into()),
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
                K::Char(ch) if s.query.len() < 128 => s.query.push(ch),
                _ => {}
            }
            return Some(Overlay::Prefs { sel: 0 });
        }
        match k.code {
            K::Esc if !s.query.is_empty() => {
                s.query.clear();
                sel = 0
            }
            K::Esc => {
                let (group, old) = s.previous.pop()?;
                s.group = group;
                s.collapsed = false;
                s.tree = false;
                sel = old;
            }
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
            // Browsing is not a jump: it adds nothing for Esc to undo, so Esc
            // still leaves Preferences at once.
            K::Up | K::Down if s.tree => {
                s.group = (s.group + if k.code == K::Down { 1 } else { 5 }) % 6;
                s.query.clear();
                sel = 0
            }
            K::Left => s.tree = true,
            K::Right if !s.tree => {}
            K::Enter | K::Right | K::Char(' ') if s.tree => {
                s.collapsed = false;
                s.tree = false;
                sel = 0;
            }
            K::Up => sel = sel.saturating_sub(1),
            K::Down => sel = (sel + 1).min(rows.len().saturating_sub(1)),
            K::Enter | K::Char(' ') => {
                let Some(&(id, _, ref value)) = rows.get(sel) else {
                    return Some(Overlay::Prefs { sel: 0 });
                };
                let dir = 1;
                let c = &mut self.config.studio;
                match id {
                    41 => {
                        self.check_connected_board();
                        return Some(Overlay::Prefs { sel });
                    }
                    0..=14 => {
                        self.pref_change(id, dir);
                        return Some(Overlay::Prefs { sel });
                    }
                    43 => {
                        self.config.plotter.baud_match = self.config.plotter.baud_match.toggled();
                        self.save_config();
                        self.sync_all_bauds();
                        return Some(Overlay::Prefs { sel });
                    }
                    44 => {
                        let p = &mut self.config.plotter;
                        p.baud_rate =
                            lowlvl_core::serial::baud::cycle_plotter_baud(p.baud_rate, false);
                        // choosing a rate by hand locks it
                        p.baud_match = lowlvl_core::config::BaudMatch::Manual;
                        self.save_config();
                        self.sync_all_bauds();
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
                    25 => cycle(&mut c.samples, &[256, 512, 1024, 2048, 4096], dir),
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
                    35 => choices(
                        &mut c.optimization,
                        &["-Os", "-O2", "-Og", "-O0", "-Oz"],
                        dir,
                    ),
                    36 => {
                        let id = self.ws.active().id;
                        self.dispatch(Action::Doctor);
                        if id == self.ws.active().id {
                            return Some(Overlay::Prefs { sel });
                        }
                        self.ws.suspend(
                            id,
                            vec![Overlay::Prefs { sel }],
                            std::mem::take(&mut self.desk.prefs),
                        );
                        return None;
                    }
                    37 => {
                        self.show_packages();
                        return Some(Overlay::Prefs { sel });
                    }
                    42 => {
                        self.saving(true);
                        return Some(Overlay::Prefs { sel });
                    }
                    45 => {
                        let u = &mut self.config.updates;
                        u.show_update_changelog = !u.show_update_changelog;
                        self.save_config();
                        return Some(Overlay::Prefs { sel });
                    }
                    46 => {
                        self.create_desktop_icon();
                        return Some(Overlay::Prefs { sel });
                    }
                    47 => {
                        self.config.mouse_enabled = !self.config.mouse_enabled;
                        self.save_config();
                        return Some(Overlay::Prefs { sel });
                    }
                    48 => {
                        self.open_storage(&[]);
                        return Some(Overlay::Prefs { sel });
                    }
                    49 => {
                        self.open_rtos_manager(crate::rtos_ui::Panel::Toolchain);
                        return Some(Overlay::Prefs { sel });
                    }
                    50 => {
                        self.open_rtos_manager(crate::rtos_ui::Panel::Catalog);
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
    pub fn settings_wheel(&mut self, x: u16, down: bool) {
        self.desk.prefs.tree = x < width(self.screen.width);
        self.key_click(if down { K::Down } else { K::Up });
    }
    pub fn settings_click(&mut self, x: u16, y: u16) {
        let h = self.screen.height;
        if h < 11 {
            return;
        }
        if y < 4 {
            self.key_click(K::Char('/'));
            return;
        }
        if y == h - 3 {
            match x {
                0..=18 => self.key_click(K::Tab),
                19..=47 => self.key_click(K::Enter),
                48..=59 => self.key_click(K::Char('/')),
                60..=72 => self.key_click(K::Esc),
                _ => {}
            }
            return;
        }
        if y < 5 || y >= h - 4 {
            return;
        }
        let n = self.settings_rows().len();
        let step = if h > 23 { 4 } else { 1 };
        let count = ((h - 9) / step).max(1) as usize;
        let s = &mut self.desk.prefs;
        if let Some(Overlay::Prefs { sel }) = self.overlays.last_mut() {
            s.search = false;
            if x < width(self.screen.width) {
                let i = if h >= 24 {
                    match y {
                        5 | 6 => 0,
                        7..=8 => 0,
                        9..=10 => 1,
                        11..=12 => 2,
                        13 => 3,
                        14..=15 => 4,
                        16..=18 => 5,
                        _ => return,
                    }
                } else {
                    (y - 5) as usize
                };
                if i >= 6 {
                    return;
                }
                if s.group != i {
                    if s.previous.len() == 32 {
                        s.previous.remove(0);
                    }
                    s.previous.push((s.group, *sel));
                }
                s.collapsed = s.group == i && !s.collapsed && y != 5;
                s.group = i;
                s.tree = s.collapsed;
                s.query.clear();
                *sel = if y == 18 { 3 } else { 0 };
            } else if !s.collapsed {
                let i = (*sel + 1).saturating_sub(count) + ((y - 5) / step) as usize;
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
        if a.height < 11 {
            return;
        }
        let w = width(a.width);
        let h = a.height;
        let rect = |x, y, width, height| Rect::new(x, y, width, height).intersection(a);
        let accent = p.fg(Slot::UiAccent);
        let muted = p.fg(Slot::UiMuted);
        let box_for = |name: String, on| {
            Block::bordered()
                .border_style(p.border(on))
                .title_style(p.title(on))
                .title(name)
        };
        crate::hover::modal(f, a);
        f.render_widget(Block::default().style(p.base()), a);
        let input = st.edit.as_ref().map(|(_, v)| v).unwrap_or(&st.query);
        let path = self
            .paths
            .as_ref()
            .map(|v| {
                if cfg!(test) {
                    "~/Developer/lowlvl-cli/config/config.toml".into()
                } else {
                    v.config_file().display().to_string()
                }
            })
            .unwrap_or_default();
        let left = if a.width > 100 { a.width / 2 } else { a.width };
        f.render_widget(
            Paragraph::new(format!(
                " {}{}",
                if input.is_empty() {
                    "/ Search settings…"
                } else {
                    input
                },
                if st.search || st.edit.is_some() {
                    "▏"
                } else {
                    ""
                }
            ))
            .block(box_for(" [User] Preferences ".into(), st.search)),
            rect(0, 1, left, 3),
        );
        f.render_widget(
            Paragraph::new(path).right_aligned().style(muted),
            rect(left, 2, a.width - left, 1),
        );
        f.render_widget(box_for(" Settings ".into(), st.tree), rect(0, 4, w, h - 7));
        let tree = [
            "Commonly Used",
            "",
            "Text Editor",
            "  Syntax & Formatting",
            "Appearance",
            "  Live Theme Picker",
            "Features",
            "  Braille Plotter",
            "  Embedded & Probes",
            "System",
            "  Environment Doctor",
            "Application",
            "  Check Update",
            "  About",
        ];
        // exactly one row stands for each group
        let current = if h >= 24 {
            match (st.group, st.collapsed) {
                (0, _) => 2,
                (1, _) => 4,
                (2, true) => 6,
                (2, false) => 7,
                (3, _) => 8,
                (4, _) => 9,
                _ => 11,
            }
        } else {
            st.group
        };
        for (i, name) in (if h >= 24 {
            tree.as_slice()
        } else {
            GROUPS.as_slice()
        })
        .iter()
        .enumerate()
        {
            let group = if h >= 24 {
                [0, 0, 0, 0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 5][i]
            } else {
                i
            };
            let on = group == st.group;
            let child = name.starts_with("  ");
            let icon = if child || i < 2 {
                " "
            } else if on && st.collapsed {
                "▸"
            } else {
                "▾"
            };
            if child && on && st.collapsed && i != current {
                continue;
            }
            let y = 5 + i as u16;
            if y >= h - 4 {
                break;
            }
            if !name.is_empty() {
                crate::hover::item(rect(1, y, w - 2, 1));
            }
            f.render_widget(
                Paragraph::new(format!(
                    "{}{icon} {name}",
                    crate::widgets::mark(i == current)
                ))
                .style(p.row(i == current, if on && child { accent } else { p.base() })),
                rect(1, y, w - 2, 1),
            );
        }
        let step = if h >= 24 { 4 } else { 1 };
        let count = ((h - 9) / step).max(1) as usize;
        let rows = self.settings_rows();
        let start = (sel + 1).saturating_sub(count);
        let name = if st.query.is_empty() {
            GROUPS[st.group]
        } else {
            "Search results"
        };
        f.render_widget(
            box_for(format!(" {name} · {} ", rows.len()), !st.tree),
            rect(w, 4, a.width - w, h - 7),
        );
        if !st.collapsed {
            for (i, (id, title, value)) in rows.iter().enumerate().skip(start).take(count) {
                let y = 5 + (i - start) as u16 * step;
                let r = rect(w + 1, y, a.width - w - 2, step);
                crate::hover::item(r);
                let inner = if step > 1 {
                    let b = box_for(format!(" {title} "), i == sel);
                    let area = b.inner(r);
                    f.render_widget(b, r);
                    area
                } else {
                    r
                };
                let help = match id {
                    0 => "Preview colors and syntax before applying a theme.",
                    6 => "Indentation width in spaces.",
                    9 => "Check GitHub for a signed release on request.",
                    15 => "Color source tokens in Code Studio.",
                    16 => "Show two open files side by side.",
                    17 => "Choose a minimal trace or the full oscilloscope.",
                    43 => "Auto follows Serial.begin(); Manual locks the rate below.",
                    44 => "Rate used in Manual; picking one switches to Manual.",
                    18 => "Label sample numbers and signal values.",
                    19 => "Draw reference squares behind the waveforms.",
                    20 => "Compare two points on a trace.",
                    21 => "Zoom around the mouse pointer.",
                    22 => "Suffix shown beside the signal value.",
                    10 => "Check connected boards at startup and when plugged in.",
                    11 => "Choose the interval between automatic board checks.",
                    41 => "Check the connected board now, even with automatic checks off.",
                    36 => "Inspect dependencies, paths and repair actions.",
                    37 => "Install optional tools, and windows 7 (RTOS/GDB) and 8 (Hex/Mem/SVD).",
                    38 => "Show license, version and privacy information.",
                    13 => "Show CPU and RAM use in the tab bar (bar, text or off).",
                    14 => "List every shortcut for this keyboard and terminal.",
                    45 => {
                        "Display a one-time summary of changes after lowlvl-cli updates and restarts."
                    }
                    46 => "Add a lowlvl-cli launcher to the desktop and applications menu.",
                    47 => "Capture clicks, drags and the wheel. Off: clicks select terminal text.",
                    48 => "See what fills your Arduino folders and reclaim space safely.",
                    49 => "Detect and install compilers, CMake, Ninja, debuggers and clangd.",
                    50 => {
                        "FreeRTOS, Zephyr, QNX and VxWorks: boards, setup, kernel config, tasks and traces."
                    }
                    _ => title.as_str(),
                };
                let value = match value.as_str() {
                    "true" | "On" | "on" => "[x] Enabled".into(),
                    "false" | "Off" | "off" => "[ ] Disabled".into(),
                    _ if *id == 6 => format!("[{value} spaces]"),
                    _ => format!("[ {value} ]"),
                };
                let size = (value.chars().count() as u16 + 2).min(inner.width / 2);
                f.render_widget(
                    Paragraph::new(format!(
                        "{}{}",
                        crate::widgets::mark(i == sel),
                        if step == 1 { title.as_str() } else { help }
                    ))
                    .style(p.row(i == sel, muted)),
                    rect(inner.x, inner.y, inner.width - size, 1),
                );
                f.render_widget(
                    Paragraph::new(value)
                        .right_aligned()
                        .style(p.row(i == sel, accent)),
                    rect(inner.right() - size, inner.y, size, 1),
                );
            }
        }
        f.render_widget(
            Paragraph::new(
                " [↑/↓/←/→] Navigate  [Enter / Space / Click] Toggle  [/] Search  [Esc] Back",
            )
            .style(accent),
            rect(0, h - 3, a.width, 1),
        );
        f.render_widget(Paragraph::new(format!(" config.toml: theme=\"{}\" | syntax={} | plotter.mode=\"{}\" | plotter.baud=\"{}\" | probe=\"{}\"   ·   Auto-save",p.theme.name,self.config.studio.syntax,format!("{:?}",self.config.plotter_mode).to_lowercase(),match self.config.plotter.baud_match{lowlvl_core::config::BaudMatch::Auto=>"auto".to_string(),lowlvl_core::config::BaudMatch::Manual=>self.config.plotter.baud_rate.to_string()},self.config.studio.backend)).style(muted),rect(0,h-2,a.width,1));
    }
}
