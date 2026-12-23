// SPDX-License-Identifier: Apache-2.0
//! Serial, Plotter and Upload need a connected board. Without one they are
//! dimmed and open a small prompt instead of an empty screen.

use crate::style::Palette;
use lowlvl_core::keymap::Action;
use lowlvl_core::theme::Slot;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::app::App;
use crate::overlays::Overlay;
use crate::workspace::Content;

/// The tool the user asked for when no board was connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardTool {
    Serial,
    Plotter,
    /// Code Studio's split or companion plotter.
    PlotPrompt,
    Upload,
}

pub const TITLE: &str = "No Board Connected";
const WIDTH: u16 = 64;
/// Button labels and their key, in display order.
const BUTTONS: [(&str, char); 3] = [
    ("[R] Rescan Ports", 'r'),
    ("[B] Boards Manager", 'b'),
    ("[Esc] Close", '\u{1b}'),
];

/// Text shown under the body after a rescan that found nothing.
const STILL_NONE: &str = "Still no board. Try another cable or USB port.";

impl App {
    /// A board is plugged in. With port detection turned off this cannot be
    /// known, so nothing is blocked.
    pub(crate) fn board_present(&self) -> bool {
        !self.config.studio.detect
            || self
                .ports
                .iter()
                .any(lowlvl_engine::serial::PortInfo::is_board)
            || self
                .selected_port
                .as_ref()
                .is_some_and(|s| self.ports.iter().any(|p| &p.name == s))
    }

    /// The plotter can also draw a local program's output or RTT data.
    pub(crate) fn plot_available(&self) -> bool {
        self.board_present()
            || matches!(self.config.studio.source.as_str(), "Host stdout" | "RTT")
            || self.host_plot.is_some()
            || self
                .ws
                .index_of(&crate::workspace::WindowKey::Plot(
                    crate::views::serial::HOST.into(),
                ))
                .is_some()
            || self
                .job
                .as_ref()
                .is_some_and(|j| j.window == crate::workspace::WindowKey::Output("Run".into()))
    }

    /// Run uploads to a board for sketches; local C/C++ programs run here.
    pub(crate) fn run_needs_board(&self) -> bool {
        let Content::Editor(e) = &self.ws.active().content else {
            return true;
        };
        if e.is_example_preview {
            return true;
        }
        match e
            .path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|x| x.to_str())
        {
            Some("ino" | "pde") | None => true,
            _ => self
                .project
                .as_ref()
                .and_then(|p| p.env(self.env_name.as_deref()))
                .is_some_and(|(_, env)| match env.kind {
                    // Native programs, simulators and cross builds (run over
                    // SSH or QEMU) never need a USB board.
                    lowlvl_core::manifest::EnvKind::Host
                    | lowlvl_core::manifest::EnvKind::Cmake => false,
                    lowlvl_core::manifest::EnvKind::West => !env
                        .board
                        .as_deref()
                        .is_some_and(lowlvl_core::project_mode::is_simulator_target),
                    _ => true,
                }),
        }
    }

    pub(crate) fn run_available(&self) -> bool {
        self.board_present() || !self.run_needs_board()
    }

    /// What to do next. Names the upload key in use now, not only the default.
    pub(crate) fn no_board_body(&self) -> String {
        let key = self
            .keymap
            .best_chord(Action::Upload, true)
            .map_or_else(|| "Run".into(), |c| c.to_string());
        format!(
            "Plug in a USB board with a data cable, or link lowlvl-sim, then press {}. Verify works without a board.",
            crate::keybindings::labels(key)
        )
    }

    pub(crate) fn no_board(&mut self, want: BoardTool) {
        self.overlays.push(Overlay::NoBoard { want, note: None });
    }

    /// Re-probe USB ports now instead of waiting for the next poll.
    fn rescan_ports(&mut self) {
        if !cfg!(test)
            && let Ok(p) = lowlvl_engine::serial::list_ports()
        {
            self.boards.retain_unchanged(&self.ports, &p);
            self.ports = p;
            self.ports_changed();
            self.board_ports_changed();
        }
    }

    fn open_tool(&mut self, want: BoardTool) {
        match want {
            BoardTool::Serial => self.open_serial(false),
            BoardTool::Plotter => self.open_serial(true),
            BoardTool::PlotPrompt => self.plot_prompt(),
            BoardTool::Upload => self.dispatch(Action::Upload),
        }
    }

    /// Key handling; returns the overlay to keep showing.
    pub(crate) fn no_board_key(
        &mut self,
        want: BoardTool,
        note: Option<String>,
        k: &KeyEvent,
    ) -> Option<Overlay> {
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') => None,
            KeyCode::Char('r' | 'R') | KeyCode::Enter => {
                self.rescan_ports();
                if self.board_present() {
                    self.overlays.clear();
                    self.open_tool(want);
                    None
                } else {
                    Some(Overlay::NoBoard {
                        want,
                        note: Some(STILL_NONE.into()),
                    })
                }
            }
            KeyCode::Char('b' | 'B') => {
                self.dispatch(Action::BoardsManager);
                None
            }
            _ => Some(Overlay::NoBoard { want, note }),
        }
    }

    /// The key a click at `x` on the button row stands for.
    pub(crate) fn no_board_click(&self, x: u16, y: u16) -> Option<KeyCode> {
        let note = matches!(
            self.overlays.last(),
            Some(Overlay::NoBoard { note: Some(_), .. })
        );
        let r = area(self.screen, &self.no_board_body(), note);
        if !r.contains((x, y).into()) {
            return None;
        }
        if y + 2 != r.bottom() {
            return (y < r.y).then_some(KeyCode::Esc);
        }
        let mut at = r.x + 2;
        for (label, key) in BUTTONS {
            let w = label.chars().count() as u16;
            if (at..at + w).contains(&x) {
                return Some(if key == '\u{1b}' {
                    KeyCode::Esc
                } else {
                    KeyCode::Char(key)
                });
            }
            at += w + 2;
        }
        None
    }
}

fn area(screen: Rect, body: &str, note: bool) -> Rect {
    let w = WIDTH.min(screen.width);
    let lines = wrapped(body, w.saturating_sub(4)) + u16::from(note);
    // Borders, body, a blank row and the buttons.
    crate::widgets::centered(screen, w, (lines + 4).min(screen.height))
}

/// Rows `text` takes when word-wrapped to `width` columns.
fn wrapped(text: &str, width: u16) -> u16 {
    let width = usize::from(width.max(1));
    let (mut rows, mut col) = (1u16, 0usize);
    for word in text.split_whitespace() {
        let n = word.chars().count();
        if col > 0 && col + 1 + n > width {
            rows += 1;
            col = n;
        } else {
            col += n + usize::from(col > 0);
        }
    }
    rows
}

/// Style for a control that needs a board while none is connected.
pub fn unavailable(pal: &Palette) -> Style {
    pal.fg(Slot::UiMuted).add_modifier(Modifier::DIM)
}

pub fn render(f: &mut Frame, screen: Rect, pal: &Palette, body: &str, note: Option<&str>) {
    let r = area(screen, body, note.is_some());
    crate::hover::modal(f, r);
    let block = crate::widgets::popup_block(TITLE, pal);
    let inner = block.inner(r);
    f.render_widget(block, r);
    let mut text = vec![Line::styled(body.to_string(), pal.fg(Slot::UiFg))];
    if let Some(n) = note {
        text.push(Line::styled(n.to_string(), pal.fg(Slot::DiagWarning)));
    }
    let body = Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        height: inner.height.saturating_sub(2),
        ..inner
    };
    f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), body);
    let mut spans = vec![Span::raw(" ")];
    for (i, (label, _)) in BUTTONS.iter().enumerate() {
        let style = if i == 0 {
            pal.selected(pal.fg(Slot::UiAccent))
        } else {
            pal.bg(Slot::UiBgElev).patch(pal.fg(Slot::UiAccent))
        };
        spans.push(Span::styled(*label, style));
        spans.push(Span::raw("  "));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)),
        Rect::new(inner.x, r.bottom() - 2, inner.width, 1),
    );
}
