// SPDX-License-Identifier: Apache-2.0
//! Whole-app sweeps: every screen is driven with the keys and clicks a person
//! would use, and checked for panics, slow events, traps and lists whose
//! selected row cannot be seen.

use crate::app::{App, LaunchOptions};
use crate::msg::AppEvent;
use crate::overlays::Overlay;
use crate::rtos_ui::Panel;
use crate::style::{MIN_FILL, MIN_TEXT, Palette, contrast};
use crate::views::manager::{Item, ItemAction};
use crate::views::serial::{PlotView, SerialView};
use crate::workspace::{Content, WindowKey};
use lowlvl_core::keymap::Action;
use lowlvl_core::paths::AppPaths;
use lowlvl_core::project_mode::RtosKind;
use lowlvl_core::theme::{Slot, Theme};
use lowlvl_engine::serial::PortInfo;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::style::Color;
use ratatui::{Terminal, backend::TestBackend};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_millis(50);
const TRIES: usize = 3;

fn app(dir: &Path) -> App {
    let paths = AppPaths::resolve(
        |k: &str| (k == "LOWLVL_CONFIG_DIR").then(|| dir.to_path_buf()),
        None,
    );
    let (tx, _rx) = App::channel();
    let (serial_tx, _srx) = tokio::sync::mpsc::channel(4);
    let mut a = App::new(
        LaunchOptions {
            path: None,
            theme: Some("Lowlvl Dark".into()),
            paths,
            target: String::new(),
            offline: true,
        },
        tx,
        serial_tx,
        true,
    );
    a.overlays.clear();
    a.ports = vec![PortInfo {
        name: "/dev/cu.usbmodem1".into(),
        kind: "USB",
        usb: None,
        chip: Some("Arduino Uno"),
    }];
    a
}

/// The bundled themes and the ones offered for download.
fn themes() -> Vec<Theme> {
    let mut v = lowlvl_core::theme::ThemeRegistry::builtin()
        .themes()
        .to_vec();
    let extra = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    for e in std::fs::read_dir(extra).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "toml") && !p.ends_with("index.toml") {
            v.push(
                Theme::from_toml(&std::fs::read_to_string(p).unwrap())
                    .unwrap()
                    .0,
            );
        }
    }
    assert!(v.len() >= 19, "{}", v.len());
    v
}

fn theme(name: &str) -> Theme {
    themes().into_iter().find(|t| t.name == name).unwrap()
}

fn key(a: &mut App, code: K, m: M) {
    a.desk.last_escape = None; // every press is its own gesture
    a.handle_key(KeyEvent::new(code, m));
}

fn draw(a: &mut App, w: u16, h: u16) -> Buffer {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| a.render(f)).unwrap();
    t.backend().buffer().clone()
}

fn rows(b: &Buffer) -> Vec<String> {
    (0..b.area.height)
        .map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol()).collect())
        .collect()
}

fn mouse(a: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    a.handle_event(AppEvent::Term(Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: M::NONE,
    })));
}

/// Click the first place `text` is drawn; false when it is not on screen.
fn click(a: &mut App, text: &str, w: u16, h: u16) -> bool {
    let lines = rows(&draw(a, w, h));
    let Some((x, y)) = lines.iter().enumerate().find_map(|(y, l)| {
        l.find(text)
            .map(|i| (l[..i].chars().count() as u16 + 1, y as u16))
    }) else {
        return false;
    };
    mouse(a, MouseEventKind::Down(MouseButton::Left), x, y);
    true
}

fn channels(c: Color) -> (u8, u8, u8) {
    match crate::style::rgb(c, (12, 14, 20)) {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => unreachable!(),
    }
}

/// Text of the rows drawn as selected: a `▸` marker whose cell and whose next
/// cells carry a fill that stands out from the page.
fn selected(a: &App, b: &Buffer) -> Vec<String> {
    let page = channels(a.pal.bg_color(Slot::UiBg));
    let want = a.pal.selected(a.pal.base()).bg.unwrap();
    let mut v = Vec::new();
    for y in 0..b.area.height {
        for x in 0..b.area.width.saturating_sub(4) {
            if b[(x, y)].symbol() != "▸" {
                continue;
            }
            let filled = (x..x + 4).all(|x| {
                let c = &b[(x, y)];
                channels(c.bg) == channels(want)
                    && contrast(channels(c.bg), page) >= MIN_FILL - 0.01
            });
            if filled {
                v.push(
                    (x + 1..b.area.width)
                        .take_while(|x| channels(b[(*x, y)].bg) == channels(want))
                        .map(|x| b[(x, y)].symbol())
                        .collect::<String>()
                        .trim()
                        .to_string(),
                );
            }
        }
    }
    v
}

fn wait_for_detection(a: &mut App) {
    a.desk.rtos.found = Some(Default::default());
    a.desk.rtos.detecting = false;
}

type Open = fn(&mut App, &Path);

fn rtos(a: &mut App, p: Panel) {
    a.open_rtos_manager(p);
    wait_for_detection(a);
}

fn feed(a: &mut App) {
    for i in 0..60 {
        a.rtos_feed_line(&format!(
            "lowlvl:task name=task{i} state=ready prio=3 stack=1000 used={} cpu=1.0",
            i * 10
        ));
        let (on, off) = (i * 100, i * 100 + 60);
        a.rtos_feed_line(&format!("lowlvl:trace {on} in task{i}"));
        a.rtos_feed_line(&format!("lowlvl:trace {off} out task{i}"));
    }
}

fn file(a: &mut App, dir: &Path, name: &str, text: &str) {
    let p = dir.join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, text).unwrap();
    a.open_path(p);
}

fn rtos_project(a: &mut App, dir: &Path) {
    let board = lowlvl_core::rtos::Catalog::bundled()
        .get("freertos_posix")
        .unwrap();
    let main =
        lowlvl_engine::rtos::create_project(dir, "sim", RtosKind::Freertos, board, false).unwrap();
    a.open_path(main);
}

fn plot(a: &mut App) {
    let mut v = PlotView::new("p");
    for i in 0..500 {
        v.feed(format!("a:{} b:{}\n", i % 17, -(i % 5)).as_bytes());
    }
    a.open_window(WindowKey::Plot("p".into()), Content::Plot(Box::new(v)));
}

/// Lists with more rows than five, where the selection must be visible.
const LISTS: &[(&str, Open)] = &[
    ("rtos toolchain", |a, _| {
        a.toolchains = Some(Default::default());
        rtos(a, Panel::Toolchain);
    }),
    ("rtos catalog", |a, _| rtos(a, Panel::Catalog)),
    ("rtos setup", |a, _| rtos(a, Panel::Setup)),
    ("rtos kernel", |a, d| {
        rtos_project(a, d);
        rtos(a, Panel::Kernel);
    }),
    ("rtos tasks", |a, _| {
        rtos(a, Panel::Tasks);
        feed(a);
    }),
    ("rtos trace", |a, _| {
        rtos(a, Panel::Trace);
        feed(a);
    }),
    ("rtos targets", |a, _| rtos(a, Panel::Targets)),
    ("libraries", |a, _| a.dispatch(Action::LibraryManager)),
    ("packages", |a, _| a.show_packages()),
    ("boards", |a, _| {
        a.dispatch(Action::BoardsManager);
        let Content::Manager(m) = &mut a.ws.active_mut().content else {
            panic!("no Boards Manager");
        };
        m.items = (0..40)
            .map(|i| {
                Item::new(
                    format!("Board {i}"),
                    format!("arduino:avr:b{i}"),
                    None,
                    ItemAction::None,
                )
            })
            .collect();
    }),
    ("examples", |a, _| a.dispatch(Action::OpenExample)),
    ("preferences sidebar", |a, _| a.settings(0)),
    ("preferences rows", |a, _| {
        a.settings(0);
        key(a, K::Tab, M::NONE);
    }),
    ("theme picker", |a, _| a.dispatch(Action::ThemePicker)),
    ("theme creator", |a, _| a.dispatch(Action::ThemeCreator)),
    ("command palette", |a, _| a.dispatch(Action::CommandPalette)),
    ("new project", |a, _| a.dispatch(Action::NewProject)),
    ("save as", |a, d| {
        for i in 0..30 {
            std::fs::create_dir_all(d.join(format!("a/dir{i}"))).unwrap();
        }
        file(a, d, "a/a.ino", "void setup() {}\n");
        a.dispatch(Action::SaveAs);
    }),
];

#[test]
fn a_selected_row_stands_out_in_every_theme() {
    for t in themes() {
        let name = t.name.clone();
        let p = Palette::new(t);
        let page = channels(p.bg_color(Slot::UiBg));
        for slot in [
            Slot::UiFg,
            Slot::UiMuted,
            Slot::UiAccent,
            Slot::UiOk,
            Slot::DiagWarning,
            Slot::DiagError,
        ] {
            let st = p.selected(p.base().patch(p.fg(slot)));
            let fill = channels(st.bg.unwrap());
            assert!(
                contrast(fill, page) >= MIN_FILL - 0.01,
                "{name}: the fill is too close to the page ({:.2})",
                contrast(fill, page)
            );
            // A 16-color terminal chooses its own shades: these are nominal.
            let min = if matches!(st.bg, Some(Color::Rgb(..))) {
                MIN_TEXT
            } else {
                3.0
            };
            assert!(
                contrast(channels(st.fg.unwrap()), fill) >= min,
                "{name}: {slot:?} is unreadable on the selection"
            );
        }
        // An unselected row keeps its own style.
        assert_eq!(p.row(false, p.base()), p.base());
    }
}

/// 30 × Down through every list, with the selection on screen at each step.
fn selection_stays_visible(name: &str, w: u16, h: u16) {
    for (what, open) in LISTS {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        open(&mut a, d.path());
        a.pal = Palette::new(theme(name));
        let mut seen = std::collections::BTreeSet::new();
        for step in 0..30 {
            let b = draw(&mut a, w, h);
            let got = selected(&a, &b);
            assert!(
                !got.is_empty(),
                "{what}, {name}, {w}x{h}: no visible selection after {step} × Down\n{}",
                rows(&b).join("\n")
            );
            seen.extend(got);
            key(&mut a, K::Down, M::NONE);
            // live preview changes the theme; keep the one under test
            a.pal = Palette::new(theme(name));
        }
        assert!(
            seen.len() >= 4,
            "{what}, {name}: the highlight never moved: {seen:?}"
        );
    }
}

#[tokio::test]
async fn selection_is_visible_in_every_list_tokyo_wide() {
    selection_stays_visible("Tokyo Night", 152, 42);
}

#[tokio::test]
async fn selection_is_visible_in_every_list_tokyo_narrow() {
    selection_stays_visible("Tokyo Night", 80, 24);
}

#[tokio::test]
async fn selection_is_visible_in_every_list_dark_wide() {
    selection_stays_visible("Lowlvl Dark", 152, 42);
}

#[tokio::test]
async fn selection_is_visible_in_every_list_dark_narrow() {
    selection_stays_visible("Lowlvl Dark", 80, 24);
}

/// Every theme on the two panels from the bug report.
#[tokio::test]
async fn catalog_and_setup_highlight_in_every_theme() {
    let d = tempfile::tempdir().unwrap();
    for panel in [Panel::Catalog, Panel::Setup] {
        let mut a = app(d.path());
        rtos(&mut a, panel);
        for _ in 0..5 {
            key(&mut a, K::Down, M::NONE);
        }
        for t in themes() {
            let name = t.name.clone();
            a.pal = Palette::new(t);
            let b = draw(&mut a, 120, 30);
            assert_eq!(selected(&a, &b).len(), 1, "{panel:?} in {name}");
        }
    }
}

/// `→` used to pan the trace, so with no trace loaded it did nothing and the
/// Targets panel could not be reached.
#[tokio::test]
async fn arrows_and_clicks_reach_every_rtos_panel() {
    let d = tempfile::tempdir().unwrap();
    for loaded in [false, true] {
        for (w, h) in [(152, 42), (80, 24), (44, 14)] {
            let mut a = app(d.path());
            rtos(&mut a, Panel::Toolchain);
            if loaded {
                feed(&mut a);
                a.desk.rtos.view = Some((100.0, 400.0));
            }
            for (k, back) in [
                (K::Right, false),
                (K::Left, true),
                (K::Tab, false),
                (K::BackTab, true),
            ] {
                let mut order: Vec<Panel> = Panel::ALL.to_vec();
                if back {
                    order.reverse();
                    order.rotate_right(1);
                }
                for i in 0..Panel::ALL.len() * 2 {
                    assert_eq!(a.desk.rtos.panel, order[i % order.len()], "{k:?} {w}x{h}");
                    let b = draw(&mut a, w, h);
                    let strip = &rows(&b)[2];
                    let label = a.desk.rtos.panel.label();
                    assert!(
                        strip.contains(&format!("[{label}]"))
                            || strip.contains(&format!("[{}]", a.desk.rtos.panel.short())),
                        "active panel off screen at {w}x{h}: {strip}"
                    );
                    key(&mut a, k, M::NONE);
                }
            }
            // Mouse: from every panel to every other one.
            if w >= 80 {
                for from in Panel::ALL {
                    for to in Panel::ALL {
                        rtos(&mut a, from);
                        let long = format!("[{}]", to.label());
                        let short = format!("[{}]", to.short());
                        assert!(
                            click(&mut a, &long, w, h) || click(&mut a, &short, w, h),
                            "{to:?} is not on screen at {w}x{h}"
                        );
                        assert_eq!(a.desk.rtos.panel, to);
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn trace_zoom_and_pan_have_their_own_keys() {
    let d = tempfile::tempdir().unwrap();
    let mut a = app(d.path());
    rtos(&mut a, Panel::Trace);
    let zoom = [
        K::Char('+'),
        K::Char('-'),
        K::Char('h'),
        K::Char('l'),
        K::Char('0'),
    ];
    for k in zoom.into_iter().cycle().take(100) {
        key(&mut a, k, M::NONE);
        key(&mut a, K::Right, M::SHIFT);
        key(&mut a, K::Left, M::SHIFT);
        assert_eq!((a.desk.rtos.panel, a.desk.rtos.view), (Panel::Trace, None));
    }
    feed(&mut a);
    for _ in 0..3 {
        key(&mut a, K::Char('+'), M::NONE);
    }
    let start = |a: &App| a.desk.rtos.view.unwrap().0;
    let at = start(&a);
    key(&mut a, K::Char('l'), M::NONE);
    let right = start(&a);
    assert!(right > at);
    key(&mut a, K::Char('h'), M::NONE);
    assert!((start(&a) - at).abs() < 1e-6);
    key(&mut a, K::Right, M::SHIFT);
    assert!((start(&a) - right).abs() < 1e-6);
    assert_eq!(a.desk.rtos.panel, Panel::Trace);
}

/// A digit typed by a click on a section tab must not land in a search box.
#[tokio::test]
async fn section_tabs_work_while_a_search_is_open() {
    let d = tempfile::tempdir().unwrap();
    for (label, tab) in [("[1: Libraries]", false), ("[2: Packages]", true)] {
        let mut a = app(d.path());
        rtos(&mut a, Panel::Catalog);
        key(&mut a, K::Char('/'), M::NONE);
        assert!(a.rtos_typing());
        assert!(click(&mut a, label, 152, 42));
        assert!(!matches!(a.overlays.last(), Some(Overlay::Rtos)), "{label}");
        assert_eq!(matches!(a.overlays.last(), Some(Overlay::Packages)), tab);
    }
}

/// A folder on PATH that never answers must not hold up the UI.
#[test]
fn a_hung_search_times_out_off_the_ui_thread() {
    let t = Instant::now();
    let r = crate::rtos_ui::within(Duration::from_millis(50), || {
        std::thread::sleep(Duration::from_secs(5))
    });
    assert!(r.is_none() && t.elapsed() < Duration::from_secs(2));
    let d = tempfile::tempdir().unwrap();
    let mut a = app(d.path());
    let t = Instant::now();
    a.open_rtos_manager(Panel::Targets);
    draw(&mut a, 120, 30);
    assert!(t.elapsed() < Duration::from_secs(1));
    a.rtos_message(crate::rtos_ui::RtosMsg::Detected(None));
    assert!(a.desk.rtos.message.contains("not answering"));
}

/// Libs & Pkgs, the RTOS Manager and Preferences are tabs: Quit and the
/// shortcuts to other screens work there, and Ctrl+letter is not the letter.
#[tokio::test]
async fn shortcuts_work_on_every_tab() {
    let tabs: [(&str, Open); 5] = [
        ("packages", |a, _| a.show_packages()),
        ("rtos catalog", |a, _| rtos(a, Panel::Catalog)),
        ("rtos trace", |a, _| rtos(a, Panel::Trace)),
        ("rtos setup", |a, _| rtos(a, Panel::Setup)),
        ("preferences", |a, _| a.dispatch(Action::Preferences)),
    ];
    for (what, open) in tabs {
        let start = || {
            let d = tempfile::tempdir().unwrap();
            let mut a = app(d.path());
            open(&mut a, d.path());
            draw(&mut a, 120, 30);
            (a, d)
        };
        let (mut a, _d) = start();
        key(&mut a, K::Char('q'), M::CONTROL);
        assert!(a.quit, "{what}: Ctrl+Q");

        let (mut a, _d) = start();
        key(&mut a, K::Char('b'), M::CONTROL | M::SHIFT);
        assert!(
            a.overlays.is_empty() && matches!(a.ws.active().content, Content::Manager(_)),
            "{what}: Boards Manager"
        );

        let (mut a, _d) = start();
        key(&mut a, K::F(1), M::NONE);
        assert!(
            matches!(a.overlays[..], [Overlay::Palette { .. }]),
            "{what}: Command Palette"
        );

        // No port: the monitor cannot open, so the tab stays.
        let (mut a, _d) = start();
        let filter = a.desk.rtos.os_filter;
        key(&mut a, K::Char('m'), M::CONTROL | M::SHIFT);
        key(&mut a, K::Char('f'), M::CONTROL);
        assert!(!a.quit && a.desk.rtos.os_filter == filter, "{what}: Ctrl+F");
        draw(&mut a, 120, 30);
    }
}

/// Press everything on one screen. An optimized build, the one people run,
/// must answer every event and draw every frame within [`LIMIT`]; CI runs this
/// file with `--release`. A debug build shares the machine with the rest of
/// the tests, so there only a real hang fails.
///
/// A busy machine can pause any single event, so a slow screen is measured
/// again: the same event must be slow in all [`TRIES`] runs to fail.
fn hammer(what: &str, open: Open, w: u16, h: u16) {
    let mut slow = hammer_once(what, open, w, h);
    for _ in 1..TRIES {
        if slow.is_empty() {
            return;
        }
        let again = hammer_once(what, open, w, h);
        slow.retain(|event, _| again.contains_key(event));
    }
    assert!(slow.is_empty(), "{what}: slow in {TRIES} runs: {slow:?}");
}

/// One run over a screen: the events that took longer than the limit.
fn hammer_once(what: &str, open: Open, w: u16, h: u16) -> BTreeMap<String, Duration> {
    let d = tempfile::tempdir().unwrap();
    let mut a = app(d.path());
    let mut times: BTreeMap<String, Vec<Duration>> = Default::default();
    let mut timed = |label: String, a: &mut App, f: &mut dyn FnMut(&mut App)| {
        let t = Instant::now();
        f(a);
        times.entry(label).or_default().push(t.elapsed());
    };
    open(&mut a, d.path());
    draw(&mut a, w, h);
    let keys = [
        (K::Down, M::NONE, 20),
        (K::Up, M::NONE, 20),
        (K::Right, M::NONE, 20),
        (K::Left, M::NONE, 20),
        (K::Tab, M::NONE, 10),
        (K::BackTab, M::NONE, 10),
        (K::PageDown, M::NONE, 5),
        (K::PageUp, M::NONE, 5),
        (K::Char('+'), M::NONE, 10),
        (K::Char('-'), M::NONE, 10),
    ];
    for (k, m, n) in keys {
        for _ in 0..n {
            timed(format!("{k:?}"), &mut a, &mut |a| key(a, k, m));
            timed(format!("frame after {k:?}"), &mut a, &mut |a| {
                draw(a, w, h);
            });
        }
    }
    for i in 0..40u16 {
        let (x, y) = (i * 7 % w, 3 + i * 5 % (h - 6));
        let kind = if i % 2 == 0 {
            MouseEventKind::ScrollDown
        } else {
            MouseEventKind::ScrollUp
        };
        timed("wheel".into(), &mut a, &mut |a| mouse(a, kind, x, y));
    }
    let home = |a: &App| a.tab_number() == 1 && a.overlays.is_empty() && a.desk.dialog.is_none();
    // Esc closes one thing at a time and always ends on Home.
    for _ in 0..24 {
        if home(&a) && matches!(a.ws.active().content, Content::Home) {
            break;
        }
        timed("Esc".into(), &mut a, &mut |a| key(a, K::Esc, M::NONE));
        draw(&mut a, w, h);
    }
    assert!(home(&a), "{what}: Esc never reached Home");
    // Ctrl+1 and a click on [1: Home] leave the screen at once.
    for by_mouse in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let mut a = app(d.path());
        open(&mut a, d.path());
        draw(&mut a, w, h);
        // popups are modal: they close first
        if !matches!(
            a.overlays.last(),
            None | Some(Overlay::Packages | Overlay::Rtos | Overlay::Prefs { .. })
        ) || a.desk.dialog.is_some()
        {
            key(&mut a, K::Esc, M::NONE);
        }
        if by_mouse {
            draw(&mut a, w, h);
            let r = a.desk.tabs.iter().find(|(_, n)| *n == 1).unwrap().0;
            mouse(
                &mut a,
                MouseEventKind::Down(MouseButton::Left),
                r.x + 1,
                r.y,
            );
        } else {
            key(&mut a, K::Char('1'), M::CONTROL);
        }
        assert!(home(&a), "{what}: stuck (mouse: {by_mouse})");
    }
    let limit = if cfg!(debug_assertions) {
        LIMIT * 20
    } else {
        LIMIT
    };
    let mut slowest: BTreeMap<String, Duration> = times
        .into_iter()
        .map(|(event, t)| (event, t.into_iter().max().unwrap()))
        .collect();
    let worst = slowest.values().max().unwrap();
    println!("{what:<26} slowest event or frame {worst:?}");
    slowest.retain(|_, t| *t >= limit);
    slowest
}

const SCREENS: &[(&str, Open)] = &[
    ("home", |_, _| {}),
    ("studio, Arduino", |a, d| {
        file(
            a,
            d,
            "s/s.ino",
            &"void setup() { pinMode(13, OUTPUT); }\n".repeat(300),
        )
    }),
    ("studio, C++", |a, d| {
        file(
            a,
            d,
            "c/main.cpp",
            &"int main() { return 0; }\n".repeat(300),
        )
    }),
    ("studio, RTOS", rtos_project),
    ("serial", |a, _| {
        let mut v = SerialView::new("p", 115_200, Default::default(), Default::default(), 2000);
        for i in 0..2000 {
            v.feed(format!("line {i}\r\n").as_bytes());
        }
        a.open_window(WindowKey::Serial("p".into()), Content::Serial(Box::new(v)));
    }),
    ("plotter", |a, _| plot(a)),
    ("doctor", |a, _| a.dispatch(Action::Doctor)),
    ("shortcuts", |a, _| a.dispatch(Action::KeyHelp)),
    ("memory", |a, _| a.dispatch(Action::MemoryInspector)),
    ("board picker", |a, _| a.dispatch(Action::SelectBoardPort)),
    ("rtos trace, empty", |a, _| rtos(a, Panel::Trace)),
    ("rtos kernel, no project", |a, _| rtos(a, Panel::Kernel)),
    ("rtos tasks, empty", |a, _| rtos(a, Panel::Tasks)),
];

async fn sweep(screens: &[(&'static str, Open)]) {
    for (what, open) in screens {
        hammer(what, *open, 152, 42);
    }
}

#[tokio::test]
async fn hammering_the_workspace_never_stalls_or_traps() {
    sweep(SCREENS).await;
}

#[tokio::test]
async fn hammering_the_rtos_manager_never_stalls_or_traps() {
    sweep(&LISTS[..7]).await;
}

#[tokio::test]
async fn hammering_the_managers_and_dialogs_never_stalls_or_traps() {
    sweep(&LISTS[7..]).await;
}

#[tokio::test]
async fn every_home_card_opens_and_returns_home() {
    let d = tempfile::tempdir().unwrap();
    let n = crate::views::home::items(&[]).len();
    for i in 0..n {
        let mut a = app(d.path());
        draw(&mut a, 152, 42);
        let item = crate::views::home::items(&[])[i].clone();
        // starts another program
        if matches!(
            item.action,
            crate::views::home::HomeAction::Act(Action::CircuitSimulator)
        ) {
            continue;
        }
        let r = a.desk.home.iter().find(|(_, k)| *k == i);
        let r = r.unwrap_or_else(|| panic!("no card for {}", item.label)).0;
        let t = Instant::now();
        mouse(
            &mut a,
            MouseEventKind::Down(MouseButton::Left),
            r.x + 1,
            r.y,
        );
        draw(&mut a, 152, 42);
        assert!(t.elapsed() < Duration::from_secs(1), "{}", item.label);
        for _ in 0..8 {
            key(&mut a, K::Esc, M::NONE);
        }
        key(&mut a, K::Char('1'), M::CONTROL);
        draw(&mut a, 152, 42);
        assert!(
            a.tab_number() == 1 && a.overlays.is_empty(),
            "{} does not return Home",
            item.label
        );
    }
}

#[tokio::test]
async fn a_hundred_plot_zooms_and_pans_stay_on_the_data() {
    let d = tempfile::tempdir().unwrap();
    let mut a = app(d.path());
    plot(&mut a);
    let first = draw(&mut a, 152, 42);
    let ink = |b: &Buffer| {
        b.content
            .iter()
            .filter(|c| {
                ('\u{2801}'..='\u{28ff}').contains(&c.symbol().chars().next().unwrap_or(' '))
            })
            .count()
    };
    assert!(ink(&first) > 0);
    for i in 0..100u16 {
        let kind = if i % 3 == 0 {
            MouseEventKind::ScrollDown
        } else {
            MouseEventKind::ScrollUp
        };
        mouse(&mut a, kind, 30 + i % 90, 20);
        key(
            &mut a,
            [K::Left, K::Right][usize::from(i % 2 == 0)],
            M::NONE,
        );
        assert!(
            ink(&draw(&mut a, 152, 42)) > 0,
            "blank plot after {i} zooms"
        );
    }
}
