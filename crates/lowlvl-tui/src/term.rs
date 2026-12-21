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
/// Whether lowlvl-cli wants mouse reports (restored after suspend).
static MOUSE: AtomicBool = AtomicBool::new(false);

/// Ask the terminal for mouse reports again. Safe to repeat: tools, resizes
/// and focus changes can reset terminal modes. On Windows this sets the
/// console mode to mouse + window input with extended flags, which turns
/// Quick Edit off (Quick Edit would otherwise turn clicks into selections
/// and freeze output while text is selected).
pub fn enable_mouse() -> io::Result<()> {
    let mut out = io::stdout();
    execute!(out, ratatui::crossterm::event::EnableMouseCapture)?;
    io::Write::flush(&mut out)?;
    MOUSE.store(true, Ordering::SeqCst);
    Ok(())
}

pub fn disable_mouse() -> io::Result<()> {
    MOUSE.store(false, Ordering::SeqCst);
    let mut out = io::stdout();
    execute!(out, ratatui::crossterm::event::DisableMouseCapture)?;
    io::Write::flush(&mut out)
}

pub fn mouse_enabled() -> bool {
    MOUSE.load(Ordering::SeqCst)
}
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub struct Tui {
    pub terminal: Terminal<Backend>,
    /// The terminal reports `Ctrl+1..9`, `Ctrl+Tab`, `Ctrl+Shift+<key>` reliably.
    pub enhanced_keys: bool,
}

/// Raw mode, then the alternate screen and mouse capture on the same
/// `stdout` handle, flushed at once so the first click is already ours.
fn setup(mouse: bool) -> io::Result<bool> {
    // Raw mode also turns off IXON flow control, so Ctrl+S / Ctrl+Q reach us.
    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen)?;
    if mouse {
        execute!(out, ratatui::crossterm::event::EnableMouseCapture)?;
        MOUSE.store(true, Ordering::SeqCst);
    }
    execute!(out, EnableBracketedPaste, cursor::Hide)?;
    io::Write::flush(&mut out)?;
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
    pub fn enter(mouse: bool) -> io::Result<Self> {
        let enhanced_keys = match setup(mouse) {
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
        let mouse = MOUSE.load(Ordering::SeqCst);
        restore();
        let result = f();
        setup(mouse)?;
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

/// `lowlvl-cli --debug-mouse`: capture the mouse exactly as the IDE does and
/// print every report, so a terminal that selects text instead of sending
/// clicks is easy to spot. Returns how many mouse reports arrived.
pub fn debug_mouse(seconds: u64) -> io::Result<usize> {
    use ratatui::crossterm::event::{self, Event, KeyCode};
    install_panic_hook();
    let _tui = Tui::enter(true)?;
    let mut out = io::stdout();
    let say = |out: &mut Stdout, row: u16, text: &str| -> io::Result<()> {
        execute!(
            out,
            cursor::MoveTo(0, row),
            ratatui::crossterm::terminal::Clear(
                ratatui::crossterm::terminal::ClearType::CurrentLine
            ),
            ratatui::crossterm::style::Print(text)
        )
    };
    say(
        &mut out,
        0,
        &format!(
            "lowlvl-cli --debug-mouse · {} · mouse capture ON · click, drag or scroll (q / Esc quits, {seconds} s)",
            crate::terminal_env::name()
        ),
    )?;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let mut seen = 0usize;
    while std::time::Instant::now() < end {
        if !event::poll(std::time::Duration::from_millis(100))? {
            continue;
        }
        match event::read()? {
            Event::Mouse(m) => {
                seen += 1;
                let row = 2 + (seen % 20) as u16;
                say(
                    &mut out,
                    row,
                    &format!(
                        "#{seen:<4} {:?} at column {}, row {}",
                        m.kind, m.column, m.row
                    ),
                )?;
            }
            Event::Key(k) if matches!(k.code, KeyCode::Char('q') | KeyCode::Esc) => break,
            Event::Resize(..) | Event::FocusGained => enable_mouse()?,
            _ => {}
        }
    }
    Ok(seen)
}
