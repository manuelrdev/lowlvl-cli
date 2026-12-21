// SPDX-License-Identifier: Apache-2.0
//! Terminal input: a dedicated reader thread and terminal events.

pub use crate::keybindings::*;
use crate::msg::AppEvent;
use ratatui::crossterm::event;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

/// Shared switches for the reader thread.
#[derive(Clone, Default)]
pub struct InputControl {
    /// While set, the thread stops reading (an external program owns the TTY).
    pub paused: Arc<AtomicBool>,
    pub stop: Arc<AtomicBool>,
}

/// Blocking reads happen on their own thread so the async loop never stalls.
pub fn spawn_reader(tx: UnboundedSender<AppEvent>, ctl: InputControl) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("lowlvl-input".into())
        .spawn(move || {
            while !ctl.stop.load(Ordering::Relaxed) {
                if ctl.paused.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
                match event::poll(Duration::from_millis(50)) {
                    Ok(true) => match event::read() {
                        Ok(event::Event::Key(key)) if !is_press(&key) => continue,
                        // Bare pointer motion (any-event tracking) drives nothing, but a
                        // stream of it forced a redraw per move and delayed real clicks.
                        Ok(event::Event::Mouse(m)) if m.kind == event::MouseEventKind::Moved => {
                            continue;
                        }
                        Ok(ev) => {
                            if tx.send(AppEvent::Term(ev)).is_err() {
                                break;
                            }
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(50)),
                    },
                    Ok(false) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })
        .map(|_| ())
}
