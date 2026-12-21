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
            // Pointer motion is coalesced: only the latest position is sent,
            // and only once the burst pauses or another event arrives, so a
            // stream of moves never delays a click or forces extra frames.
            let mut moved: Option<event::Event> = None;
            let send = |ev| tx.send(AppEvent::Term(ev)).is_ok();
            while !ctl.stop.load(Ordering::Relaxed) {
                if ctl.paused.load(Ordering::Relaxed) {
                    moved = None;
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
                let wait = if moved.is_some() { 12 } else { 50 };
                match event::poll(Duration::from_millis(wait)) {
                    Ok(true) => match event::read() {
                        Ok(event::Event::Key(key)) if !is_press(&key) => continue,
                        Ok(ev @ event::Event::Mouse(m))
                            if m.kind == event::MouseEventKind::Moved =>
                        {
                            moved = Some(ev);
                        }
                        Ok(ev) => {
                            if let Some(m) = moved.take()
                                && !send(m)
                            {
                                break;
                            }
                            if !send(ev) {
                                break;
                            }
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(50)),
                    },
                    Ok(false) => {
                        if let Some(m) = moved.take()
                            && !send(m)
                        {
                            break;
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })
        .map(|_| ())
}
