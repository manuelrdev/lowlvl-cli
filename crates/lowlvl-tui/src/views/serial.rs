// SPDX-License-Identifier: Apache-2.0
//! Serial Monitor and Serial Plotter windows. Both are fed raw bytes by the
//! app (one port session can feed a monitor and a plotter at once).

use crate::editor::view::clip;
use crate::style::Palette;
use crate::widgets::LineInput;
use lowlvl_core::config::LineEnding;
use lowlvl_core::keymap::PRIMARY_MODIFIER;
use lowlvl_core::serial::esp_trace::{EspTraceDetector, Trace};
use lowlvl_core::serial::plot::PlotData;
use lowlvl_core::serial::{
    Filters, HexAssembler, LineAssembler, LineClass, classify, sanitize, time_prefix,
};
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Line as CLine};
use ratatui::widgets::{Block, Borders, Paragraph};
use std::collections::VecDeque;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rx(LineClass),
    /// Echo of what the user sent.
    Tx,
    /// lowlvl-cli's own notices (connect, decoded backtraces …).
    Note,
    NoteError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Connected,
    /// Closed by the user or for an upload; `true` = reconnect automatically.
    Disconnected {
        auto: bool,
    },
}

pub fn line_ending_label(le: LineEnding) -> &'static str {
    match le {
        LineEnding::None => "no line ending",
        LineEnding::Nl => "NL",
        LineEnding::Cr => "CR",
        LineEnding::Nlcr => "CR+NL",
    }
}

pub fn next_line_ending(le: LineEnding) -> LineEnding {
    match le {
        LineEnding::None => LineEnding::Nl,
        LineEnding::Nl => LineEnding::Cr,
        LineEnding::Cr => LineEnding::Nlcr,
        LineEnding::Nlcr => LineEnding::None,
    }
}

pub struct SerialView {
    pub port: String,
    pub baud: u32,
    pub warning: Option<u32>,
    pub link: Link,
    pub filters: Filters,
    pub line_ending: LineEnding,
    pub input: LineInput,
    pub scroll_back: usize,
    pub paused: bool,
    pub controls: Vec<(Rect, char)>,
    pub dropped: u64,
    pub rx_bytes: u64,
    lines: VecDeque<(String, Kind)>,
    max_lines: usize,
    assembler: LineAssembler,
    hex: HexAssembler,
    esp: EspTraceDetector,
    started: Instant,
    log: Option<(PathBuf, std::io::BufWriter<std::fs::File>)>,
    view_height: usize,
    history: Vec<String>,
    /// Position while browsing `history` with Up/Down, and the text typed before.
    browsing: Option<(usize, String)>,
}

/// Commands kept for Up/Down recall.
const HISTORY_MAX: usize = 100;

impl SerialView {
    pub fn new(
        port: &str,
        baud: u32,
        filters: Filters,
        line_ending: LineEnding,
        max_lines: usize,
    ) -> Self {
        Self {
            port: port.into(),
            baud,
            warning: None,
            link: Link::Disconnected { auto: false },
            filters,
            line_ending,
            input: LineInput::default(),
            scroll_back: 0,
            paused: false,
            controls: Vec::new(),
            dropped: 0,
            rx_bytes: 0,
            lines: VecDeque::new(),
            max_lines: max_lines.clamp(100, 2_000),
            assembler: LineAssembler::default(),
            hex: HexAssembler::default(),
            esp: EspTraceDetector::default(),
            started: Instant::now(),
            log: None,
            view_height: 10,
            history: Vec::new(),
            browsing: None,
        }
    }

    /// Record a sent command (consecutive duplicates and empty lines skipped).
    pub fn remember(&mut self, text: &str) {
        self.browsing = None;
        if text.is_empty() || self.history.last().is_some_and(|l| l == text) {
            return;
        }
        if self.history.len() == HISTORY_MAX {
            self.history.remove(0);
        }
        self.history.push(text.to_string());
    }

    /// Up: recall the previous command. Returns false when there is no history.
    pub fn history_prev(&mut self) -> bool {
        if self.history.is_empty() {
            return false;
        }
        let pos = match &self.browsing {
            None => {
                self.browsing = Some((self.history.len() - 1, self.input.text.clone()));
                self.history.len() - 1
            }
            Some((i, draft)) => {
                let i = i.saturating_sub(1);
                self.browsing = Some((i, draft.clone()));
                i
            }
        };
        self.input.set(self.history[pos].clone());
        true
    }

    /// Down: move towards the newest command, then back to the unsent draft.
    pub fn history_next(&mut self) -> bool {
        let Some((i, draft)) = self.browsing.take() else {
            return false;
        };
        if i + 1 < self.history.len() {
            self.browsing = Some((i + 1, draft));
            self.input.set(self.history[i + 1].clone());
        } else {
            self.input.set(draft);
        }
        true
    }

    pub fn title(&self) -> String {
        let short = self.port.rsplit(['/', '\\']).next().unwrap_or(&self.port);
        format!("Serial {short}")
    }

    /// Start (or stop) writing received lines to `path`.
    pub fn set_log(&mut self, path: Option<PathBuf>) -> Result<(), String> {
        if let Some((_, mut w)) = self.log.take() {
            let _ = w.flush();
        }
        if let Some(p) = path {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&p)
                .map_err(|e| format!("{}: {e}", p.display()))?;
            self.log = Some((p, std::io::BufWriter::new(f)));
        }
        Ok(())
    }

    pub fn log_path(&self) -> Option<&PathBuf> {
        self.log.as_ref().map(|(p, _)| p)
    }

    pub fn flush_log(&mut self) {
        if let Some((_, w)) = &mut self.log {
            let _ = w.flush();
        }
    }

    pub fn note(&mut self, text: impl Into<String>, error: bool) {
        let text = text.into();
        for l in text.lines() {
            self.push(
                sanitize(l, true),
                if error { Kind::NoteError } else { Kind::Note },
            );
        }
    }

    pub fn echo(&mut self, text: &str) {
        self.push(format!("→ {}", sanitize(text, true)), Kind::Tx);
    }

    fn push(&mut self, line: String, kind: Kind) {
        self.lines.push_back((line, kind));
        while self.lines.len() > self.max_lines {
            self.lines.pop_front();
        }
        if self.paused || self.scroll_back > 0 {
            self.scroll_back = (self.scroll_back + 1).min(self.lines.len());
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.assembler.clear();
        self.scroll_back = 0;
        self.hex.clear();
        self.dropped = 0;
    }

    pub fn clear_partial(&mut self) {
        self.assembler.clear();
    }
    pub fn reset_clock(&mut self) {
        self.started = Instant::now();
        self.hex.clear();
        self.assembler.clear();
    }

    /// Feed received bytes; returns crash traces worth decoding.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Trace> {
        self.rx_bytes += bytes.len() as u64;
        let mut traces = Vec::new();
        let elapsed = self.started.elapsed().as_millis() as u64;
        if self.filters.hexlify {
            for row in self.hex.feed(bytes) {
                self.push(row, Kind::Rx(LineClass::Normal));
            }
            // keep the line assembler in step for traces/logging
        }
        for raw in self.assembler.feed(bytes) {
            if let Some((_, w)) = &mut self.log {
                let _ = writeln!(w, "{}{}", time_prefix(elapsed), sanitize(&raw, true));
            }
            if self.filters.esp_decoder
                && let Some(t) = self.esp.feed_line(&raw)
            {
                traces.push(t);
            }
            if self.filters.hexlify {
                continue;
            }
            let clean = sanitize(&raw, self.filters.nocontrol);
            let class = if self.filters.colorize {
                classify(&clean)
            } else {
                LineClass::Normal
            };
            let text = if self.filters.time {
                format!("{}{clean}", time_prefix(elapsed))
            } else {
                clean
            };
            self.push(text, Kind::Rx(class));
        }
        traces
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn lines(&self) -> impl Iterator<Item = &(String, Kind)> {
        self.lines.iter()
    }

    pub fn page(&self) -> usize {
        self.view_height.saturating_sub(1).max(1)
    }

    pub fn scroll(&mut self, by: isize) {
        let max = self.lines.len().saturating_sub(1);
        self.scroll_back = (self.scroll_back as isize + by).clamp(0, max as isize) as usize;
    }

    fn style_for(kind: Kind, pal: &Palette) -> Style {
        match kind {
            Kind::Rx(LineClass::Error) | Kind::NoteError => pal.fg(Slot::DiagError),
            Kind::Rx(LineClass::Warning) => pal.fg(Slot::DiagWarning),
            Kind::Rx(LineClass::Info) => pal.fg(Slot::DiagInfo),
            Kind::Rx(LineClass::Debug) => pal.fg(Slot::UiMuted),
            Kind::Rx(LineClass::Normal) => pal.fg(Slot::UiFg),
            Kind::Tx => pal.fg(Slot::UiAccent),
            Kind::Note => pal.fg(Slot::UiMuted),
        }
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, pal: &Palette, focused: bool) {
        let base = pal.base();
        f.render_widget(Paragraph::new("").style(base), area);
        if area.height < 4 {
            return;
        }
        // header
        let (dot, dot_style) = match self.link {
            Link::Connected => ("●", pal.fg(Slot::DiagInfo)),
            Link::Disconnected { auto: true } => ("◌", pal.fg(Slot::DiagWarning)),
            Link::Disconnected { auto: false } => ("○", pal.fg(Slot::UiMuted)),
        };
        let mut info = format!(
            " {} @ {} baud · {} · {}",
            self.port,
            self.baud,
            line_ending_label(self.line_ending),
            if self.filters.names().is_empty() {
                "no filters".to_string()
            } else {
                self.filters.names().join(" ")
            }
        );
        match self.link {
            Link::Disconnected { auto: true } => info.push_str(" · waiting for the port…"),
            Link::Disconnected { auto: false } => {
                info.push_str(&format!(" · disconnected ({PRIMARY_MODIFIER}+K connects)"))
            }
            Link::Connected => {}
        }
        if self.log.is_some() {
            info.push_str(" · logging");
        }
        if self.scroll_back > 0 {
            info.push_str(" · scrolled (End follows)");
        }
        let mut spans = vec![
            Span::styled(format!(" {dot}"), dot_style),
            Span::styled(clip(&info, area.width as usize - 2), pal.fg(Slot::UiAccent)),
        ];
        if self.dropped > 0 {
            spans.push(Span::styled(
                format!("  ⚠ {} bytes dropped", self.dropped),
                pal.fg(Slot::DiagWarning),
            ));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(base),
            Rect { height: 1, ..area },
        );

        // body
        let body = Rect {
            y: area.y + 1,
            height: area.height - 3,
            ..area
        };
        let body = warning_row(f, body, pal, self.baud, self.warning);
        self.view_height = body.height as usize;
        let partial = if self.filters.hexlify {
            self.hex.partial()
        } else {
            sanitize(&self.assembler.partial(), self.filters.nocontrol)
        };
        let total = self.lines.len() + usize::from(!partial.is_empty() && self.scroll_back == 0);
        let h = body.height as usize;
        let end = total.saturating_sub(self.scroll_back);
        let start = end.saturating_sub(h);
        let w = body.width as usize;
        let mut rows: Vec<Line> = Vec::with_capacity(h);
        for i in start..end {
            if i < self.lines.len() {
                let (t, k) = &self.lines[i];
                rows.push(Line::from(Span::styled(
                    clip(t, w),
                    Self::style_for(*k, pal),
                )));
            } else {
                rows.push(Line::from(Span::styled(
                    clip(&partial, w),
                    pal.fg(Slot::UiFg),
                )));
            }
        }
        f.render_widget(Paragraph::new(rows).style(base), body);

        // input + hints
        let input_y = area.y + area.height - 2;
        let prompt = "› ";
        let st = if focused {
            pal.fg(Slot::UiFg)
        } else {
            pal.fg(Slot::UiMuted)
        };
        let shown = clip(&self.input.text, w.saturating_sub(3));
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(prompt, pal.fg(Slot::UiAccent)),
                Span::styled(shown, st),
            ]))
            .style(pal.bg(Slot::UiCursorLineBg)),
            Rect {
                y: input_y,
                height: 1,
                ..area
            },
        );
        if focused {
            let cx = area.x + 2 + self.input.cursor_col().min(w.saturating_sub(3)) as u16;
            f.set_cursor_position((cx, input_y));
        }
        self.controls.clear();
        let mut x = area.x;
        for (key, label) in [
            ('b', "[F3 Baud]"),
            ('n', "[F4 Ending]"),
            ('e', "[Time]"),
            ('x', "[Hex]"),
            ('p', if self.paused { "[Resume]" } else { "[Pause]" }),
            ('l', "[Clear]"),
            ('d', "[Log]"),
            ('k', "[Connect]"),
            ('s', "[Send]"),
        ] {
            let hit = Rect::new(x, input_y + 1, label.len() as u16, 1);
            if hit.right() > area.right() {
                break;
            }
            f.render_widget(Paragraph::new(label).style(pal.fg(Slot::UiAccent)), hit);
            self.controls.push((hit, key));
            x = hit.right() + 1;
        }
    }
}

pub const HOST: &str = "Host stdout";
pub struct PlotView {
    pub baud: u32,
    pub warning: Option<u32>,
    pub rate_button: Rect,
    pub mode_button: Rect,
    pub chart: Rect,
    pub channel_hits: Vec<Rect>,
    pub scope: super::scope::Scope,
    pub hidden: u16,
    pub port: String,
    pub data: PlotData,
    pub paused: bool,
    assembler: LineAssembler,
}

fn warning_row(
    f: &mut Frame,
    mut r: Rect,
    p: &Palette,
    baud: u32,
    suggestion: Option<u32>,
) -> Rect {
    if r.height > 0
        && let Some(rate) = suggestion
    {
        let alt = crate::keybindings::ALT_LABEL;
        let msg = if r.width >= 89 {
            format!(
                "⚠ Garbled serial data at {baud} baud — likely baud mismatch. [{alt}+B] Switch to {rate}"
            )
        } else {
            format!("⚠ Garbled @ {baud} · [{alt}+B] → {rate}")
        };
        f.render_widget(
            Paragraph::new(msg).style(p.fg(Slot::DiagWarning)),
            Rect { height: 1, ..r },
        );
        r.y += 1;
        r.height -= 1;
    }
    r
}
impl PlotView {
    pub fn clear_partial(&mut self) {
        self.assembler.clear();
    }
    pub fn reset_baud(&mut self, baud: u32) {
        self.baud = baud;
        self.warning = None;
        self.clear_partial();
    }
    pub fn draw(
        &mut self,
        f: &mut Frame,
        mut area: Rect,
        pal: &Palette,
        config: &lowlvl_core::config::Config,
        connected: bool,
    ) {
        let advanced = config.plotter_mode == lowlvl_core::config::PlotMode::Advanced;
        self.rate_button = Rect::default();
        self.mode_button = Rect::default();
        if self.port != HOST && self.port != "RTT" && area.height >= 6 {
            let alt = crate::keybindings::ALT_LABEL;
            let mode = if advanced { "Advanced" } else { "Minimal" };
            let rate = format!("[{alt}+B] Baud");
            let toggle = if area.width >= 68 {
                format!("[{alt}+M] Mode: {mode}")
            } else {
                format!("[{alt}+M] {mode}")
            };
            let mut right = area.right();
            for (label, hit) in [
                (toggle, &mut self.mode_button),
                (rate, &mut self.rate_button),
            ] {
                let width = label.len() as u16;
                if right.saturating_sub(area.x) < width + 16 {
                    continue;
                }
                right -= width;
                *hit = Rect::new(right, area.y, width, 1);
                f.render_widget(Paragraph::new(label).style(pal.fg(Slot::UiAccent)), *hit);
                right -= 1;
            }
            let dot = if connected { "●" } else { "○" };
            let suffix = format!(" @ {} baud", self.baud);
            let width = (right - area.x) as usize;
            let label = format!(
                "{dot} {}{suffix}",
                clip(&self.port, width.saturating_sub(2 + suffix.len()))
            );
            f.render_widget(
                Paragraph::new(label).style(pal.fg(Slot::UiAccent)),
                Rect::new(area.x, area.y, right - area.x, 1),
            );
            area.y += 1;
            area.height -= 1;
            area = warning_row(f, area, pal, self.baud, self.warning);
        }
        self.chart = area;
        if advanced {
            let studio = &config.studio;
            if self.data.capacity != studio.samples.clamp(16, 2048) {
                self.data.set_capacity(studio.samples.clamp(16, 2048));
            }
            if self.scope.preset != studio.trigger {
                self.scope.preset.clone_from(&studio.trigger);
                self.scope.trigger.clone_from(&self.scope.preset);
            }
            self.advanced(f, area, pal, studio);
        } else {
            self.scope.preset.clear();
            self.scope.trigger = "Auto".into();
            self.render(f, area, pal, connected);
        }
    }

    pub fn new(port: &str) -> Self {
        Self {
            port: port.into(),
            hidden: 0,
            baud: 115200,
            warning: None,
            rate_button: Rect::default(),
            mode_button: Rect::default(),
            chart: Rect::default(),
            channel_hits: Vec::new(),
            scope: Default::default(),
            data: PlotData::new(500),
            paused: false,
            assembler: LineAssembler::default(),
        }
    }

    pub fn title(&self) -> String {
        let short = self.port.rsplit(['/', '\\']).next().unwrap_or(&self.port);
        format!("Plot {short}")
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for line in self.assembler.feed(bytes) {
            if !self.paused
                && self.data.push_line(&line)
                && self.scope.trigger == "Single"
                && let Some(s) = self.data.series.first()
                && s.values.len() >= 2
                && self
                    .scope
                    .crossing(s.values[s.values.len() - 2], s.values[s.values.len() - 1])
            {
                self.paused = true;
            }
        }
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, pal: &Palette, connected: bool) {
        self.channel_hits.clear();
        let base = pal.base();
        f.render_widget(Paragraph::new("").style(base), area);
        if area.height < 5 || area.width < 20 {
            return;
        }
        let toolbar = pal.bg(Slot::UiBgAlt).patch(pal.fg(Slot::UiAccent));
        let pause = if self.paused {
            "[Space: Resume]"
        } else {
            "[Space: Pause]"
        };
        let w = area.width as usize;
        let title = clip(
            " [P Prefs] Unicode Braille Serial Plotter (2x4 Sub-Pixel)",
            w.saturating_sub(pause.len() + 1),
        );
        f.render_widget(
            Paragraph::new(format!(
                "{title}{}{pause} ",
                " ".repeat(w.saturating_sub(pause.len() + 1 + title.chars().count()))
            ))
            .style(toolbar.add_modifier(ratatui::style::Modifier::BOLD)),
            Rect { height: 1, ..area },
        );
        let mut spans = vec![];
        let bordered = area.height >= 12;
        let mut x = area.x;
        for (i, (name, v)) in self.data.latest().into_iter().enumerate() {
            let style = if self.hidden & (1 << i) != 0 {
                pal.fg(Slot::UiMuted)
            } else {
                Style::default().fg(pal.series(i))
            };
            let val = v.map_or("–".to_owned(), |v| {
                format!("{v:.3}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            });
            let pill = Span::styled(
                format!(
                    " [{}] {}: {} ",
                    i + 1,
                    clip(name, 18),
                    if self.hidden & (1 << i) != 0 {
                        "off"
                    } else {
                        &val
                    }
                ),
                style,
            );
            if bordered {
                let width = (pill.width() as u16 + 2).min(area.right().saturating_sub(x));
                if width < 5 {
                    break;
                }
                let border = Block::bordered()
                    .border_type(ratatui::widgets::BorderType::Rounded)
                    .border_style(style)
                    .style(toolbar);
                f.render_widget(
                    Paragraph::new(pill).block(border),
                    Rect::new(x, area.y + 1, width, 3),
                );
                self.channel_hits.push(Rect::new(x, area.y + 1, width, 3));
                x += width;
            } else {
                let width = pill.width() as u16;
                self.channel_hits.push(Rect::new(x, area.y + 1, width, 1));
                x = x.saturating_add(width);
                spans.push(pill);
            }
        }
        if !bordered {
            f.render_widget(
                Paragraph::new(Line::from(spans)).style(toolbar),
                Rect {
                    y: area.y + 1,
                    height: 1,
                    ..area
                },
            );
        }
        let header = if bordered { 4 } else { 2 };
        let panel = Rect {
            y: area.y + header,
            height: area.height - header - 1,
            ..area
        };
        let block = Block::bordered()
            .title(format!(
                " {} {} ",
                if connected { "●" } else { "○" },
                self.port
            ))
            .border_style(pal.border(true))
            .style(base);
        let plot = block.inner(panel);
        f.render_widget(block, panel);
        if plot.height == 0 {
            return;
        }
        let cap = self.data.capacity as f64;
        let Some((lo, hi)) = self.data.visible_bounds(self.hidden) else {
            let msg = if !self.data.series.is_empty() {
                "All traces hidden · press a channel number to show it"
            } else {
                "Waiting for numbers… print lines like `temp:21.5,hum:40` or `1 2 3` (Serial.println)"
            };
            f.render_widget(
                Paragraph::new(Span::styled(
                    clip(msg, plot.width as usize),
                    pal.fg(Slot::UiMuted),
                ))
                .style(base),
                plot,
            );
            self.footer(f, area, pal);
            return;
        };
        // y-axis labels on the left
        let label_w = 10u16;
        let labels = [
            (hi, 0),
            ((hi + lo) / 2.0, plot.height / 2),
            (lo, plot.height.saturating_sub(1)),
        ];
        for (v, dy) in labels {
            f.render_widget(
                Paragraph::new(Span::styled(format!("{:>9.3}", v), pal.fg(Slot::PlotAxis)))
                    .style(base),
                Rect {
                    x: plot.x,
                    y: plot.y + dy,
                    width: label_w,
                    height: 1,
                },
            );
        }
        let canvas_area = Rect {
            x: plot.x + label_w,
            width: plot.width.saturating_sub(label_w),
            ..plot
        };
        let series: Vec<(Vec<f64>, ratatui::style::Color)> = self
            .data
            .series
            .iter()
            .enumerate()
            .filter(|(i, _)| self.hidden & (1 << i) == 0)
            .map(|(i, s)| (s.values.iter().copied().collect(), pal.series(i)))
            .collect();
        let canvas = Canvas::default()
            .block(
                Block::default()
                    .borders(Borders::LEFT)
                    .border_style(pal.fg(Slot::PlotAxis)),
            )
            .marker(Marker::Braille)
            .background_color(pal.bg_color(Slot::UiBg))
            .x_bounds([0.0, cap - 1.0])
            .y_bounds([lo, hi])
            .paint(move |ctx| {
                for (vals, color) in &series {
                    // right-align so the newest sample is at the right edge
                    let off = cap - vals.len() as f64;
                    for (i, w) in vals.windows(2).enumerate() {
                        if w[0].is_finite() && w[1].is_finite() {
                            ctx.draw(&CLine {
                                x1: off + i as f64,
                                y1: w[0],
                                x2: off + i as f64 + 1.0,
                                y2: w[1],
                                color: *color,
                            });
                        }
                    }
                }
            });
        f.render_widget(canvas, canvas_area);
        self.footer(f, area, pal);
    }

    fn footer(&self, f: &mut Frame, area: Rect, pal: &Palette) {
        let left = format!(
            " {} samples · Auto-scale Y-Axis • up to 30 FPS",
            self.data.samples
        );
        let right = "Keys: [1/2/3] Toggle Traces • [Space] Pause/Resume • +/- zoom ";
        let pad =
            (area.width as usize).saturating_sub(left.chars().count() + right.chars().count());
        let hint = if pad > 0 {
            format!("{left}{}{right}", " ".repeat(pad))
        } else {
            format!(
                " {} samples • [1/2/3] Traces • Space Pause/Resume • +/- zoom • Esc Back",
                self.data.samples
            )
        };
        f.render_widget(
            Paragraph::new(Span::styled(
                clip(&hint, area.width as usize),
                pal.fg(Slot::UiMuted),
            ))
            .style(pal.base()),
            Rect {
                y: area.y + area.height - 1,
                height: 1,
                ..area
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_lines_filters_and_ring() {
        let (filters, _) = Filters::from_names(&["colorize", "esp_exception_decoder"]);
        let mut v = SerialView::new("/dev/cu.usbmodem1", 115_200, filters, LineEnding::Nl, 100);
        let traces =
            v.feed(b"boot ok\r\nE (12) app: failed\r\nBacktrace: 0x400d1234:0x3ffb0000\r\npart");
        assert_eq!(traces.len(), 1);
        let got: Vec<_> = v.lines().cloned().collect();
        assert_eq!(got[0], ("boot ok".into(), Kind::Rx(LineClass::Normal)));
        assert_eq!(got[1].1, Kind::Rx(LineClass::Error));
        for i in 0..300 {
            v.feed(format!("{i}\n").as_bytes());
        }
        assert_eq!(v.len(), 100, "ring keeps max_lines");
        v.feed(b"\x1b[31mred\x1b[0m\n");
        assert_eq!(v.lines().last().unwrap().0, "red");
    }

    #[test]
    fn hexlify_and_time() {
        let (filters, _) = Filters::from_names(&["hexlify"]);
        let mut v = SerialView::new("COM3", 9600, filters, LineEnding::Nl, 100);
        v.feed(b"0123456789abcdefXYZ");
        assert_eq!(v.len(), 1);
        assert!(v.lines().next().unwrap().0.starts_with("00000000  30 31"));
        let (filters, _) = Filters::from_names(&["time"]);
        let mut v = SerialView::new("COM3", 9600, filters, LineEnding::Nl, 100);
        v.feed(b"hi\n");
        assert!(v.lines().next().unwrap().0.starts_with("[     0."));
    }

    #[test]
    fn logging_writes_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("logs/serial.log");
        let mut v = SerialView::new("COM3", 9600, Filters::default(), LineEnding::Nl, 100);
        v.set_log(Some(p.clone())).unwrap();
        v.feed(b"one\ntwo\n");
        v.flush_log();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("one") && text.contains("two"));
    }

    fn screen(draw: impl FnOnce(&mut Frame)) -> String {
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        t.draw(draw).unwrap();
        let buf = t.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn pal() -> Palette {
        let reg = lowlvl_core::theme::ThemeRegistry::load(None);
        Palette::new(reg.resolve("Lowlvl Dark").0)
    }

    #[test]
    fn command_history_recall() {
        let mut v = SerialView::new("/dev/x", 9600, Filters::default(), LineEnding::Nl, 100);
        assert!(!v.history_prev());
        for cmd in ["AT", "AT", "", "AT+GMR", "reset"] {
            v.remember(cmd);
        }
        v.input.set("dra");
        assert!(v.history_prev());
        assert_eq!(v.input.text, "reset");
        v.history_prev();
        v.history_prev();
        assert_eq!(v.input.text, "AT");
        assert!(v.history_prev(), "stays on the oldest entry");
        assert_eq!(v.input.text, "AT");
        v.history_next();
        assert_eq!(v.input.text, "AT+GMR");
        v.history_next();
        v.history_next();
        assert_eq!(v.input.text, "dra", "back to the unsent draft");
        assert!(!v.history_next());
        for i in 0..150 {
            v.remember(&i.to_string());
        }
        assert_eq!(v.history.len(), HISTORY_MAX);
        assert_eq!(v.history[0], "50");
    }

    #[test]
    fn monitor_renders_data_partial_line_and_drops() {
        let (filters, _) = Filters::from_names(&["colorize"]);
        let mut v = SerialView::new("/dev/ttyACM0", 115_200, filters, LineEnding::Nl, 1000);
        v.link = Link::Connected;
        v.feed(b"temp=21.5\r\nE (5) wifi: fail\r\n> ");
        v.dropped = 4096;
        let pal = pal();
        let s = screen(|f| v.render(f, f.area(), &pal, true));
        assert!(s.contains("● /dev/ttyACM0 @ 115200"), "{s}");
        assert!(s.contains("temp=21.5"));
        assert!(s.contains("E (5) wifi: fail"));
        assert!(
            s.lines()
                .any(|l| l.trim_end() == "> " || l.trim_end() == ">"),
            "partial prompt line shown:\n{s}"
        );
        assert!(s.contains("4096 bytes dropped"));
    }

    #[test]
    fn live_headers_and_modes() {
        let mut p = PlotView::new("COM7");
        p.baud = 921600;
        p.warning = Some(115200);
        for i in 0..100 {
            let x = f64::from(i) / 10.;
            p.feed(format!("sin:{} cos:{}\r\n", x.sin(), x.cos()).as_bytes());
        }
        for plotter_mode in [
            lowlvl_core::config::PlotMode::Minimal,
            lowlvl_core::config::PlotMode::Advanced,
        ] {
            let cfg = lowlvl_core::config::Config {
                plotter_mode,
                ..Default::default()
            };
            let s = screen(|f| p.draw(f, f.area(), &pal(), &cfg, true));
            assert!(
                s.contains("COM7 @ 921600 baud")
                    && s.contains("Garbled")
                    && s.contains("115200")
                    && s.contains("sin")
                    && s.contains("cos"),
                "{s}"
            );
            assert!(
                s.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)),
                "{s}"
            );
            assert!(p.rate_button.width > 0 && p.mode_button.width > 0);
        }
    }
    #[test]
    fn plotter_draws_series_and_legend() {
        let mut p = PlotView::new("COM7");
        for i in 0..200 {
            let x = f64::from(i) / 10.0;
            p.feed(format!("sin:{:.3},cos:{:.3}\n", x.sin(), x.cos()).as_bytes());
        }
        let pal = pal();
        let s = screen(|f| p.render(f, f.area(), &pal, true));
        assert!(s.contains("sin") && s.contains("cos"), "{s}");
        assert!(
            s.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)),
            "braille plot drawn:\n{s}"
        );
        assert!(s.contains("200 samples"));
    }

    #[test]
    fn hidden_channels_are_excluded_from_scaling() {
        let mut p = PlotView::new("host");
        p.feed(b"x=1 y=200\nx=2 y=300\n");
        assert!(p.data.visible_bounds(2).unwrap().1 < 3.);
        assert!(p.data.visible_bounds(3).is_none());
    }
    #[test]
    fn plot_feed_and_pause() {
        let mut p = PlotView::new("COM3");
        p.feed(b"a:1 b:2\na:2 b:3\n");
        assert_eq!(p.data.series.len(), 2);
        p.paused = true;
        p.feed(b"a:9\n");
        assert_eq!(p.data.series[0].values.len(), 2);
        assert_eq!(next_line_ending(LineEnding::Nlcr), LineEnding::None);
    }
}
