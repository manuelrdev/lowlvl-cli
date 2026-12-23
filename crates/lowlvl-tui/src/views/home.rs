// SPDX-License-Identifier: Apache-2.0
//! Window 1: the pinned Home page hub.

use crate::editor::view::clip;
use crate::style::Palette;
use lowlvl_core::keymap::{Action, Keymap};
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeAction {
    Act(Action),
    Recent(String),
}

#[derive(Debug, Clone)]
pub struct HomeItem {
    pub section: &'static str,
    pub label: String,
    pub badge: String,
    pub action: HomeAction,
}

/// Build the Home list. `recent` holds (path, badge) pairs.
pub fn items(recent: &[(String, String)]) -> Vec<HomeItem> {
    let act = |section, label: &str, a| HomeItem {
        section,
        label: label.into(),
        badge: String::new(),
        action: HomeAction::Act(a),
    };
    let mut v = vec![
        act(
            "Quick Actions",
            "New / Edit Arduino Sketch",
            Action::NewSketch,
        ),
        act(
            "Quick Actions",
            "New C/C++ or RTOS Project",
            Action::NewProject,
        ),
        act("Quick Actions", "Preferences", Action::Preferences),
    ];
    v.extend([
        act("Tools", "Boards Manager", Action::BoardsManager),
        act("Tools", "Library & Package Manager", Action::LibraryManager),
        act("Tools", "Serial Monitor", Action::SerialMonitor),
        act("Tools", "Serial Plotter", Action::SerialPlotter),
        act(
            "Tools",
            "Firmware Memory Inspector",
            Action::MemoryInspector,
        ),
        act("Tools", "RTOS Manager", Action::RtosManager),
        act("Tools", "Circuit Simulator", Action::CircuitSimulator),
        act("Tools", "Import platformio.ini", Action::ImportPio),
        act("Tools", "Shortcuts", Action::KeyHelp),
        act("Tools", "Environment Doctor", Action::Doctor),
    ]);
    // last, so Down from HELP continues into the RECENT PROJECTS card
    for (path, badge) in recent.iter().take(8) {
        v.push(HomeItem {
            section: "Recent",
            label: path.clone(),
            badge: badge.clone(),
            action: HomeAction::Recent(path.clone()),
        });
    }
    v
}

/// Direction indices are Left, Right, Up and Down. The horizontal position
/// is kept when moving between rows of two and three tool cards.
pub fn navigate(items: &[HomeItem], selected: usize, preferred: &mut usize, dir: usize) -> usize {
    let mut columns: [Vec<usize>; 3] = Default::default();
    for (i, it) in items.iter().enumerate() {
        columns[match it.section {
            "Quick Actions" => 0,
            "Recent" => 1,
            _ => 2,
        }]
        .push(i);
    }
    let Some(col) = columns.iter().position(|v| v.contains(&selected)) else {
        return 0;
    };
    let index = columns[col]
        .iter()
        .position(|i| *i == selected)
        .unwrap_or(0);
    let at = |c: usize, r: usize| columns[c][r.min(columns[c].len() - 1)];
    let rows: [&[usize]; 4] = [&[0, 1], &[2, 3], &[4, 5, 6], &[7, 8, 9]];
    let mut row = index;
    if col == 2 && index < TOOL_CARDS {
        row = rows.iter().position(|v| v.contains(&index)).unwrap_or(0);
        let x = index - rows[row][0];
        if rows[row].len() > 1 {
            *preferred = if rows[row].len() == 2 { x * 2 } else { x };
        }
        match dir {
            0 if x > 0 => return at(2, index - 1),
            1 => return at(2, (index + 1).min(*rows[row].last().unwrap())),
            2 | 3 => {
                let next = if dir == 2 {
                    row.saturating_sub(1)
                } else {
                    (row + 1).min(3)
                };
                let tile = rows[next];
                let x = match tile.len() {
                    1 => 0,
                    2 => usize::from(*preferred > 0),
                    _ => *preferred,
                };
                return at(2, tile[x]);
            }
            _ => {}
        }
    }
    match dir {
        0 if col > 0 => at(
            if col == 2 && !columns[1].is_empty() {
                1
            } else {
                0
            },
            row,
        ),
        1 if col == 0 && !columns[1].is_empty() => at(1, row),
        1 if col < 2 => {
            *preferred = 0;
            at(2, rows[row.min(3)][0])
        }
        2 => at(col, index.saturating_sub(1)),
        3 => at(col, index + 1),
        _ => selected,
    }
}

/// How a status line is drawn: ● fine, ○ needs attention, · just information.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ok,
    Warn,
    Info,
}

/// Word-wrap `text` to `width` columns; continuation lines are indented by
/// `indent` so wrapped text lines up under the first word.
pub fn wrap_hanging(text: &str, width: usize, indent: usize) -> Vec<String> {
    let width = width.max(indent + 8);
    let mut out = Vec::new();
    let mut line = String::new();
    let mut len = 0;
    for word in text.split(' ') {
        let wl = crate::editor::view::display_width(word);
        let room = if out.is_empty() {
            width
        } else {
            width - indent
        };
        if len > 0 && len + 1 + wl > room {
            out.push(std::mem::take(&mut line));
            len = 0;
        }
        if len > 0 {
            line.push(' ');
            len += 1;
        }
        // a single word longer than the line is cut, never spilled to column 0
        let room = if out.is_empty() {
            width
        } else {
            width - indent
        };
        if wl > room {
            line.push_str(&clip(word, room));
            len += room;
        } else {
            line.push_str(word);
            len += wl;
        }
    }
    out.push(line);
    out
}

/// The robot's face follows what is going on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Idle,
    Happy,
    Busy,
    Oops,
}

impl Mood {
    fn eyes(self) -> &'static str {
        match self {
            Mood::Idle => "o_o",
            Mood::Happy => "^_^",
            Mood::Busy => "o.O",
            Mood::Oops => "x_x",
        }
    }
}

/// The mascot: pure ASCII, so it is the same in PowerShell, a Linux console
/// and every font. Four lines; the face is filled in by [`robot`].
const ROBOT: [&str; 4] = ["  .-----.  ", "  | EYE |  ", " /|_____|\\ ", "   d   b   "];
pub const ROBOT_WIDTH: usize = 11;

pub fn robot(mood: Mood) -> [String; 4] {
    ROBOT.map(|l| l.replace("EYE", mood.eyes()))
}

pub struct HomeStatus {
    /// lowlvl-cli update banner shown above everything, and the short form
    /// used when the long one does not fit.
    pub banner: Option<String>,
    pub banner_short: Option<String>,
    pub lines: Vec<(String, Health)>,
    pub enhanced_keys: bool,
    pub version: String,
    pub mood: Mood,
    /// What the robot says: the most useful next step.
    pub speech: String,
    /// `lowlvl-cli 0.3.0 available — press U` / `up to date` / `checks off`.
    pub update: (String, Health),
    pub manifest: String,
    /// A board is connected, so Serial Monitor can open.
    pub serial_ready: bool,
    /// Braille Plotter has a source: a board or a local program.
    pub plot_ready: bool,
}

/// Below this width the dashboard collapses to a single column.
pub const NARROW: u16 = 90;

fn card<'a>(pal: &Palette, title: &'a str) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(pal.border(false))
        .title_style(pal.title(false))
        .title(Line::from(vec![
            Span::styled("─ ", pal.border(false)),
            Span::styled(
                title,
                pal.fg(Slot::UiAccent)
                    .add_modifier(ratatui::style::Modifier::BOLD),
            ),
            Span::styled(" ", pal.border(false)),
        ]))
        .style(pal.base())
}

/// `── TOOLS ─────────` across `w` columns.
fn rule(pal: &Palette, name: &str, w: usize) -> Line<'static> {
    let head = format!("── {name} ");
    let fill = w.saturating_sub(crate::editor::view::display_width(&head) + 2);
    Line::from(vec![
        Span::styled(" ", pal.base()),
        Span::styled("── ", pal.border(false)),
        Span::styled(
            format!("{name} "),
            pal.fg(Slot::UiMuted)
                .add_modifier(ratatui::style::Modifier::BOLD),
        ),
        Span::styled("─".repeat(fill), pal.border(false)),
    ])
}

fn chord(km: &Keymap, a: Action) -> String {
    km.chords_for(a)
        .first()
        .map(|ch| crate::keybindings::labels(ch.to_string()))
        .unwrap_or_default()
}

fn clip_at_word_boundary(text: &str, width: usize) -> String {
    if crate::editor::view::display_width(text) <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let budget = width.saturating_sub(1);
    let mut out = String::new();
    for word in text.split_whitespace() {
        let next_width = crate::editor::view::display_width(&out)
            + usize::from(!out.is_empty())
            + crate::editor::view::display_width(word);
        if next_width > budget {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        return clip(text, width);
    }
    out.push('…');
    out
}

pub fn render(
    f: &mut Frame,
    area: Rect,
    pal: &Palette,
    list: &[HomeItem],
    sel: usize,
    km: &Keymap,
    status: &HomeStatus,
) -> Vec<(Rect, usize)> {
    let base = pal.base();
    f.render_widget(Block::default().style(base), area);
    let area = match &status.banner {
        Some(text) if area.height > 4 => {
            let rows = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Min(1)])
                .split(area);
            // status-bar colours: readable in every theme, including Terminal Native
            let st = pal
                .bg(Slot::UiStatusBg)
                .patch(pal.fg(Slot::UiAccent))
                .add_modifier(ratatui::style::Modifier::BOLD);
            let w = rows[0].width as usize;
            let fits = crate::editor::view::display_width(text) < w;
            let text = match &status.banner_short {
                Some(short) if !fits => short,
                _ => text,
            };
            let t = clip(&format!(" {text}"), w);
            let pad = w.saturating_sub(crate::editor::view::display_width(&t));
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!("{t}{}", " ".repeat(pad)),
                    st,
                ))),
                rows[0],
            );
            rows[1]
        }
        _ => area,
    };
    if area.width < 24 || area.height < 6 {
        return Vec::new();
    }
    if area.width >= NARROW && area.height >= 30 {
        return dashboard(f, area, pal, list, sel, km, status);
    }
    // The pinned hero keeps the brand and environment summary visible.
    let hero_h = if area.height >= 16 { 6 } else { 0 };
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(hero_h), Constraint::Min(3)])
        .split(area);
    if hero_h > 0 {
        render_hero(f, rows[0], pal, status);
    }
    let body = rows[1];
    let mut hits = Vec::new();
    if body.width >= NARROW {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(34),
                Constraint::Percentage(33),
                Constraint::Percentage(33),
            ])
            .split(body);
        let quick: Vec<_> = list
            .iter()
            .filter(|it| it.section == "Quick Actions")
            .cloned()
            .collect();
        let tools: Vec<_> = list
            .iter()
            .filter(|it| it.section == "Tools")
            .cloned()
            .collect();
        let recent: Vec<_> = list
            .iter()
            .filter(|it| it.section == "Recent")
            .cloned()
            .collect();
        let selected_in = |section: &str| {
            if list.get(sel).is_some_and(|it| it.section == section) {
                list[..sel]
                    .iter()
                    .filter(|it| it.section == section)
                    .count()
            } else {
                usize::MAX
            }
        };
        let rows = render_menu(
            f,
            cols[0],
            pal,
            Menu {
                title: "QUICK ACTIONS",
                items: &quick,
                selected: selected_in("Quick Actions"),
            },
            km,
        );
        hits.extend(
            rows.into_iter()
                .zip(
                    list.iter()
                        .enumerate()
                        .filter(|(_, it)| it.section == "Quick Actions")
                        .map(|(i, _)| i),
                )
                .filter(|(r, _)| r.height > 0),
        );
        let rows = render_menu(
            f,
            cols[2],
            pal,
            Menu {
                title: "EMBEDDED & PLATFORMIO TOOLS",
                items: &tools,
                selected: selected_in("Tools"),
            },
            km,
        );
        hits.extend(
            rows.into_iter()
                .zip(
                    list.iter()
                        .enumerate()
                        .filter(|(_, it)| it.section == "Tools")
                        .map(|(i, _)| i),
                )
                .filter(|(r, _)| r.height > 0),
        );
        let inner = card(pal, "RECENT PROJECTS").inner(cols[1]);
        let offset = selected_in("Recent")
            .saturating_add(1)
            .saturating_sub(inner.height as usize);
        let offset = if selected_in("Recent") == usize::MAX {
            0
        } else {
            offset
        };
        hits.extend(
            list.iter()
                .enumerate()
                .filter(|(_, it)| it.section == "Recent")
                .skip(offset)
                .take(inner.height as usize)
                .enumerate()
                .map(|(j, (i, _))| (Rect::new(inner.x, inner.y + j as u16, inner.width, 1), i)),
        );
        render_recent(
            f,
            cols[1],
            pal,
            &recent,
            (selected_in("Recent") != usize::MAX).then_some(selected_in("Recent")),
            km,
        );
    } else {
        // one column: the menu (with recent projects in it), status below
        let status_rows = status_lines(pal, status, body.width.saturating_sub(2) as usize);
        let status_h = if body.height >= 18 {
            (status_rows.len() as u16 + 2).min(body.height / 3)
        } else {
            0
        };
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(3), Constraint::Length(status_h)])
            .split(body);
        let rows = render_menu(
            f,
            parts[0],
            pal,
            Menu {
                title: "WORKSPACE",
                items: list,
                selected: sel,
            },
            km,
        );
        hits.extend(rows.into_iter().zip(0..).filter(|(r, _)| r.height > 0));
        if status_h > 0 {
            f.render_widget(
                Paragraph::new(status_rows).block(card(pal, "SYSTEM STATUS")),
                parts[1],
            );
        }
    }
    hits
}

fn quick_cards(inner: Rect) -> [Rect; 3] {
    Layout::vertical([Constraint::Fill(1); 3]).areas(inner)
}

/// Number of cards in the tools panel, in `items` order.
const TOOL_CARDS: usize = 10;

fn tool_cards(inner: Rect) -> [Rect; TOOL_CARDS] {
    use Constraint::{Fill, Length};
    let [a, b, c, bottom] = Layout::vertical([Fill(1), Fill(1), Fill(1), Length(3)]).areas(inner);
    let halves = Layout::horizontal([Fill(1); 2]);
    let thirds = Layout::horizontal([Fill(1); 3]);
    let [boards, libraries] = halves.areas(a);
    let [monitor, plotter] = halves.areas(b);
    let [memory, rtos, sim] = thirds.areas(c);
    let [import, shortcuts, packages] = thirds.areas(bottom);
    [
        boards, libraries, monitor, plotter, memory, rtos, sim, import, shortcuts, packages,
    ]
}

fn dashboard(
    f: &mut Frame,
    r: Rect,
    p: &Palette,
    list: &[HomeItem],
    sel: usize,
    km: &Keymap,
    st: &HomeStatus,
) -> Vec<(Rect, usize)> {
    let mut hits = Vec::new();
    use ratatui::style::Modifier;
    let alt = p.bg(Slot::UiBgAlt).patch(p.fg(Slot::UiFg));
    let elev = p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiFg));
    let accent = p.fg(Slot::UiAccent).add_modifier(Modifier::BOLD);
    let panel = |title: &str| {
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(p.border(false))
            .title_style(p.title(false))
            .style(alt)
            .title(Span::styled(format!(" {title} "), accent))
    };
    let hero = Rect { height: 10, ..r };
    f.render_widget(
        panel(&format!("LOWLVL-CLI v{}  {}", st.version, st.mood.eyes())),
        hero,
    );
    let w = (r.width * 55 / 100).max(58);
    let logo = [
        r" _     _____        ___     __ _        ____ _     ___",
        r"| |   / _ \ \      / / |   / /| |      / ___| |   |_ _|",
        r"| |  | | | \ \ /\ / /| |  / / | |  ___| |   | |    | |",
        r"| |__| |_| |\ V  V / | |_/ /  | |_|___| |___| |___ | |",
        r"|_____\___/  \_/\_/  |____/   |____|   \____|_____|___|",
    ];
    for (i, line) in logo.iter().enumerate() {
        f.render_widget(
            Paragraph::new(*line).style(accent),
            Rect::new(r.x + 2, r.y + 2 + i as u16, w - 2, 1),
        );
    }
    f.render_widget(
        Paragraph::new("Ultra-Fast Rust TUI IDE for Arduino & C/C++ • Zero Electron Bloat")
            .style(p.fg(Slot::UiMuted))
            .wrap(ratatui::widgets::Wrap { trim: true }),
        Rect::new(r.x + 2, r.y + 7, w - 3, 2),
    );
    let env = Rect::new(r.x + w, r.y + 1, r.width - w - 1, 8);
    f.render_widget(
        panel("ENVIRONMENT STATUS")
            .style(elev)
            .title_style(p.fg(Slot::UiAccent2)),
        env,
    );
    let find = |prefix: &str, default: &str| {
        st.lines
            .iter()
            .find_map(|(l, _)| l.strip_prefix(prefix))
            .unwrap_or(default)
            .to_string()
    };
    // a simulated board shows its link state in place of the manifest row
    let status = st
        .lines
        .iter()
        .find_map(|(l, _)| l.strip_prefix("Status: "));
    let (fifth, fifth_value) = match status {
        Some(s) => ("Status", s.to_string()),
        None => ("Conf", st.manifest.clone()),
    };
    let values = [
        find("Board: ", "No board connected"),
        find("Port: ", "Disconnected"),
        find("host C/C++: ", "Not detected"),
        find("arduino-cli ", "Not detected"),
        fifth_value,
        st.update.0.clone(),
    ];
    let board = values[0].as_str();
    let icon_width = 18;
    let longest = values
        .iter()
        .map(|v| crate::editor::view::display_width(v))
        .max()
        .unwrap_or_default();
    let show =
        board != "No board connected" && longest + 12 + icon_width as usize <= env.width as usize;
    let [meta, logo] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(if show { icon_width } else { 0 }),
    ])
    .areas(env);
    if show {
        let rows = crate::brand::icon(board).1.map(Line::from);
        f.render_widget(
            Paragraph::new(rows.to_vec()).style(if crate::brand::icon(board).0 == "arduino" {
                p.fg(Slot::UiAccent)
                    .fg(ratatui::style::Color::Rgb(0, 190, 194))
            } else {
                p.fg(Slot::UiAccent2)
            }),
            Rect::new(logo.x, logo.y + 1, 16, 5),
        );
    }
    for (i, k) in ["Board", "Port", "SDK", "CLI", fifth, "Update"]
        .iter()
        .enumerate()
    {
        let style = if (i == 4 && status.is_some()) || (i == 5 && st.update.1 == Health::Ok) {
            p.fg(Slot::UiOk)
        } else if i == 5 {
            p.fg(Slot::UiAccent2)
        } else {
            p.fg(Slot::UiFg)
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!("{k:<6}: "), p.fg(Slot::UiMuted)),
                Span::styled(clip(&values[i], (meta.width - 12) as usize), style),
            ])),
            Rect::new(env.x + 2, env.y + 1 + i as u16, meta.width - 4, 1),
        );
    }
    let cols = Layout::horizontal([
        Constraint::Percentage(34),
        Constraint::Percentage(27),
        Constraint::Percentage(39),
    ])
    .spacing(1)
    .split(Rect {
        y: r.y + 10,
        height: r.height - 10,
        ..r
    });
    for (n, title) in [
        "QUICK ACTIONS",
        "RECENT PROJECTS",
        "EMBEDDED & PLATFORMIO TOOLS",
    ]
    .iter()
    .enumerate()
    {
        let block = panel(title);
        let a = block.inner(cols[n]);
        f.render_widget(block, cols[n]);
        let indices: Vec<_> = list
            .iter()
            .enumerate()
            .filter_map(|(i, it)| {
                (it.section == ["Quick Actions", "Recent", "Tools"][n]).then_some(i)
            })
            .collect();
        let mut button = |f: &mut Frame, b: Rect, i: usize, label: &str, hint: &str| {
            let hot = i < list.len() && i == sel;
            if i < list.len() {
                crate::hover::button(b);
                hits.push((b, i));
            }
            let base = if hot { p.selected(accent) } else { elev };
            let block = Block::bordered()
                .border_type(BorderType::Rounded)
                .style(base)
                .border_style(p.border(hot))
                .title_style(p.title(hot));
            let inner = block.inner(b);
            // Reset every cell, including padding left by the previous focus.
            f.render_widget(ratatui::widgets::Clear, b);
            f.render_widget(block, b);
            f.buffer_mut().set_style(inner, base);
            let label = if label.chars().count() > inner.width as usize && label.starts_with('[') {
                label.split_once("] ").map_or(label, |(_, name)| name)
            } else {
                label
            };
            let mut lines = vec![Line::styled(
                clip(label, inner.width as usize),
                if matches!(
                    list.get(i).map(|v| &v.action),
                    Some(HomeAction::Act(
                        Action::LibraryManager | Action::Preferences
                    ))
                ) {
                    p.fg(Slot::UiFg)
                } else if hot {
                    accent
                } else {
                    match list.get(i).map(|v| &v.action) {
                        Some(HomeAction::Act(Action::BoardsManager)) => accent,
                        Some(HomeAction::Act(Action::SerialMonitor)) if !st.serial_ready => {
                            crate::noboard::unavailable(p)
                        }
                        Some(HomeAction::Act(Action::SerialPlotter)) if !st.plot_ready => {
                            crate::noboard::unavailable(p)
                        }
                        Some(HomeAction::Act(Action::SerialMonitor)) => p.fg(Slot::UiOk),
                        Some(HomeAction::Act(Action::SerialPlotter)) => p.fg(Slot::UiAccent2),
                        Some(HomeAction::Act(Action::MemoryInspector)) => p.fg(Slot::SynKeyword),
                        _ => p.fg(Slot::UiFg),
                    }
                },
            )];
            if inner.height > 1 {
                lines.push(Line::styled(
                    clip(hint, (inner.width as usize).saturating_sub(2)),
                    p.fg(Slot::UiAccent2),
                ));
            } else if label.chars().count() + hint.chars().count() + 4 <= inner.width as usize {
                lines[0]
                    .spans
                    .push(Span::styled(format!("  {hint}"), p.fg(Slot::UiAccent2)));
            }
            let offset = inner.height.saturating_sub(lines.len() as u16) / 2;
            f.render_widget(
                Paragraph::new(lines).centered(),
                Rect {
                    y: inner.y + offset,
                    height: inner.height - offset,
                    ..inner
                },
            );
        };
        let pos = indices.iter().position(|i| *i == sel).unwrap_or(0);
        if n == 2 && pos < TOOL_CARDS {
            let cards = tool_cards(a);
            for (j, i) in indices.iter().take(TOOL_CARDS).enumerate() {
                let b = cards[j];
                let hint = match j {
                    0 => format!("ESP32 · {}", chord(km, Action::BoardsManager)),
                    1 => chord(km, Action::LibraryManager),
                    2 => "Smart Filters + ESP".into(),
                    3 => "Live 3-Ch Graph".into(),
                    4 => "Flash/RAM/ELF".into(),
                    5 => "FreeRTOS/Zephyr".into(),
                    6 => "Visual · Live".into(),
                    _ => String::new(),
                };
                // (label, shorter label for narrow cards)
                let (long, short) = [
                    ("Boards Mgr", "Boards"),
                    ("Library & Pkg Mgr", "Libraries"),
                    ("Serial Monitor", "Serial"),
                    ("Braille Plotter", "Plotter"),
                    ("Firmware Memory Inspector", "Mem Inspector"),
                    ("RTOS Manager", "RTOS"),
                    ("Circuit Simulator", "Circuit Sim"),
                    ("Import .ini", "Import"),
                    ("Shortcuts", "Keys"),
                    ("Env Doctor", "Doctor"),
                ][j];
                // borders plus a cell of padding on each side
                let fits = long.chars().count() + 4 <= b.width as usize;
                button(f, b, *i, if fits { long } else { short }, &hint);
            }
            continue;
        }
        if indices.is_empty() {
            button(
                f,
                Rect { height: 5, ..a },
                usize::MAX,
                "No recent projects",
                "Open a sketch to get started",
            );
        }
        let quick = quick_cards(a);
        let count = if n == 0 { 3 } else { usize::from(a.height / 4) };
        let start = pos.saturating_sub(count - 1);
        for (j, &i) in indices.iter().skip(start).take(count).enumerate() {
            let it = &list[i];
            let b = if n == 0 {
                quick[j]
            } else {
                Rect {
                    y: a.y + j as u16 * 4,
                    height: 4,
                    ..a
                }
            };
            if n == 0 {
                let hint = match i {
                    0 => chord(km, Action::NewSketch),
                    1 => "CMake · RTOS".into(),
                    _ => chord(km, Action::Preferences),
                };
                button(
                    f,
                    b,
                    i,
                    [
                        "[+] New / Edit Arduino Sketch",
                        "[+] New C/C++ or RTOS Project",
                        "[=] Preferences",
                    ][i],
                    &hint,
                );
            } else if n == 1 {
                let name = it.label.rsplit(['/', '\\']).next().unwrap_or(&it.label);
                let path = std::env::home_dir()
                    .and_then(|h| {
                        std::path::Path::new(&it.label)
                            .strip_prefix(h)
                            .ok()
                            .map(|s| format!("~/{}", s.display()))
                    })
                    .unwrap_or_else(|| it.label.clone());
                button(f, b, i, &format!("{name}  {}", it.badge), &path);
            } else {
                button(f, b, i, &it.label, "");
            }
        }
    }
    hits
}

fn render_hero(f: &mut Frame, area: Rect, pal: &Palette, st: &HomeStatus) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(34), Constraint::Percentage(66)])
        .split(area);
    let brand_title = if columns[0].width < 24 {
        "LOWLVL-CLI".to_string()
    } else {
        format!("LOWLVL-CLI v{}", st.version)
    };
    let brand = card(pal, &brand_title);
    let brand_inner = brand.inner(columns[0]);
    f.render_widget(brand, columns[0]);
    let art = robot(st.mood);
    let face = match st.mood {
        Mood::Oops => pal.fg(Slot::DiagError),
        Mood::Busy => pal.fg(Slot::DiagWarning),
        _ => pal.fg(Slot::UiAccent),
    };
    // The robot's sentence wraps over its face, body and feet rows (three
    // lines) and is only shortened, at a word, when even that isn't enough.
    let speech_w = brand_inner.width.saturating_sub(ROBOT_WIDTH as u16 + 2) as usize;
    let mut speech = if speech_w >= 8 {
        wrap_hanging(&st.speech, speech_w, 0)
    } else {
        Vec::new()
    };
    if speech.len() > 3 {
        let rest = speech[2..].join(" ");
        speech.truncate(2);
        speech.push(clip_at_word_boundary(&rest, speech_w));
    }
    let art_lines = art
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            let said = i
                .checked_sub(1)
                .and_then(|k| speech.get(k))
                .map_or("", String::as_str);
            Line::from(vec![
                Span::styled(line, face.add_modifier(ratatui::style::Modifier::BOLD)),
                Span::raw("  "),
                Span::styled(said, pal.fg(Slot::UiMuted)),
            ])
        })
        .collect::<Vec<_>>();
    f.render_widget(Paragraph::new(art_lines).style(pal.base()), brand_inner);

    let block = card(pal, "ENVIRONMENT STATUS");
    let inner = block.inner(columns[1]);
    f.render_widget(block, columns[1]);
    let bold = ratatui::style::Modifier::BOLD;
    let line_style = |health| match health {
        Health::Ok => pal.fg(Slot::UiAccent),
        Health::Warn => pal.fg(Slot::DiagWarning),
        Health::Info => pal.fg(Slot::UiMuted),
    };
    let status_for = |needle: &str, fallback: &str| {
        st.lines
            .iter()
            .find(|(line, _)| line.contains(needle))
            .map(|(line, health)| (line.clone(), *health))
            .unwrap_or_else(|| (fallback.to_string(), Health::Info))
    };
    let (cli, cli_health) = status_for("arduino-cli", "arduino-cli not detected");
    let (sdk, sdk_health) = status_for("host C/C++", "no host C/C++ toolchain");
    let (board, board_health) = st
        .lines
        .iter()
        .find(|(line, _)| {
            line.contains("/dev/")
                || line.starts_with("sim://")
                || line.contains("COM")
                || line.contains("cu.")
                || line.contains("no boards connected")
        })
        .map(|(line, health)| (line.clone(), *health))
        .unwrap_or_else(|| ("no boards connected".into(), Health::Info));
    // a simulated board: `[SIM] Arduino UNO R3 · sim://127.0.0.1:41234`
    let sim_board = st
        .lines
        .iter()
        .find_map(|(l, _)| l.strip_prefix("Board: [SIM]"));
    let sim_port = st
        .lines
        .iter()
        .find_map(|(l, _)| l.strip_prefix("Port: sim://"));
    let board = match (sim_board, sim_port) {
        (Some(b), Some(p)) => format!("[SIM]{b} · sim://{}", p.trim_end_matches(" (Virtual USB)")),
        _ => board,
    };
    let (update, update_health) = (&st.update.0, st.update.1);
    let text_w = inner.width.saturating_sub(14) as usize;
    let cli = format!("{cli} · {}", st.manifest);
    let lines = [
        ("CLI", cli.as_str(), cli_health),
        ("SDK", sdk.as_str(), sdk_health),
        ("Board / Port", board.as_str(), board_health),
        ("Update", update.as_str(), update_health),
    ]
    .into_iter()
    .map(|(label, value, health)| {
        Line::from(vec![
            Span::styled(format!("{label:<13}"), pal.fg(Slot::UiMuted)),
            Span::styled(clip(value, text_w), line_style(health).add_modifier(bold)),
        ])
    })
    .collect::<Vec<_>>();
    f.render_widget(Paragraph::new(lines).style(pal.base()), inner);
}

fn item_line(pal: &Palette, it: &HomeItem, selected: bool, w: usize, km: &Keymap) -> Line<'static> {
    let right = match (&it.action, it.badge.is_empty()) {
        (_, false) => format!("[{}]", it.badge),
        (HomeAction::Act(a), true) => chord(km, *a),
        _ => String::new(),
    };
    let rw = crate::editor::view::display_width(&right);
    // one free column before the right border
    let label = clip(&it.label, w.saturating_sub(rw + 6));
    let pad = w.saturating_sub(crate::editor::view::display_width(&label) + rw + 5);
    let st = pal.row(selected, pal.bg(Slot::UiBgElev).patch(pal.fg(Slot::UiFg)));
    Line::from(vec![
        Span::styled(
            if selected { " ▸ " } else { "   " },
            pal.row(selected, pal.fg(Slot::UiAccent)),
        ),
        Span::styled(format!("{label}{} ", " ".repeat(pad)), st),
        Span::styled(right, pal.row(selected, pal.fg(Slot::UiMuted))),
    ])
}

struct Menu<'a> {
    title: &'a str,
    items: &'a [HomeItem],
    selected: usize,
}

fn render_menu(f: &mut Frame, area: Rect, pal: &Palette, menu: Menu<'_>, km: &Keymap) -> Vec<Rect> {
    let mut rows = Vec::new();
    let Menu {
        title,
        items: list,
        selected: sel,
    } = menu;
    let block = card(pal, title);
    let inner = block.inner(area);
    let w = inner.width as usize;
    let mut lines = Vec::new();
    let mut row_of_sel = 0usize;
    let mut last = "";
    for (i, it) in list.iter().enumerate() {
        if it.section != last {
            if !last.is_empty() {
                lines.push(Line::from(""));
            }
            if !title
                .to_ascii_uppercase()
                .contains(&it.section.to_ascii_uppercase())
            {
                lines.push(rule(pal, &it.section.to_uppercase(), w));
            }
            last = it.section;
        }
        if i == sel {
            row_of_sel = lines.len();
        }
        rows.push(lines.len() as u16);
        lines.push(item_line(pal, it, i == sel, w, km));
    }
    let h = inner.height as usize;
    // keep the selection visible, with its section heading when possible
    let scroll = (row_of_sel + 2).saturating_sub(h) as u16;
    f.render_widget(Paragraph::new(lines).block(block).scroll((scroll, 0)), area);
    rows.into_iter()
        .map(|i| {
            if i >= scroll && i - scroll < inner.height {
                Rect::new(inner.x, inner.y + (i - scroll), inner.width, 1)
            } else {
                Rect::default()
            }
        })
        .collect()
}

fn render_recent(
    f: &mut Frame,
    area: Rect,
    pal: &Palette,
    list: &[HomeItem],
    sel: Option<usize>,
    km: &Keymap,
) {
    let block = card(pal, "RECENT PROJECTS");
    let w = block.inner(area).width as usize;
    let h = block.inner(area).height as usize;
    let lines: Vec<Line> = if list.is_empty() {
        vec![Line::from(Span::styled(
            format!(
                " Nothing yet. {} starts a sketch.",
                chord(km, Action::NewSketch)
            ),
            pal.fg(Slot::UiMuted),
        ))]
    } else {
        list.iter()
            .enumerate()
            .map(|(i, it)| item_line(pal, it, sel == Some(i), w, km))
            .collect()
    };
    let scroll = sel.map_or(0, |s| (s + 1).saturating_sub(h)) as u16;
    f.render_widget(Paragraph::new(lines).block(block).scroll((scroll, 0)), area);
}

fn status_lines(pal: &Palette, status: &HomeStatus, width: usize) -> Vec<Line<'static>> {
    let mut s = Vec::new();
    for (text, health) in &status.lines {
        let (icon, st, text_st) = match health {
            Health::Ok => ("●", pal.fg(Slot::UiAccent), pal.fg(Slot::UiFg)),
            Health::Warn => ("○", pal.fg(Slot::DiagWarning), pal.fg(Slot::UiFg)),
            Health::Info => ("·", pal.fg(Slot::UiMuted), pal.fg(Slot::UiMuted)),
        };
        // wrapped lines hang under the text, not the icon
        for (i, part) in wrap_hanging(text, width.saturating_sub(4), 0)
            .into_iter()
            .enumerate()
        {
            s.push(Line::from(vec![
                Span::styled(
                    if i == 0 {
                        format!(" {icon} ")
                    } else {
                        "   ".into()
                    },
                    st,
                ),
                Span::styled(part, text_st),
            ]));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_cards_cover_odd_and_even_inner_rects() {
        for w in 39..46 {
            for h in 12..19 {
                let inner = Rect::new(7, 13, w, h);
                let q = quick_cards(inner);
                let t = tool_cards(inner);
                for rows in [
                    vec![&q[..1], &q[1..2], &q[2..]],
                    vec![&t[..2], &t[2..4], &t[4..7], &t[7..]],
                ] {
                    let mut y = inner.y;
                    for row in rows {
                        let mut x = inner.x;
                        for b in row {
                            assert_eq!((b.x, b.y, b.height), (x, y, row[0].height));
                            x = b.right();
                        }
                        assert_eq!(x, inner.right());
                        y = row[0].bottom();
                    }
                    assert_eq!(y, inner.bottom());
                }
            }
        }
    }
    #[test]
    fn hanging_wrap_never_returns_to_column_zero() {
        let w = wrap_hanging("arduino-cli not found — run Environment Doctor", 30, 0);
        assert_eq!(w, vec!["arduino-cli not found — run", "Environment Doctor"]);
        assert!(
            w.iter()
                .all(|l| crate::editor::view::display_width(l) <= 30)
        );
        let long = wrap_hanging(&"x".repeat(50), 20, 0);
        assert_eq!(long.len(), 1);
        assert_eq!(crate::editor::view::display_width(&long[0]), 20);
        assert_eq!(wrap_hanging("", 20, 0), vec![String::new()]);
    }

    #[test]
    fn robot_is_ascii_and_square() {
        for mood in [Mood::Idle, Mood::Happy, Mood::Busy, Mood::Oops] {
            for line in robot(mood) {
                assert!(line.is_ascii(), "{line:?}");
                assert_eq!(line.len(), ROBOT_WIDTH, "{line:?}");
            }
        }
    }

    fn screen(w: u16, h: u16, status: &HomeStatus, sel: usize) -> String {
        let km = Keymap::build_for(&Default::default(), false).unwrap();
        screen_with_keymap(w, h, status, sel, &km)
    }

    fn screen_with_keymap(w: u16, h: u16, status: &HomeStatus, sel: usize, km: &Keymap) -> String {
        let reg = lowlvl_core::theme::ThemeRegistry::load(None);
        let pal = Palette::new(reg.resolve("Lowlvl Dark").0);
        let list = items(&[(
            "~/Developer/lowlvl-cli/sketches/Blink".into(),
            "Arduino".into(),
        )]);
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        t.draw(|f| {
            render(f, f.area(), &pal, &list, sel, km, status);
        })
        .unwrap();
        let buf = t.backend().buffer().clone();
        let text = (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        if std::env::var_os("LOWLVL_SHOW").is_some() {
            println!("{w}x{h}\n{text}\n");
        }
        text
    }

    fn status(banner: bool) -> HomeStatus {
        HomeStatus {
            banner: banner.then(|| "⬆ Update available: lowlvl-cli v0.4.0 (current v0.3.0) — [U] Update Now  [S] Skip Version  [Esc] Later".into()),
            banner_short: banner.then(|| "⬆ lowlvl-cli v0.4.0 — [U] Update  [S] Skip  [Esc] Later".into()),
            lines: vec![
                ("arduino-cli 1.6.1".into(), Health::Ok),
                ("host C/C++: clang".into(), Health::Ok),
                ("clangd: available".into(), Health::Ok),
                ("XIAO-ESP32-S3 on /dev/cu.usbmodem1101".into(), Health::Ok),
                ("update checks: lowlvl-cli + boards".into(), Health::Info),
            ],
            enhanced_keys: true,
            version: "0.3.0".into(),
            mood: Mood::Happy,
            speech: "XIAO_ESP32S3 on usbmodem1101 - ready to build & flash!".into(),
            update: ("up to date".into(), Health::Ok),
            manifest: "lowlvl.toml loaded".into(),
            serial_ready: true,
            plot_ready: true,
        }
    }

    #[test]
    fn home_fits_every_size_without_overlap() {
        for (w, h) in [
            (160, 45),
            (120, 36),
            (100, 30),
            (89, 30),
            (80, 24),
            (60, 20),
            (40, 12),
            (30, 8),
        ] {
            for banner in [false, true] {
                // last item selected: the recent card / scrolling must cope
                let n = items(&[("x".into(), "Arduino".into())]).len();
                let text = screen(w, h, &status(banner), n - 1);
                assert!(!text.is_empty());
                if w >= 60 && h >= 20 {
                    let brand = if w < 80 {
                        "LOWLVL-CLI"
                    } else {
                        "LOWLVL-CLI v0.3.0"
                    };
                    assert!(text.contains(brand), "{w}x{h} lost the title");
                    let title = if w >= NARROW {
                        "QUICK ACTIONS"
                    } else {
                        "WORKSPACE"
                    };
                    assert!(text.contains(title), "{w}x{h} lost {title}");
                }
                if banner && w >= 60 {
                    assert!(text.contains("[Esc] Later"), "{w}x{h}: banner cut off");
                }
                // nothing touches a right border
                assert!(!text.contains("N│") && !text.contains("─│"), "{w}x{h}");
                if w >= NARROW {
                    for t in [
                        "ENVIRONMENT STATUS",
                        "RECENT PROJECTS",
                        "EMBEDDED & PLATFORMIO TOOLS",
                        "^_^",
                    ] {
                        assert!(text.contains(t), "{w}x{h} lost {t}");
                    }
                    assert_eq!(text.matches("QUICK ACTIONS").count(), 1, "{w}x{h}");
                    assert_eq!(
                        text.matches("EMBEDDED & PLATFORMIO TOOLS").count(),
                        1,
                        "{w}x{h}"
                    );
                }
            }
        }
    }

    #[test]
    fn spatial_grid_and_columns() {
        let list = items(&[
            ("foo".into(), "C++".into()),
            ("bar".into(), "Arduino".into()),
        ]);
        let start = list.iter().position(|i| i.section == "Tools").unwrap();
        let recent = list.len() - 2;
        let expected = [
            [recent, 4, 3, 5],
            [3, 4, 4, 6],
            [recent + 1, 6, 3, 7],
            [5, 6, 4, 9],
            [recent + 1, 8, 5, 10],
            [7, 9, 6, 11],
            [8, 9, 6, 12],
            [recent + 1, 11, 7, 10],
            [10, 12, 8, 11],
            [11, 12, 9, 12],
        ];
        for (i, row) in expected.iter().enumerate() {
            for (dir, &target) in row.iter().enumerate() {
                assert_eq!(
                    navigate(&list, start + i, &mut 0, dir),
                    target,
                    "tile {i} direction {dir}"
                );
            }
        }
        let mut col = 0;
        let mut i = 4;
        for (dir, next) in [(3, 6), (3, 9), (3, 12), (2, 9), (2, 6), (2, 4)] {
            i = navigate(&list, i, &mut col, dir);
            assert_eq!(i, next);
        }
        for (i, d, next) in [
            (0, 0, 0),
            (0, 1, recent),
            (recent, 1, 3),
            (recent, 0, 0),
            (recent, 3, recent + 1),
            (recent + 1, 2, recent),
        ] {
            assert_eq!(navigate(&list, i, &mut col, d), next);
        }
    }
    #[test]
    fn dashboard_keeps_update_and_port_visible() {
        for width in [90, 110, 152] {
            let text = screen(width, 42, &status(false), 4);
            assert!(text.contains("Preferences"), "{text}");
            assert!(text.contains("Board : No board connected"), "{text}");
            assert!(text.contains("Port  : Disconnected"), "{text}");
        }
    }
    #[test]
    fn hero_separates_status_columns_and_keeps_speech_at_word_boundaries() {
        let mut status = status(false);
        status.lines = vec![
            ("arduino-cli 1.6.1".into(), Health::Ok),
            ("host C/C++: clang".into(), Health::Ok),
            ("clangd: available".into(), Health::Ok),
            ("no boards connected".into(), Health::Info),
        ];
        status.speech = "Plug in a board, or open a sketch to get started.".into();
        let text = screen(110, 28, &status, 0);
        assert!(text.contains("Board / Port no boards connected"), "{text}");
        // the whole sentence is shown, wrapped beside the robot, not cut off
        let hero: String = text.lines().take(6).collect::<Vec<_>>().join("\n");
        for word in ["Plug", "board,", "open", "sketch", "started."] {
            assert!(hero.contains(word), "{text}");
        }
        assert!(!hero.contains('…'), "{text}");
    }

    #[test]
    fn shortcuts_keep_the_platform_primary_modifier_on_legacy_terminals() {
        let mac = Keymap::build_for(&Default::default(), true).unwrap();
        let status = HomeStatus {
            enhanced_keys: false,
            ..status(false)
        };
        let text = screen_with_keymap(160, 45, &status, 0, &mac);
        assert!(text.contains("Ctrl+Shift+B"), "{text}");
        assert!(!text.contains("Cmd+Shift+B"), "{text}");
    }

    #[test]
    fn home_actions_are_grouped_into_quick_actions_and_tools() {
        let list = items(&[]);
        assert_eq!(
            list.iter().filter(|i| i.section == "Quick Actions").count(),
            3
        );
        assert_eq!(list[12].action, HomeAction::Act(Action::Doctor));
        assert_eq!(list[9].action, HomeAction::Act(Action::CircuitSimulator));
        assert_eq!(list[1].action, HomeAction::Act(Action::NewProject));
        assert_eq!(list[8].action, HomeAction::Act(Action::RtosManager));
        assert_eq!(list[2].action, HomeAction::Act(Action::Preferences));
        assert!(
            list.iter()
                .any(|item| item.section == "Tools" && item.label == "Boards Manager")
        );
    }
}
