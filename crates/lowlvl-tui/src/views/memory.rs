// SPDX-License-Identifier: Apache-2.0
//! Firmware Memory Inspector: Flash/RAM usage bars, sections, and the
//! largest functions and variables (filterable).

use crate::editor::view::clip;
use crate::style::Palette;
use crate::widgets::{LineInput, fuzzy_score};
use lowlvl_core::memory::{Region, SymbolKind, percent};
use lowlvl_core::theme::Slot;
use lowlvl_engine::memory::MemoryReport;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// Board limits as reported by arduino-cli (`text` = flash, `data` = RAM).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    pub flash_used: Option<u64>,
    pub flash_max: Option<u64>,
    pub ram_used: Option<u64>,
    pub ram_max: Option<u64>,
}

pub struct MemoryView {
    pub report: MemoryReport,
    pub limits: Limits,
    pub filter: LineInput,
    pub sel: usize,
    pub show_sections: bool,
}

pub fn fmt_bytes(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl MemoryView {
    pub fn new(report: MemoryReport, limits: Limits) -> Self {
        Self {
            report,
            limits,
            filter: LineInput::default(),
            sel: 0,
            show_sections: false,
        }
    }

    pub fn filtered(&self) -> Vec<usize> {
        let q = self.filter.text.trim();
        self.report
            .symbols
            .iter()
            .enumerate()
            .filter(|(_, s)| q.is_empty() || fuzzy_score(q, &s.name).is_some())
            .map(|(i, _)| i)
            .collect()
    }

    fn bar(
        &self,
        f: &mut Frame,
        area: Rect,
        pal: &Palette,
        label: &str,
        used: u64,
        max: Option<u64>,
    ) {
        let pct = max.and_then(|m| percent(used, m));
        let width = area.width.saturating_sub(48).clamp(10, 60) as usize;
        let filled = pct.map_or(0, |p| {
            ((p / 100.0) * width as f64)
                .round()
                .clamp(0.0, width as f64) as usize
        });
        let color = match pct {
            Some(p) if p >= 90.0 => pal.fg(Slot::DiagError),
            Some(p) if p >= 75.0 => pal.fg(Slot::DiagWarning),
            _ => pal.fg(Slot::UiAccent),
        };
        let text = match (max, pct) {
            (Some(m), Some(p)) => {
                format!(" {} / {} bytes ({p:.1}%)", fmt_bytes(used), fmt_bytes(m))
            }
            _ => format!(
                " {} bytes (board limit unknown — Verify with arduino-cli to see it)",
                fmt_bytes(used)
            ),
        };
        let line = Line::from(vec![
            Span::styled(format!(" {label:<6}"), pal.fg(Slot::UiFg)),
            Span::styled("█".repeat(filled), color),
            Span::styled("░".repeat(width - filled), pal.fg(Slot::UiMuted)),
            Span::styled(text, pal.fg(Slot::UiFg)),
        ]);
        f.render_widget(Paragraph::new(line).style(pal.base()), area);
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, pal: &Palette, focused: bool) {
        let border = ratatui::widgets::Block::bordered()
            .border_style(pal.border(focused))
            .title_style(pal.title(focused))
            .title(" Firmware Memory Inspector ");
        let inside = border.inner(area);
        f.render_widget(border, area);
        let area = inside;
        let base = pal.base();
        f.render_widget(Paragraph::new("").style(base), area);
        if area.height < 8 {
            return;
        }
        let w = area.width as usize;
        let head = format!(
            " {} · {} · {}",
            self.report.elf.display(),
            self.report.machine.label(),
            self.report.tools
        );
        f.render_widget(
            Paragraph::new(Span::styled(clip(&head, w), pal.fg(Slot::UiMuted))).style(base),
            Rect { height: 1, ..area },
        );
        let flash = self.limits.flash_used.unwrap_or(self.report.usage.flash);
        let ram = self.limits.ram_used.unwrap_or(self.report.usage.ram);
        self.bar(
            f,
            Rect {
                y: area.y + 2,
                height: 1,
                ..area
            },
            pal,
            "Flash",
            flash,
            self.limits.flash_max,
        );
        self.bar(
            f,
            Rect {
                y: area.y + 3,
                height: 1,
                ..area
            },
            pal,
            "RAM",
            ram,
            self.limits.ram_max,
        );
        if let Some(m) = self.limits.ram_max
            && ram <= m
        {
            let free = format!(
                "        {} bytes left for local variables and the heap",
                fmt_bytes(m - ram)
            );
            f.render_widget(
                Paragraph::new(Span::styled(clip(&free, w), pal.fg(Slot::UiMuted))).style(base),
                Rect {
                    y: area.y + 4,
                    height: 1,
                    ..area
                },
            );
        }
        let list = Rect {
            y: area.y + 6,
            height: area.height.saturating_sub(8),
            ..area
        };
        let mut rows: Vec<Line> = Vec::new();
        if self.show_sections {
            rows.push(Line::from(Span::styled(
                format!(
                    " {:<28} {:>12} {:>12}  region",
                    "section", "size", "address"
                ),
                pal.fg(Slot::PlotLabel),
            )));
            for s in self
                .report
                .sections
                .iter()
                .filter(|s| s.size > 0)
                .skip(self.sel)
                .take(list.height.saturating_sub(1) as usize)
            {
                let region = match s.region {
                    Region::Flash => "flash",
                    Region::Ram => "RAM",
                    Region::Both => "flash + RAM",
                    Region::Eeprom => "EEPROM",
                    Region::Other => "—",
                };
                let st = if s.region == Region::Other {
                    pal.fg(Slot::UiMuted)
                } else {
                    pal.fg(Slot::UiFg)
                };
                rows.push(Line::from(Span::styled(
                    clip(
                        &format!(
                            " {:<28} {:>12} {:>#12x}  {region}",
                            s.name,
                            fmt_bytes(s.size),
                            s.addr
                        ),
                        w,
                    ),
                    st,
                )));
            }
        } else {
            let idx = self.filtered();
            self.sel = self.sel.min(idx.len().saturating_sub(1));
            let filter = if self.filter.text.is_empty() {
                "type to filter".into()
            } else {
                self.filter.text.clone()
            };
            rows.push(Line::from(vec![
                Span::styled(
                    format!(" {:>10}  {:<6} ", "size", "kind"),
                    pal.fg(Slot::PlotLabel),
                ),
                Span::styled(
                    format!(
                        "symbol  ({} of {}) · filter: {filter}",
                        idx.len(),
                        self.report.symbols.len()
                    ),
                    pal.fg(Slot::PlotLabel),
                ),
            ]));
            let h = list.height.saturating_sub(1) as usize;
            let start = self.sel.saturating_sub(h.saturating_sub(1));
            for (row, &i) in idx.iter().enumerate().skip(start).take(h) {
                let s = &self.report.symbols[i];
                let kind = match s.kind {
                    SymbolKind::Code => "code",
                    SymbolKind::Data => "RAM",
                    SymbolKind::ReadOnly => "const",
                    SymbolKind::Other => "other",
                };
                let active = row == self.sel;
                let st = pal.row(active && focused, pal.fg(Slot::UiFg));
                rows.push(Line::from(Span::styled(
                    clip(
                        &format!(
                            "{}{:>9}  {kind:<6} {}",
                            crate::widgets::mark(active),
                            fmt_bytes(s.size),
                            s.name
                        ),
                        w,
                    ),
                    st,
                )));
            }
            if idx.is_empty() {
                rows.push(Line::from(Span::styled(
                    " no symbols (stripped binary, or nm not found)",
                    pal.fg(Slot::UiMuted),
                )));
            }
        }
        f.render_widget(Paragraph::new(rows).style(base), list);
        let hint = " Tab sections/symbols · ↑/↓ PgUp/PgDn · type to filter · Esc clear filter";
        f.render_widget(
            Paragraph::new(Span::styled(clip(hint, w), pal.fg(Slot::UiMuted))).style(base),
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
    fn byte_formatting() {
        assert_eq!(fmt_bytes(0), "0");
        assert_eq!(fmt_bytes(999), "999");
        assert_eq!(fmt_bytes(32_256), "32,256");
        assert_eq!(fmt_bytes(1_310_720), "1,310,720");
    }
}
