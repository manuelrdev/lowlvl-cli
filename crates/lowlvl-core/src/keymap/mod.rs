// SPDX-License-Identifier: Apache-2.0
//! Actions, key chords and the remappable keymap.
//!
//! Every default chord that legacy POSIX terminals cannot transmit
//! (`Ctrl+1..9`, `Ctrl+Tab`, `Ctrl+Shift+<letter>`, `Ctrl+,`) also has a
//! fallback that works everywhere, and every action is reachable from the
//! command palette (`F1`).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use thiserror::Error;

macro_rules! actions {
    ($($variant:ident => $id:literal, $title:literal);* $(;)?) => {
        /// A user-invokable command. `id()` is stable and used in `config.toml`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Action {
            /// Switch to window `1..=9`.
            FocusWindow(u8),
            $($variant),*
        }

        impl Action {
            const SIMPLE: &'static [Action] = &[$(Action::$variant),*];

            pub fn id(self) -> String {
                match self {
                    Action::FocusWindow(n) => format!("window.focus.{n}"),
                    $(Action::$variant => $id.to_string()),*
                }
            }

            pub fn title(self) -> String {
                match self {
                    Action::FocusWindow(n) => format!("Go to Window {n}"),
                    $(Action::$variant => $title.to_string()),*
                }
            }

            pub fn from_id(id: &str) -> Option<Action> {
                if let Some(n) = id.strip_prefix("window.focus.") {
                    return n.parse::<u8>().ok().filter(|n| (1..=9).contains(n)).map(Action::FocusWindow);
                }
                match id { $($id => Some(Action::$variant),)* _ => None }
            }
        }
    };
}

actions! {
    NextWindow => "window.next", "Next Window";
    PrevWindow => "window.prev", "Previous Window";
    CloseWindow => "window.close", "Close Window";
    CommandPalette => "palette.open", "Command Palette";
    OpenExample => "example.open", "Open Example";
    NewSketch => "file.new", "New Sketch / File";
    NewProject => "file.new_project", "New Project (Arduino / C/C++ / RTOS)";
    NewFile => "file.new_file", "New Single C/C++ File";
    ImportPio => "file.import_pio", "Import platformio.ini";
    NewCloudSketch => "file.new_cloud", "New Cloud Sketch";
    Open => "file.open", "Open…";
    Save => "file.save", "Save";
    SaveAs => "file.save_as", "Save As…";
    ArchiveSketch => "file.archive", "Archive Sketch (.zip)";
    ShowSketchFolder => "file.show_folder", "Show Sketch Folder";
    BugReport => "support.bug_report", "Support / Save local bug report";
    CycleTelemetry => "app.telemetry", "Cycle CPU / RAM telemetry (bar, numbers, off)";
    Preferences => "app.preferences", "Preferences";
    Quit => "app.quit", "Quit";
    Undo => "edit.undo", "Undo";
    Redo => "edit.redo", "Redo";
    Find => "edit.find", "Find";
    Replace => "edit.replace", "Find and Replace";
    AutoFormat => "edit.format", "Auto Format";
    ExternalEditor => "edit.external", "Open in $EDITOR";
    ToggleComment => "edit.toggle_comment", "Toggle Comment";
    GotoLine => "edit.goto_line", "Go to Line";
    Complete => "edit.complete", "Trigger Completion";
    GotoDefinition => "edit.goto_definition", "Go to Definition";
    Hover => "edit.hover", "Show Hover Info";
    Verify => "build.verify", "Verify / Compile";
    Upload => "build.upload", "Upload / Run";
    UploadProgrammer => "build.upload_programmer", "Upload Using Programmer";
    ExportBinary => "build.export_binary", "Export Compiled Binary";
    BurnBootloader => "build.burn_bootloader", "Burn Bootloader";
    CancelJob => "build.cancel", "Cancel Running Job";
    Debug => "build.debug", "Start Debugger";
    ToggleBreakpoint => "debug.breakpoint", "Toggle Breakpoint";
    DebugContinue => "debug.continue", "Debug: Continue";
    DebugStepOver => "debug.step_over", "Debug: Step Over";
    DebugStepInto => "debug.step_into", "Debug: Step Into";
    DebugStepOut => "debug.step_out", "Debug: Step Out";
    DebugStop => "debug.stop", "Debug: Stop";
    AddWatch => "debug.add_watch", "Debug: Add Watch Expression";
    ProjectMode => "project.mode", "Switch Project Mode (Arduino / C/C++ / RTOS)";
    RtosManager => "tools.rtos_manager", "RTOS Manager (FreeRTOS / Zephyr / QNX / VxWorks)";
    CircuitSimulator => "tools.circuit_simulator", "Circuit Simulator (lowlvl-sim)";
    CppToolchain => "tools.cpp_toolchain", "C/C++ Toolchain (compilers, CMake, debuggers)";
    SerialMonitor => "tools.serial_monitor", "Serial Monitor";
    SerialPlotter => "tools.serial_plotter", "Serial Plotter";
    LibraryManager => "tools.library_manager", "Library Manager";
    BoardsManager => "tools.boards_manager", "Boards Manager";
    SelectBoardPort => "tools.select_board", "Select Board & Port";
    SelectPort => "tools.select_port", "Select Port";
    BoardInfo => "tools.board_info", "Get Board Info";
    ReloadBoards => "tools.reload_boards", "Reload Board Data";
    MemoryInspector => "tools.memory_inspector", "Firmware Memory Inspector";
    CodeCheck => "tools.code_check", "Static Code Check";
    RunTests => "tools.run_tests", "Run Tests";
    Doctor => "tools.doctor", "Environment Doctor";
    ThemePicker => "tools.theme_picker", "Theme Picker";
    ThemeCreator => "tools.theme_creator", "Theme Creator / Duplicator";
    ThemeDownload => "tools.theme_download", "Download Theme";
    GuidedLearning => "help.learn", "Guided Learning (short lessons)";
    KeyHelp => "help.keys", "Keyboard Shortcuts";
    Reference => "help.reference", "Arduino & C/C++ Reference";
    About => "help.about", "About / License";
    CheckUpdates => "help.check_updates", "Check for Updates";
    NextDiagnostic => "diag.next", "Next Problem";
    PrevDiagnostic => "diag.prev", "Previous Problem";
    ToggleDiagnosticsDrawer => "diag.toggle_drawer", "Toggle Problems Drawer";
}

impl Action {
    /// Every action, for the command palette.
    pub fn all() -> Vec<Action> {
        (1..=9)
            .map(Action::FocusWindow)
            .chain(Action::SIMPLE.iter().copied())
            .collect()
    }
}

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
/// macOS Command (crossterm `SUPER`). Only terminals speaking the kitty
/// keyboard protocol report it, and only if they don't keep the key for
/// themselves, so every Cmd chord has a Ctrl/Alt fallback.
pub const CMD: u8 = 8;

/// The default table for this build: Cmd chords first on macOS.
pub const MACOS: bool = cfg!(target_os = "macos");
pub const PRIMARY_MODIFIER: &str = if MACOS { "Cmd" } else { "Ctrl" };
/// The Option key on macOS, Alt on Windows and Linux (used in on-screen hints).
pub const OPTION_MODIFIER: &str = if MACOS { "Opt" } else { "Alt" };

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Char(char),
    F(u8),
    Tab,
    Enter,
    Esc,
    Backspace,
    Delete,
    Insert,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Space,
}

impl KeyChord {
    /// Whether a legacy (non-Kitty) terminal can report this chord: Ctrl+Shift
    /// and Ctrl with digits, punctuation, Space or Tab are indistinguishable there.
    pub fn legacy_safe(&self) -> bool {
        if self.mods & CMD != 0 {
            return false;
        }
        if self.mods & CTRL == 0 {
            return true;
        }
        if self.mods & SHIFT != 0 {
            return false;
        }
        match self.key {
            Key::Char(c) => c.is_ascii_alphabetic(),
            Key::Space | Key::Tab => false,
            _ => true,
        }
    }
}

/// A key plus modifiers. Letters are stored lowercase; Shift is explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyChord {
    pub mods: u8,
    pub key: Key,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum KeyError {
    #[error("empty key chord")]
    Empty,
    #[error("unknown modifier `{0}`")]
    Modifier(String),
    #[error("unknown key `{0}`")]
    Key(String),
}

impl KeyChord {
    pub const fn new(mods: u8, key: Key) -> Self {
        Self { mods, key }
    }

    /// Parse `ctrl+shift+p`, `alt+1`, `f8`, `ctrl+,`, `ctrl+tab`.
    pub fn parse(s: &str) -> Result<Self, KeyError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(KeyError::Empty);
        }
        // The key part may itself be `+` (e.g. `ctrl++`).
        let (mods_part, key_part) = if let Some(prefix) = s.strip_suffix("++") {
            (prefix, "+")
        } else {
            match s.rsplit_once('+') {
                Some((m, k)) => (m, k),
                None => ("", s),
            }
        };
        let mut mods = 0u8;
        for m in mods_part.split('+').filter(|m| !m.is_empty()) {
            mods |= match m.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "c" => CTRL,
                "alt" | "option" | "opt" | "meta" | "a" => ALT,
                "shift" | "s" => SHIFT,
                "cmd" | "command" | "super" | "⌘" => CMD,
                other => return Err(KeyError::Modifier(other.to_string())),
            };
        }
        let lower = key_part.trim().to_ascii_lowercase();
        let key = match lower.as_str() {
            "tab" => Key::Tab,
            "enter" | "return" => Key::Enter,
            "esc" | "escape" => Key::Esc,
            "backspace" => Key::Backspace,
            "delete" | "del" => Key::Delete,
            "insert" | "ins" => Key::Insert,
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "home" => Key::Home,
            "end" => Key::End,
            "pageup" | "pgup" => Key::PageUp,
            "pagedown" | "pgdn" => Key::PageDown,
            "space" => Key::Space,
            f if f.len() >= 2
                && f.starts_with('f')
                && f[1..].bytes().all(|b| b.is_ascii_digit()) =>
            {
                match f[1..].parse::<u8>() {
                    Ok(n @ 1..=24) => Key::F(n),
                    _ => return Err(KeyError::Key(key_part.to_string())),
                }
            }
            _ => {
                let mut chars = key_part.trim().chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if !c.is_control() && c != ' ' => {
                        if c.is_ascii_uppercase() {
                            mods |= SHIFT;
                        }
                        Key::Char(c.to_ascii_lowercase())
                    }
                    _ => return Err(KeyError::Key(key_part.to_string())),
                }
            }
        };
        Ok(Self { mods, key })
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, name) in [
            (CMD, "Cmd+"),
            (CTRL, "Ctrl+"),
            (ALT, "Alt+"),
            (SHIFT, "Shift+"),
        ] {
            if self.mods & flag != 0 {
                f.write_str(name)?;
            }
        }
        match self.key {
            Key::Char(c) => write!(f, "{}", c.to_ascii_uppercase()),
            Key::F(n) => write!(f, "F{n}"),
            other => write!(f, "{other:?}"),
        }
    }
}

fn chords(list: &[&str]) -> Vec<KeyChord> {
    list.iter()
        .filter_map(|s| KeyChord::parse(s).ok())
        .collect()
}

/// The default bindings for this platform (primary chord first, then fallbacks).
pub fn default_bindings() -> Vec<(Action, Vec<KeyChord>)> {
    default_bindings_for(MACOS)
}

/// Cmd chords macOS adds in front of the Ctrl/Alt ones (which keep working).
pub const MACOS_CMD: &[(&str, &str)] = &[
    ("window.close", "cmd+w"),
    ("app.quit", "cmd+q"),
    ("file.new", "cmd+n"),
    ("file.open", "cmd+o"),
    ("file.save", "cmd+s"),
    ("file.save_as", "cmd+shift+s"),
    ("app.preferences", "cmd+,"),
    ("edit.format", "cmd+t"),
    ("edit.undo", "cmd+z"),
    ("edit.redo", "cmd+shift+z"),
    ("edit.find", "cmd+f"),
    ("build.verify", "cmd+r"),
    ("build.upload", "cmd+u"),
    ("palette.open", "cmd+shift+p"),
    ("tools.serial_monitor", "cmd+shift+m"),
    ("tools.serial_plotter", "cmd+shift+l"),
    ("tools.library_manager", "cmd+shift+i"),
    ("tools.boards_manager", "cmd+shift+b"),
    ("help.keys", "cmd+shift+k"),
];

/// The default bindings; `macos` puts `Cmd` chords first.
pub fn default_bindings_for(macos: bool) -> Vec<(Action, Vec<KeyChord>)> {
    let mut v = base_bindings();
    if macos {
        for (action, list) in &mut v {
            let id = action.id();
            let extra = match action {
                Action::FocusWindow(n) => Some(format!("cmd+{n}")),
                _ => MACOS_CMD
                    .iter()
                    .find(|(a, _)| *a == id)
                    .map(|(_, c)| (*c).to_string()),
            };
            if let Some(c) = extra.and_then(|c| KeyChord::parse(&c).ok()) {
                list.insert(0, c);
            }
        }
    }
    v
}

fn base_bindings() -> Vec<(Action, Vec<KeyChord>)> {
    use Action::*;
    let mut v: Vec<(Action, Vec<KeyChord>)> = (1..=9u8)
        .map(|n| {
            (
                FocusWindow(n),
                chords(&[&format!("ctrl+{n}"), &format!("alt+{n}")]),
            )
        })
        .collect();
    let table: &[(Action, &[&str])] = &[
        (NextWindow, &["ctrl+tab", "f6", "alt+right"]),
        (PrevWindow, &["ctrl+shift+tab", "shift+f6", "alt+left"]),
        (CloseWindow, &["ctrl+w"]),
        (CommandPalette, &["ctrl+shift+p", "f1"]),
        (NewSketch, &["ctrl+n"]),
        (OpenExample, &["alt+e"]),
        (NewCloudSketch, &["ctrl+alt+n"]),
        (Open, &["ctrl+o"]),
        (Save, &["ctrl+s"]),
        (SaveAs, &["ctrl+shift+s", "alt+shift+s"]),
        (ShowSketchFolder, &["ctrl+alt+k"]),
        (Preferences, &["ctrl+,", "f10"]),
        (Quit, &["ctrl+q"]),
        (Undo, &["ctrl+z"]),
        (Redo, &["ctrl+y", "ctrl+shift+z"]),
        (Find, &["ctrl+f"]),
        (Replace, &["ctrl+h"]),
        (AutoFormat, &["ctrl+t", "alt+shift+f"]),
        (ToggleComment, &["ctrl+/", "alt+/"]),
        (GotoLine, &["ctrl+g"]),
        (Complete, &["ctrl+space", "alt+space"]),
        (GotoDefinition, &["f12"]),
        (Hover, &["f2"]),
        (KeyHelp, &["ctrl+shift+k", "alt+k"]),
        (Verify, &["ctrl+r", "f5"]),
        (Upload, &["ctrl+u", "f9"]),
        (UploadProgrammer, &["ctrl+shift+u", "alt+u"]),
        (ExportBinary, &["ctrl+alt+s"]),
        (CancelJob, &["ctrl+.", "alt+."]),
        // F5, F9 and F10 also continue, toggle a breakpoint and step over
        // while a debug session runs (Code Studio handles them first).
        (Debug, &["alt+f5"]),
        (ToggleBreakpoint, &["alt+f9"]),
        (DebugStepInto, &["f11"]),
        (DebugStepOut, &["shift+f11"]),
        (DebugStop, &["shift+f5"]),
        (RtosManager, &["alt+shift+r", "ctrl+shift+o"]),
        (SerialMonitor, &["ctrl+shift+m", "alt+m"]),
        (SerialPlotter, &["ctrl+shift+l", "alt+l"]),
        (LibraryManager, &["ctrl+shift+i", "alt+i"]),
        (BoardsManager, &["ctrl+shift+b", "alt+b"]),
        (SelectBoardPort, &["alt+p"]),
        (Reference, &["ctrl+shift+f", "alt+r"]),
        (NextDiagnostic, &["f8"]),
        (PrevDiagnostic, &["shift+f8"]),
        (ToggleDiagnosticsDrawer, &["ctrl+j", "alt+d"]),
    ];
    v.extend(table.iter().map(|(a, k)| (*a, chords(k))));
    v
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum KeymapError {
    #[error("unknown action `{0}` in [keys]")]
    UnknownAction(String),
    #[error("`{chord}` for `{action}`: {err}")]
    BadChord {
        action: String,
        chord: String,
        err: KeyError,
    },
    #[error("{chord} is bound to both `{a}` and `{b}`")]
    Conflict { chord: String, a: String, b: String },
}

#[derive(Debug, Clone)]
pub struct Keymap {
    by_chord: HashMap<KeyChord, Action>,
    by_action: BTreeMap<Action, Vec<KeyChord>>,
}

impl Keymap {
    /// Defaults with `overrides` (action id → chords) applied. An override
    /// replaces all chords of that action; an empty list unbinds it.
    pub fn build(overrides: &BTreeMap<String, Vec<String>>) -> Result<Self, Vec<KeymapError>> {
        Self::build_for(overrides, MACOS)
    }

    /// [`Keymap::build`] for a given platform table (tests, docs).
    pub fn build_for(
        overrides: &BTreeMap<String, Vec<String>>,
        macos: bool,
    ) -> Result<Self, Vec<KeymapError>> {
        let mut by_action: BTreeMap<Action, Vec<KeyChord>> =
            default_bindings_for(macos).into_iter().collect();
        let mut errors = Vec::new();
        for (id, list) in overrides {
            let Some(action) = Action::from_id(id) else {
                errors.push(KeymapError::UnknownAction(id.clone()));
                continue;
            };
            let mut parsed = Vec::new();
            for c in list {
                match KeyChord::parse(c) {
                    Ok(k) => parsed.push(k),
                    Err(err) => errors.push(KeymapError::BadChord {
                        action: id.clone(),
                        chord: c.clone(),
                        err,
                    }),
                }
            }
            by_action.insert(action, parsed);
        }
        let mut by_chord: HashMap<KeyChord, Action> = HashMap::new();
        for (action, list) in &by_action {
            for chord in list {
                if let Some(prev) = by_chord.insert(*chord, *action)
                    && prev != *action
                {
                    errors.push(KeymapError::Conflict {
                        chord: chord.to_string(),
                        a: prev.id(),
                        b: action.id(),
                    });
                }
            }
        }
        if errors.is_empty() {
            Ok(Self {
                by_chord,
                by_action,
            })
        } else {
            Err(errors)
        }
    }

    pub fn defaults() -> Self {
        // The default table is conflict-free (enforced by tests).
        Self::build(&BTreeMap::new()).unwrap_or_else(|_| Self {
            by_chord: HashMap::new(),
            by_action: BTreeMap::new(),
        })
    }

    pub fn lookup(&self, chord: KeyChord) -> Option<Action> {
        self.by_chord.get(&chord).copied()
    }

    pub fn chords_for(&self, action: Action) -> &[KeyChord] {
        self.by_action.get(&action).map_or(&[], Vec::as_slice)
    }

    /// The chord to advertise for `action`. On legacy terminals (no Kitty
    /// keyboard protocol) prefer one they can actually send.
    pub fn best_chord(&self, action: Action, legacy: bool) -> Option<KeyChord> {
        let chords = self.chords_for(action);
        if legacy && let Some(c) = chords.iter().find(|c| c.legacy_safe()) {
            return Some(*c);
        }
        chords.first().copied()
    }

    /// Human-readable hint such as `Ctrl+R / F5`.
    pub fn hint(&self, action: Action) -> String {
        self.chords_for(action)
            .iter()
            .map(KeyChord::to_string)
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_hints_prefer_reportable_chords() {
        let km = Keymap::build_for(&BTreeMap::new(), false).unwrap();
        let c = |a| {
            km.best_chord(a, true)
                .map(|c| c.to_string())
                .unwrap_or_default()
        };
        assert_eq!(c(Action::Preferences), "F10");
        assert_eq!(c(Action::LibraryManager), "Alt+I");
        assert_eq!(c(Action::Verify), "Ctrl+R");
        assert_eq!(
            km.best_chord(Action::Preferences, false)
                .unwrap()
                .to_string(),
            "Ctrl+,"
        );
    }

    #[test]
    fn parse_chords() {
        assert_eq!(
            KeyChord::parse("ctrl+shift+p"),
            Ok(KeyChord::new(CTRL | SHIFT, Key::Char('p')))
        );
        assert_eq!(
            KeyChord::parse("Ctrl+P"),
            Ok(KeyChord::new(CTRL | SHIFT, Key::Char('p')))
        );
        assert_eq!(
            KeyChord::parse("alt+1"),
            Ok(KeyChord::new(ALT, Key::Char('1')))
        );
        assert_eq!(
            KeyChord::parse("ctrl+,"),
            Ok(KeyChord::new(CTRL, Key::Char(',')))
        );
        assert_eq!(
            KeyChord::parse("ctrl++"),
            Ok(KeyChord::new(CTRL, Key::Char('+')))
        );
        assert_eq!(KeyChord::parse("F8"), Ok(KeyChord::new(0, Key::F(8))));
        assert_eq!(
            KeyChord::parse("shift+f8"),
            Ok(KeyChord::new(SHIFT, Key::F(8)))
        );
        assert_eq!(
            KeyChord::parse("ctrl+tab"),
            Ok(KeyChord::new(CTRL, Key::Tab))
        );
        assert!(KeyChord::parse("hyper+x").is_err());
        assert!(KeyChord::parse("f99").is_err());
        assert!(KeyChord::parse("ctrl+abc").is_err());
        assert!(KeyChord::parse("").is_err());
    }

    #[test]
    fn display() {
        assert_eq!(
            KeyChord::parse("ctrl+shift+p").unwrap().to_string(),
            "Ctrl+Shift+P"
        );
        assert_eq!(KeyChord::parse("f1").unwrap().to_string(), "F1");
    }

    #[test]
    fn macos_puts_cmd_first_and_keeps_fallbacks() {
        let km = Keymap::build_for(&BTreeMap::new(), true).expect("no conflicts");
        let cmd = |s: &str| KeyChord::parse(s).unwrap();
        assert_eq!(km.lookup(cmd("cmd+1")), Some(Action::FocusWindow(1)));
        assert_eq!(km.lookup(cmd("ctrl+1")), Some(Action::FocusWindow(1)));
        assert_eq!(km.lookup(cmd("alt+1")), Some(Action::FocusWindow(1)));
        assert_eq!(km.lookup(cmd("cmd+w")), Some(Action::CloseWindow));
        assert_eq!(km.lookup(cmd("ctrl+w")), Some(Action::CloseWindow));
        assert_eq!(km.lookup(cmd("cmd+q")), Some(Action::Quit));
        assert_eq!(km.lookup(cmd("cmd+t")), Some(Action::AutoFormat));
        assert_eq!(km.hint(Action::Verify), "Cmd+R / Ctrl+R / F5");
        // a terminal without the kitty protocol can't send Cmd: advertise Ctrl
        assert_eq!(km.best_chord(Action::Quit, true), Some(cmd("ctrl+q")));
        assert_eq!(km.best_chord(Action::Quit, false), Some(cmd("cmd+q")));
        assert_eq!(cmd("super+w"), cmd("cmd+w"));
        assert_eq!(cmd("cmd+shift+s").to_string(), "Cmd+Shift+S");
        for (id, _) in MACOS_CMD {
            assert!(Action::from_id(id).is_some(), "unknown action {id}");
        }
        // other platforms: unchanged, and no Cmd anywhere
        let other = Keymap::build_for(&BTreeMap::new(), false).unwrap();
        assert_eq!(other.lookup(cmd("cmd+q")), None);
        assert_eq!(other.hint(Action::Verify), "Ctrl+R / F5");
    }

    #[test]
    fn defaults_are_conflict_free_and_complete() {
        let km = Keymap::build_for(&BTreeMap::new(), false).expect("no conflicts");
        for n in 1..=9 {
            assert_eq!(km.chords_for(Action::FocusWindow(n)).len(), 2);
        }
        // Every default binding parsed (no silently dropped chords).
        for macos in [false, true] {
            for (a, list) in default_bindings_for(macos) {
                assert!(!list.is_empty(), "{} lost its chords", a.id());
            }
        }
        assert_eq!(
            km.lookup(KeyChord::parse("alt+3").unwrap()),
            Some(Action::FocusWindow(3))
        );
        assert_eq!(
            km.lookup(KeyChord::parse("f1").unwrap()),
            Some(Action::CommandPalette)
        );
        assert_eq!(km.hint(Action::Verify), "Ctrl+R / F5");
    }

    #[test]
    fn every_action_needing_a_fallback_has_one() {
        // Chords unreliable on legacy POSIX terminals.
        let fragile = |c: &KeyChord| {
            (c.mods & CTRL != 0 && c.mods & SHIFT != 0)
                || (c.mods & CTRL != 0
                    && matches!(
                        c.key,
                        Key::Tab | Key::Char(',' | '.') | Key::Char('1'..='9')
                    ))
        };
        for (a, list) in default_bindings_for(true) {
            if list.iter().any(fragile) {
                assert!(
                    list.iter().any(|c| !fragile(c)),
                    "{} has no legacy-safe fallback",
                    a.id()
                );
            }
        }
    }

    #[test]
    fn ids_round_trip() {
        for a in Action::all() {
            assert_eq!(Action::from_id(&a.id()), Some(a));
        }
        assert_eq!(Action::from_id("window.focus.0"), None);
    }

    #[test]
    fn overrides_and_conflicts() {
        let mut o = BTreeMap::new();
        o.insert("build.verify".to_string(), vec!["f7".to_string()]);
        let km = Keymap::build_for(&o, false).unwrap();
        assert_eq!(
            km.lookup(KeyChord::parse("f7").unwrap()),
            Some(Action::Verify)
        );
        assert_eq!(km.lookup(KeyChord::parse("ctrl+r").unwrap()), None);

        o.insert("file.save".to_string(), vec!["f7".to_string()]);
        let errs = Keymap::build_for(&o, false).unwrap_err();
        assert!(matches!(errs[0], KeymapError::Conflict { .. }));

        let mut bad = BTreeMap::new();
        bad.insert("nope".to_string(), vec![]);
        bad.insert("file.save".to_string(), vec!["ctrl+zz".to_string()]);
        assert_eq!(Keymap::build(&bad).unwrap_err().len(), 2);
    }
}
