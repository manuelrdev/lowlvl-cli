// SPDX-License-Identifier: Apache-2.0
use crate::{
    app::App,
    jobs::Intent,
    overlays::Overlay,
    widgets::{centered, popup_block},
    workspace::Content,
};
use lowlvl_core::{config::PlotMode, keymap::Action, theme::Slot};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M},
    layout::Rect,
    widgets::Paragraph,
};

pub const HELP: &str = "Ctrl+1..8 Workspaces · Esc Back · 2×Esc Home
Code Studio   Alt+1..9 tabs · Alt+W close · Alt+N new · Alt+O open · Alt+E examples
              Alt+S / Alt+F4 split · Alt+P plot · Alt+L link · Alt+F8 problems
              Ctrl+S save · Ctrl+R verify · Ctrl+U run
Serial        Alt+P pause · Alt+C clear · Alt+H hex · Alt+T time · Alt+B baud · Alt+D decode
Plotter       Alt+P pause · Alt+M mode · Alt+B baud · Alt+G grid · Alt+R reset · Alt+A cursor · Alt+D detach
Packages      Alt+I install · Alt+D remove · Alt+1/2/3 presets · Alt+F filter
Preferences   Alt+T themes · Alt+D doctor · Alt+U update · Alt+P plot · Alt+F search

";
pub(crate) enum Choice {
    Plot(usize),
    Run(Intent, usize, Vec<String>),
}
impl App {
    pub(crate) fn editor_tabs(&self) -> Vec<usize> {
        self.ws
            .windows()
            .iter()
            .enumerate()
            .filter_map(|(i, w)| matches!(w.content, Content::Editor(_)).then_some(i))
            .collect()
    }
    pub(crate) fn code_split(&self) -> bool {
        self.config.studio.split && self.desk.inline.is_none() && self.editor_tabs().len() > 1
    }
    pub(crate) fn section_hint(&self) -> Option<&'static str> {
        Some(match self.tab_number() {
            2 => "Alt+1..9 Tabs · Alt+W Close · Alt+P Plot · Alt+F8 Problems",
            3 => "Alt+P Pause · Alt+C Clear · Alt+H Hex · Alt+T Time · Alt+B Baud · Alt+D Decode",
            4 => {
                "Alt+P Pause · Alt+M Mode · Alt+G Grid · Alt+R Reset · Alt+A/B Cursors · Alt+D Detach"
            }
            5 => "Tab Libraries ↔ Packages · Enter Install · D Remove · / Search · Y/N Confirm",
            6 => "Alt+T Themes · Alt+D Doctor · Alt+U Update · Alt+P Plot · Alt+F Search",
            _ => return None,
        })
    }
    pub(crate) fn section_key(&mut self, k: &KeyEvent) -> bool {
        if let Some(mut choice) = self.desk.choice.take() {
            let count = match choice {
                Choice::Plot(_) => 2,
                Choice::Run(..) => self.editor_tabs().len(),
            };
            let sel = match &mut choice {
                Choice::Plot(s) | Choice::Run(_, s, _) => s,
            };
            if count == 0 {
                return true;
            }
            match k.code {
                K::Esc => {
                    self.desk.last_escape = Some(std::time::Instant::now());
                    return true;
                }
                K::Up => *sel = (*sel + count - 1) % count,
                K::Down => *sel = (*sel + 1) % count,
                K::Enter | K::Char('1'..='9') => {
                    let i = if let K::Char(c) = k.code {
                        (c as u8 - b'1') as usize
                    } else {
                        *sel
                    };
                    if i < count {
                        match choice {
                            Choice::Plot(_) if i == 0 => self.split_plot(),
                            Choice::Plot(_) => self.detach_plot(),
                            Choice::Run(intent, _, _) => {
                                self.ws.focus(self.editor_tabs()[i] + 1);
                                self.build_selected(intent);
                            }
                        }
                        return true;
                    }
                }
                _ => {}
            }
            self.desk.choice = Some(choice);
            return true;
        }
        let solo = self.desk.standalone.is_some();
        if solo
            && (k.code == K::Esc
                || k.modifiers == M::CONTROL && matches!(k.code, K::Char('q' | 'c')))
        {
            self.quit = true;
            return true;
        }
        if !matches!(
            self.overlays.last(),
            None | Some(Overlay::Packages | Overlay::Rtos | Overlay::Prefs { .. })
        ) {
            return false;
        }
        if !solo
            && k.modifiers == M::CONTROL
            && let K::Char(c @ '1'..='8') = k.code
        {
            self.workspace_tab(c as u8 - b'0');
            return true;
        }
        if k.modifiers != M::ALT {
            if solo {
                self.plot_key(k);
            }
            return solo;
        }
        let key = match k.code {
            K::Char(c) => c.to_ascii_lowercase(),
            K::F(4) if !solo => 's',
            K::F(8) if !solo => '!',
            _ => return solo,
        };
        match self.overlays.last() {
            Some(Overlay::Packages) if self.tab_number() == 5 => {
                if !"id12sepf".contains(key) {
                    return false;
                }
                self.desk.packages.leave_search();
                self.key_click(K::Char(if key == 'f' { '/' } else { key }));
                return true;
            }
            Some(Overlay::Prefs { .. }) => {
                match key {
                    'f' => self.key_click(K::Char('/')),
                    'p' => {
                        self.overlays.pop();
                        self.settings(2);
                    }
                    't' => self.dispatch(Action::ThemePicker),
                    'd' | 'u' => {
                        self.overlays.pop();
                        self.dispatch(if key == 'd' {
                            Action::Doctor
                        } else {
                            Action::CheckUpdates
                        });
                    }
                    _ => return false,
                }
                return true;
            }
            Some(_) => return false,
            None => {}
        }
        if matches!(key, 'a' | 'b')
            && self.config.plotter_mode == PlotMode::Advanced
            && self.config.studio.cursors
            && let Some(port) = self.desk.inline.clone()
            && let Some(i) = self.ws.index_of(&crate::workspace::WindowKey::Plot(port))
            && let Content::Plot(p) = &mut self.ws.windows_mut()[i].content
        {
            p.scope_key(K::Char(key), &self.config.studio);
            return true;
        }
        match &mut self.ws.active_mut().content {
            Content::Editor(_) | Content::Home => match key {
                'n' => self.dispatch(Action::NewSketch),
                'o' => self.dispatch(Action::Open),
                'e' => self.dispatch(Action::OpenExample),
                _ if !matches!(self.ws.active().content, Content::Editor(_)) => return false,
                '1'..='9' => {
                    if let Some(i) = self.editor_tabs().get((key as u8 - b'1') as usize) {
                        self.ws.focus(i + 1);
                        self.switch_context();
                    }
                }
                'w' => self.dispatch(Action::CloseWindow),
                's' => self.key_click(K::F(4)),
                'p' => self.plot_prompt(),
                'l' => {
                    if self.code_split() {
                        self.link_action('l');
                    }
                }
                '!' => self.dispatch(Action::ToggleDiagnosticsDrawer),
                _ => return false,
            },
            Content::Serial(v) => match key {
                'p' => v.paused = !v.paused,
                'c' => v.clear(),
                'h' => v.filters.hexlify = !v.filters.hexlify,
                't' => v.filters.time = !v.filters.time,
                'd' => v.filters.esp_decoder = !v.filters.esp_decoder,
                'b' => {
                    let port = v.port.clone();
                    // garbled data: jump straight to the suggested rate
                    let baud = if v.garbled() {
                        v.suggest
                    } else {
                        lowlvl_core::serial::baud::cycle_plotter_baud(v.baud, false)
                    };
                    self.set_baud(&port, &baud.to_string());
                }
                _ => return false,
            },
            Content::Plot(v) => match key {
                'p' => v.paused = !v.paused,
                'm' => self.toggle_plot_mode(),
                'b' if !v.garbled()
                    && self.config.plotter_mode == PlotMode::Advanced
                    && self.config.studio.cursors =>
                {
                    v.scope_key(K::Char('b'), &self.config.studio)
                }
                'b' => {
                    let (port, garbled, suggest) = (v.port.clone(), v.garbled(), v.suggest);
                    if port != crate::views::serial::HOST {
                        self.baud_action(&port, garbled, suggest);
                    }
                }
                'g' | 'a' | 'r' => {
                    if key == 'r' && self.config.plotter_mode == PlotMode::Minimal {
                        v.data.set_capacity(512);
                    } else {
                        self.config.plotter_mode = PlotMode::Advanced;
                        v.scope_key(K::Char(key), &self.config.studio);
                    }
                }
                'd' if !solo => self.detach_plot(),
                _ => return solo,
            },
            _ => return false,
        }
        true
    }
    pub(crate) fn plot_prompt(&mut self) {
        if self.desk.inline.is_none() && !self.plot_available() {
            self.no_board(crate::noboard::BoardTool::PlotPrompt);
            return;
        }
        if self.desk.inline.take().is_none() {
            self.desk.choice = Some(Choice::Plot(0));
        }
    }
    fn split_plot(&mut self) {
        let id = self.ws.active().id;
        self.open_serial(true);
        if let Content::Plot(v) = &self.ws.active().content {
            self.desk.inline = Some(v.port.clone());
            self.config.studio.split = false;
            self.desk.bridge.disconnect();
            if let Some(i) = self.ws.windows().iter().position(|w| w.id == id) {
                self.ws.focus(i + 1);
            }
        }
    }
    pub(crate) fn draw_choice(&mut self, f: &mut Frame) {
        let Some(c) = &self.desk.choice else {
            return;
        };
        let (title, sel, rows) = match c {
            Choice::Plot(i) => (
                "Plotter",
                *i,
                vec![
                    "Split Plotter Here (Side-by-Side)".to_string(),
                    "Open Plotter in New Terminal Window (Multi-Monitor)".into(),
                ],
            ),
            Choice::Run(_, i, rows) => ("Select Tab to Compile / Upload", *i, rows.clone()),
        };
        let a = centered(
            f.area(),
            if rows.len() == 2 && matches!(c, Choice::Plot(_)) {
                60
            } else {
                104
            },
            rows.len() as u16 + 2,
        );
        let b = popup_block(title, &self.pal).title_bottom(" ↑↓ Enter select · Esc cancel ");
        let inner = b.inner(a);
        self.desk.choice_area = inner;
        crate::hover::modal(f, a);
        f.render_widget(b, a);
        for (i, s) in rows.iter().take(inner.height as usize).enumerate() {
            let style = if i == sel {
                self.pal
                    .bg(Slot::UiSelectionBg)
                    .patch(self.pal.fg(Slot::UiAccent))
            } else {
                self.pal.base()
            };
            f.render_widget(
                Paragraph::new(format!(" [{}] {s}", i + 1)).style(style),
                Rect::new(inner.x, inner.y + i as u16, inner.width, 1),
            );
        }
    }
}

impl App {
    pub(crate) fn target_rows(&self) -> Vec<String> {
        self.editor_tabs()
            .into_iter()
            .map(|i| {
                let w = &self.ws.windows()[i];
                let path = w.content_path();
                let board = path
                    .as_ref()
                    .and_then(|p| lowlvl_engine::project::Project::detect(p).ok())
                    .and_then(|(p, _)| p.env(None))
                    .and_then(|(_, e)| e.fqbn)
                    .or_else(|| self.monitor_port().and_then(|p| self.board_target(&p)))
                    .unwrap_or_else(|| "auto".into());
                format!(
                    "{}   ·   {}   ·   {}",
                    w.content.title(),
                    board,
                    path.map_or_else(|| "in memory".into(), |p| p.display().to_string())
                )
            })
            .collect()
    }
}
