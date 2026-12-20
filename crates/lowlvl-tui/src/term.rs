// SPDX-License-Identifier: Apache-2.0
//! Terminal setup/teardown. The terminal is restored by an RAII guard *and*
//! by the panic hook, so a crash can never leave PowerShell or a POSIX shell
//! in raw mode with a hidden cursor.

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{
    DisableBracketedPaste, EnableBracketedPaste, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
    supports_keyboard_enhancement,
};
use ratatui::crossterm::{cursor, execute};
use std::io::{self, Stdout};
use std::sync::atomic::{AtomicBool, Ordering};

pub type Backend = CrosstermBackend<Stdout>;

/// Whether keyboard enhancement flags were pushed (so restore pops them).
static KITTY_PUSHED: AtomicBool = AtomicBool::new(false);
static MOUSE: AtomicBool = AtomicBool::new(false);
pub fn enable_mouse() -> io::Result<()> {
    execute!(io::stdout(), ratatui::crossterm::event::EnableMouseCapture)?;
    MOUSE.store(true, Ordering::SeqCst);
    Ok(())
}
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub struct Tui {
    pub terminal: Terminal<Backend>,
    /// The terminal reports `Ctrl+1..9`, `Ctrl+Tab`, `Ctrl+Shift+<key>` reliably.
    pub enhanced_keys: bool,
}

fn setup() -> io::Result<bool> {
    // Raw mode also turns off IXON flow control, so Ctrl+S / Ctrl+Q reach us.
    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(
        out,
        EnterAlternateScreen,
        EnableBracketedPaste,
        cursor::Hide
    )?;
    let enhanced = matches!(supports_keyboard_enhancement(), Ok(true));
    if enhanced
        && execute!(
            out,
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                    | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS
            )
        )
        .is_ok()
    {
        KITTY_PUSHED.store(true, Ordering::SeqCst);
    }
    ACTIVE.store(true, Ordering::SeqCst);
    // Windows consoles deliver Ctrl+digit natively through INPUT_RECORDs.
    Ok(enhanced || cfg!(windows))
}

/// Restore the terminal. Safe to call any number of times, from any context.
pub fn restore() {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut out = io::stdout();
    let _ = std::io::Write::flush(&mut out);
    if MOUSE.load(Ordering::SeqCst) {
        let _ = execute!(out, ratatui::crossterm::event::DisableMouseCapture);
    }
    if KITTY_PUSHED.swap(false, Ordering::SeqCst) {
        let _ = execute!(out, PopKeyboardEnhancementFlags);
    }
    let _ = execute!(
        out,
        DisableBracketedPaste,
        LeaveAlternateScreen,
        cursor::Show
    );
    let _ = disable_raw_mode();
}

impl Tui {
    pub fn enter() -> io::Result<Self> {
        let enhanced_keys = match setup() {
            Ok(e) => e,
            Err(e) => {
                restore();
                return Err(e);
            }
        };
        let terminal =
            Terminal::new(CrosstermBackend::new(io::stdout())).inspect_err(|_| restore())?;
        Ok(Self {
            terminal,
            enhanced_keys,
        })
    }

    /// Leave the TUI, run `f` with a normal terminal (external editor,
    /// debugger), then come back and force a full redraw.
    pub fn suspend<T>(&mut self, f: impl FnOnce() -> T) -> io::Result<T> {
        restore();
        let result = f();
        setup()?;
        if MOUSE.load(Ordering::SeqCst) {
            enable_mouse()?;
        }
        self.terminal.clear()?;
        Ok(result)
    }
}

impl Drop for Tui {
    fn drop(&mut self) {
        restore();
    }
}

/// Chain a panic hook that restores the terminal *before* the message prints.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        lowlvl_engine::process_registry::global().kill_all();
        restore();
        previous(info);
    }));
}
