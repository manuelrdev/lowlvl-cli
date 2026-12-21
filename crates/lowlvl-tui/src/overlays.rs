// SPDX-License-Identifier: Apache-2.0
//! Modal overlays: command palette, theme picker (live preview), prompts,
//! confirmations, pickers, preferences, theme creator, completion and info.
//! Key handling lives in `app.rs`; this module holds state and drawing.

use crate::editor::view::{clip, display_width};
use crate::style::Palette;
use crate::widgets::{LineInput, ListPopup, centered, popup_block};
use lowlvl_core::lex::{LexState, tokenize_line};
use lowlvl_core::theme::{Slot, Theme};
use lowlvl_engine::lsp::CompletionItem;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Points};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptKind {
    NewProject,
    NewFile,
    Open,
    GotoLine,
    ImportPio,
    ThemeDownload,
    Programmer {
        burn: bool,
    },
    /// New Project wizard: CMake project name for this standard.
    NewCmake {
        std: String,
    },
    /// New Project wizard: RTOS project name for this OS and catalog board.
    NewRtos {
        os: lowlvl_core::project_mode::RtosKind,
        board: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmKind {
    CloseDirty(u64),
    QuitDirty,
    BurnBootloader {
        programmer: String,
    },
    ImportPio(std::path::PathBuf),
    InstallUpdate(Box<lowlvl_engine::updater::Release>),
    DoctorInstall(Box<lowlvl_engine::doctor::InstallPlan>),
    DoctorUninstall(String),
    /// No board in My Boards uses this platform any more.
    UninstallPlatform(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerKind {
    Board,
    Port,
    Env,
    /// Baud rate for an open serial port.
    Baud(String),
    /// Project mode badge.
    Mode,
    /// New Project wizard steps.
    NewKind,
    NewStd,
    NewRtos,
    NewBoard(lowlvl_core::project_mode::RtosKind),
}

pub struct CreatorState {
    pub theme: Theme,
    pub name: LineInput,
    /// 0 = name row, then one row per slot.
    pub sel: usize,
    pub editing: Option<LineInput>,
    pub error: Option<String>,
}

pub enum Overlay {
    /// A connected board has updates; `sel` selects Yes or No.
    BoardUpdate {
        check: lowlvl_engine::boards::BoardCheck,
        sel: usize,
    },
    Palette {
        input: LineInput,
        sel: usize,
    },
    ThemePicker {
        sel: usize,
        first_run: bool,
        previous: String,
        custom: Option<Box<CustomColors>>,
    },
    Prompt {
        title: String,
        input: LineInput,
        kind: PromptKind,
        hint: String,
    },
    Confirm {
        title: String,
        body: String,
        kind: ConfirmKind,
    },
    Picker {
        title: String,
        input: LineInput,
        items: Vec<(String, String, String)>,
        sel: usize,
        kind: PickerKind,
    },
    Packages,
    /// RTOS Manager and C/C++ toolchain (state in `Desk::rtos`).
    Rtos,
    Prefs {
        sel: usize,
    },
    Creator(Box<CreatorState>),
    Completion {
        items: Vec<CompletionItem>,
        sel: usize,
        prefix: String,
    },
    Info {
        title: String,
        text: String,
        scroll: u16,
    },
    /// One-time "What's New" after an update.
    Changelog {
        scroll: u16,
    },
    /// `[Y] Yes, Install | [N] No, Cancel` before any download.
    Install {
        title: String,
        body: Vec<(String, String)>,
        then: crate::install::InstallThen,
    },
    /// Preferences > Storage & Cleanup (state in `Desk::storage`).
    Storage,
    /// Serial, Plotter or Upload was requested without a connected board.
    NoBoard {
        want: crate::noboard::BoardTool,
        note: Option<String>,
    },
}

const SAMPLE: &[&str] = &[
    "#include <Arduino.h>",
    "// XIAO sensor telemetry",
    "void setup() {",
    "  Serial.begin(115200);",
    "}",
    "",
    "void loop() {",
    "  float temp = readSensor(42);",
    "  Serial.println(temp);",
    "  digitalWrite(LED_BUILTIN, temp > 30);",
    "  delay(100);",
    "}",
];

pub fn render_code_sample(pal: &Palette, width: usize) -> Vec<Line<'static>> {
    let mut st = LexState::Normal;
    let base = pal.base();
    SAMPLE
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let (toks, next) = tokenize_line(l, &st);
            st = next;
            let mut spans = vec![Span::styled(
                format!("{:>3} ", i + 1),
                base.patch(pal.fg(Slot::UiLineNumber)),
            )];
            if i == 9 {
                spans[0] = Span::styled(" ✖ ", base.patch(pal.fg(Slot::DiagError)));
            }
            for t in toks {
                spans.push(Span::styled(
                    l[t.start..t.end].to_string(),
                    base.patch(pal.token(t.kind)),
                ));
            }
            if i == 9 {
                spans.push(Span::styled(
                    "  ✖ expected ';'",
                    base.patch(pal.fg(Slot::DiagInlineText)),
                ));
            }
            let used: usize = spans.iter().map(|s| display_width(&s.content)).sum();
            spans.push(Span::styled(" ".repeat(width.saturating_sub(used)), base));
            Line::from(spans)
        })
        .collect()
}

#[derive(Default)]
pub struct CustomColors {
    pub row: usize,
    pub fields: [LineInput; 3],
    pub error: Option<String>,
}
impl CustomColors {
    pub const SLOTS: [Slot; 3] = [Slot::UiBg, Slot::UiAccent, Slot::UiAccent2];
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            fields: Self::SLOTS.map(|s| {
                LineInput::new(
                    theme
                        .style(s)
                        .color
                        .unwrap_or(lowlvl_core::theme::Color::Reset)
                        .to_string()
                        .trim_matches('"')
                        .to_owned(),
                )
            }),
            ..Self::default()
        }
    }
    pub fn generate(&self, base: &Theme) -> Result<Theme, String> {
        let mut theme = base.clone();
        theme.name = "Custom".into();
        for (field, slot) in self.fields.iter().zip(Self::SLOTS) {
            use lowlvl_core::theme::Color;
            let color = Color::parse_str(&field.text).or_else(|_| {
                field
                    .text
                    .parse::<i64>()
                    .map_err(|e| e.to_string())
                    .and_then(Color::from_index)
            })?;
            let mut style = theme.style(slot);
            style.color = Some(color);
            theme.set_style(slot, style);
        }
        Ok(theme)
    }
}

pub fn render_theme_picker(
    f: &mut Frame,
    pal: &Palette,
    app: &crate::app::App,
    sel: usize,
    first_run: bool,
    custom: Option<&CustomColors>,
) {
    use ratatui::style::Modifier;
    let area = f.area();
    let r = centered(
        area,
        area.width.saturating_sub(6).min(136),
        area.height.saturating_sub(4).min(44),
    );
    if r.width < 25 || r.height < 9 {
        f.render_widget(
            Paragraph::new("Choose Your Theme • ↑↓ Enter Esc").style(pal.base()),
            area,
        );
        return;
    }
    let alt = pal.bg(Slot::UiBgAlt).patch(pal.fg(Slot::UiFg));
    let elev = pal.bg(Slot::UiBgElev).patch(pal.fg(Slot::UiFg));
    let accent = pal.fg(Slot::UiAccent).add_modifier(Modifier::BOLD);
    let primary = pal
        .bg(Slot::UiAccent)
        .fg(pal.bg_color(Slot::UiBg))
        .add_modifier(Modifier::BOLD);
    crate::hover::modal(f, r);
    let block = Block::bordered().style(alt).border_style(pal.border(true));
    let a = block.inner(r);
    f.render_widget(block, r);
    let line = |y| Rect::new(a.x, y, a.width, 1);
    let title = if first_run {
        " Welcome to lowlvl-cli — Choose Your Theme (First-Run Setup)"
    } else {
        " Choose Your Theme"
    };
    let mode = if custom.is_some() {
        " [ Presets (14) ]   [● Customize / Export .toml ] "
    } else {
        " [● Presets (14) ]   [ Customize / Export .toml ] "
    };
    let split = a.width >= 107;
    f.render_widget(Paragraph::new(title).style(elev.patch(accent)), line(a.y));
    let mode_y = a.y + u16::from(!split);
    let width = (display_width(mode) as u16).min(a.width);
    f.render_widget(
        Paragraph::new(mode).style(elev.patch(pal.fg(Slot::UiAccent2))),
        Rect::new(a.right() - width, mode_y, width, 1),
    );
    let subtitle = if custom.is_some() {
        " ↑/↓ Select field  •  Type #RRGGBB  •  Enter exports themes/custom.toml  •  Tab returns to presets"
    } else {
        " Use ↑/↓ Arrow keys (or j/k) to preview themes in real time across the entire TUI.   Tab / ← →  Switch mode"
    };
    f.render_widget(
        Paragraph::new(subtitle).style(elev.patch(pal.fg(Slot::UiMuted))),
        line(mode_y + 1),
    );
    let footer = a.bottom() - 1;
    let back = if first_run {
        "Terminal Native"
    } else {
        "Cancel"
    };
    let save = if custom.is_some() {
        "Export & Apply"
    } else {
        "Save & Continue"
    };
    let hint = format!(" [↑/↓] Preview • [Enter] {save} • [Esc] {back}");
    f.render_widget(Paragraph::new(hint).style(elev), line(footer));
    if a.width >= 108 {
        let buttons = Line::from(vec![
            Span::styled(format!(" [ Esc: {back} ]  "), elev),
            Span::styled(format!(" [ Enter: {save} ] "), primary),
        ]);
        let w = buttons.width() as u16;
        f.render_widget(
            Paragraph::new(buttons),
            Rect::new(a.right() - w, footer, w, 1),
        );
    }
    let top = mode_y + 2;
    let h = footer.saturating_sub(top);
    let w = if a.width < 68 {
        a.width
    } else {
        a.width * 42 / 100
    };
    let left = Rect::new(a.x, top, w, h);
    let right = Rect::new(a.x + w, top, a.width - w, h);
    if let Some(d) = custom {
        let mut lines = vec![Line::styled(" COLOR OVERRIDES", accent)];
        for (i, field) in d.fields.iter().enumerate() {
            lines.push(Line::styled(
                format!(
                    " {} {:<10} {}",
                    if i == d.row { "▸" } else { " " },
                    CustomColors::SLOTS[i].key(),
                    field.text
                ),
                if i == d.row { primary } else { alt },
            ));
        }
        if let Some(error) = &d.error {
            lines.push(Line::styled(error.clone(), pal.fg(Slot::DiagError)));
        }
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), left);
        if right.width > 0 {
            let block = Block::bordered()
                .title(" themes/custom.toml ")
                .style(pal.base())
                .border_style(pal.border(true));
            f.render_widget(Paragraph::new(pal.theme.to_toml()).block(block), right);
        }
        return;
    }
    let themes = app.registry.themes();
    let descriptions = [
        "Classic terminal palette",
        "Cyan on deep midnight blue",
        "Arduino teal and warm gold",
        "Warm amber on charcoal",
        "Soft lavender and rose",
        "Electric purple and pink",
        "Cool Arctic blues",
        "Warm paper for daylight",
        "Crisp grayscale and bold type",
        "Electric cyan and hot pink",
        "Sea glass on deep navy",
        "Ruby red and amber",
        "Mint on evergreen",
        "Orchid, coral and apricot",
    ];
    let step = if h >= 26 {
        3
    } else if h >= 18 {
        2
    } else {
        1
    };
    let count = (h.saturating_sub(u16::from(step == 3)) / step).max(1) as usize;
    let start = (sel + 1).saturating_sub(count);
    for (j, (i, theme)) in themes
        .iter()
        .enumerate()
        .skip(start)
        .take(count)
        .enumerate()
    {
        let active = i == sel;
        let y = top + j as u16 * step;
        let fill = if active {
            pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiFg))
        } else {
            alt
        };
        let row = Rect::new(left.x, y, left.width - 1, step + u16::from(step == 3));
        crate::hover::item(row);
        if active {
            let mut b = Block::default().style(fill);
            if step == 3 {
                b = b.borders(Borders::ALL).border_style(pal.border(true));
            }
            f.render_widget(b, row);
        }
        let y = y + u16::from(step == 3);
        let name = Rect::new(left.x + 2, y, left.width - 5, 1);
        let mut parts = vec![Span::styled(
            format!(
                "{} {}",
                if active { "▸" } else { " " },
                clip(&theme.name, (name.width - 2) as usize)
            ),
            if active {
                accent
            } else {
                pal.fg(Slot::UiFg).add_modifier(Modifier::BOLD)
            },
        )];
        let used = parts[0].width() + 9;
        if used <= name.width as usize {
            parts.push(Span::raw(" ".repeat(name.width as usize - used)));
            for slot in CustomColors::SLOTS {
                parts.push(Span::styled(
                    "██ ",
                    Style::default().fg(theme
                        .style(slot)
                        .color
                        .map_or(ratatui::style::Color::Reset, crate::style::color)),
                ));
            }
        }
        f.render_widget(Paragraph::new(Line::from(parts)), name);
        if step > 1 {
            f.render_widget(
                Paragraph::new(format!(
                    "  {}",
                    descriptions.get(i).unwrap_or(&"Local theme")
                ))
                .style(pal.fg(Slot::UiMuted)),
                Rect { y: y + 1, ..name },
            );
        }
    }
    if right.width == 0 {
        return;
    }
    let preview = Block::bordered()
        .style(elev)
        .title(Span::styled(" LIVE PREVIEW — XIAO_SENSOR.INO ", accent))
        .border_style(pal.border(false));
    let rect = preview.inner(right);
    f.render_widget(preview, right);
    let code = render_code_sample(pal, rect.width as usize);
    let ch = (code.len() as u16).min(rect.height);
    f.render_widget(
        Paragraph::new(code).style(pal.base()),
        Rect { height: ch, ..rect },
    );
    if rect.height < ch + 3 {
        return;
    }
    let error = pal.fg(Slot::DiagError);
    f.render_widget(
        Paragraph::new(" ✖ ERROR [xiao_sensor.ino:18:5] expected ';' before 'digitalWrite'")
            .style(error)
            .block(Block::bordered().border_style(error)),
        Rect::new(rect.x, rect.y + ch, rect.width, 3),
    );
    let wave = Rect::new(rect.x, rect.y + ch + 3, rect.width, rect.height - ch - 3);
    if wave.height < 2 {
        return;
    }
    let phase = app.frame as f64 * 0.14;
    let samples: Vec<_> = (0..wave.width * 2)
        .map(|i| {
            let x = f64::from(i);
            (x, (x * 0.105 + phase).sin() * 0.8)
        })
        .collect();
    f.render_widget(
        Canvas::default()
            .block(Block::default().title(Span::styled(" Braille Plotter Preview:", accent)))
            .marker(Marker::Braille)
            .background_color(pal.bg_color(Slot::UiBgElev))
            .x_bounds([0., f64::from(wave.width) * 2.])
            .y_bounds([-1., 1.])
            .paint(|ctx| {
                ctx.draw(&Points {
                    coords: &samples,
                    color: pal.series(0),
                })
            }),
        wave,
    );
}

pub fn render_prompt(
    f: &mut Frame,
    screen: Rect,
    pal: &Palette,
    title: &str,
    input: &LineInput,
    hint: &str,
) {
    let area = centered(screen, 70.min(screen.width.saturating_sub(4)).max(30), 5);
    crate::hover::modal(f, area);
    let block = popup_block(title, pal).title_bottom(Span::styled(
        " Enter OK · Esc cancel ",
        pal.fg(Slot::UiMuted),
    ));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let lines = vec![
        Line::from(vec![
            Span::styled("› ", pal.fg(Slot::UiAccent)),
            Span::styled(input.text.clone(), pal.fg(Slot::UiFg)),
        ]),
        Line::from(Span::styled(
            clip(hint, inner.width as usize),
            pal.fg(Slot::UiMuted),
        )),
    ];
    f.render_widget(Paragraph::new(lines), inner);
    let x = inner.x + 2 + input.cursor_col() as u16;
    if x < inner.x + inner.width {
        f.set_cursor_position((x, inner.y));
    }
}

pub fn render_confirm(f: &mut Frame, screen: Rect, pal: &Palette, title: &str, body: &str) {
    let lines: Vec<&str> = body.lines().collect();
    let h = (lines.len() as u16 + 4).min(screen.height);
    let area = centered(screen, 64.min(screen.width), h);
    crate::hover::modal(f, area);
    let block = popup_block(title, pal).title_bottom(Span::styled(
        " y yes · n no · Esc cancel ",
        pal.fg(Slot::UiMuted),
    ));
    let inner = block.inner(area);
    f.render_widget(block, area);
    // The footer's "y yes", "n no" and "Esc cancel" are the click targets.
    let foot = area.bottom().saturating_sub(1);
    for (dx, w) in [(2, 5), (10, 4), (17, 10)] {
        crate::hover::button(Rect::new(area.x + dx, foot, w, 1).intersection(area));
    }
    f.render_widget(
        Paragraph::new(body.to_string())
            .style(pal.fg(Slot::UiFg))
            .wrap(Wrap { trim: false }),
        inner,
    );
}

pub fn render_info(
    f: &mut Frame,
    screen: Rect,
    pal: &Palette,
    title: &str,
    text: &str,
    scroll: u16,
) {
    let width = screen.width.saturating_sub(8).min(100);
    // estimate wrapped height so short texts get a short popup
    let inner = usize::from(width.saturating_sub(2)).max(1);
    let lines: usize = text
        .lines()
        .map(|l| crate::editor::view::display_width(l).div_ceil(inner).max(1))
        .sum();
    let height = (lines as u16 + 2).clamp(5, screen.height.saturating_sub(4));
    let area = centered(screen, width, height);
    crate::hover::modal(f, area);
    let block = popup_block(title, pal).title_bottom(Span::styled(
        " ↑/↓ scroll · Esc close ",
        pal.fg(Slot::UiMuted),
    ));
    f.render_widget(
        Paragraph::new(text.to_string())
            .block(block)
            .style(pal.fg(Slot::UiFg))
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        area,
    );
}

pub(crate) fn list_rect(screen: Rect, count: usize) -> Rect {
    let h = (count as u16 + 4).clamp(6, screen.height.saturating_sub(4).max(6));
    centered(screen, screen.width.saturating_sub(10).clamp(40, 90), h)
}
#[allow(clippy::too_many_arguments)]
pub fn render_list<S: AsRef<str>>(
    f: &mut Frame,
    screen: Rect,
    pal: &Palette,
    title: &str,
    input: Option<&LineInput>,
    items: &[(S, S)],
    sel: usize,
    footer: &str,
) {
    let area = list_rect(screen, items.len());
    ListPopup {
        title,
        input,
        items,
        selected: sel,
        footer,
    }
    .render(f, area, pal);
}

pub fn render_completion(
    f: &mut Frame,
    screen: Rect,
    at: (u16, u16),
    pal: &Palette,
    items: &[CompletionItem],
    sel: usize,
) {
    let h = (items.len() as u16 + 2).min(12);
    let w = items
        .iter()
        .map(|i| display_width(&i.label) + display_width(&i.detail) + 4)
        .max()
        .unwrap_or(20)
        .clamp(20, 70) as u16;
    let x = at.0.min(screen.x + screen.width.saturating_sub(w));
    let y = if at.1 + 1 + h <= screen.y + screen.height {
        at.1 + 1
    } else {
        at.1.saturating_sub(h)
    };
    let area = Rect {
        x,
        y,
        width: w.min(screen.width),
        height: h,
    };
    let list: Vec<(String, String)> = items
        .iter()
        .map(|i| (i.label.clone(), i.detail.clone()))
        .collect();
    ListPopup {
        title: "complete",
        input: None,
        items: &list,
        selected: sel,
        footer: "Enter insert · Esc",
    }
    .render(f, area, pal);
}

pub fn render_creator(f: &mut Frame, screen: Rect, pal: &Palette, st: &CreatorState) {
    crate::hover::modal(f, screen);
    f.render_widget(Block::default().style(pal.base()), screen);
    let left_w = (screen.width / 2).max(40).min(screen.width);
    let left = Rect {
        width: left_w,
        ..screen
    };
    let right = Rect {
        x: screen.x + left_w + 1,
        width: screen.width.saturating_sub(left_w + 1),
        ..screen
    };
    let mut lines = vec![
        Line::from(Span::styled(" Theme Creator", pal.fg(Slot::UiAccent))),
        Line::from(Span::styled(
            crate::platform_hint(
                " Enter edit · values: reset, ANSI name, 0-255, #RRGGBB · Primary+S save · Esc cancel",
            )
            .into_owned(),
            pal.fg(Slot::UiMuted),
        )),
        Line::from(""),
    ];
    let rows = left.height.saturating_sub(4) as usize;
    let total = lowlvl_core::theme::Slot::ALL.len() + 1;
    let start = st.sel.saturating_sub(rows.saturating_sub(1));
    for i in (0..total).skip(start).take(rows) {
        let selected = i == st.sel;
        let (label, value, swatch): (String, String, Style) = if i == 0 {
            ("name".into(), st.name.text.clone(), Style::default())
        } else {
            let slot = Slot::ALL[i - 1];
            let s = st.theme.style(slot);
            let v = s.color.map_or("(inherit)".to_string(), |c| {
                c.to_string().trim_matches('"').to_string()
            });
            (slot.key().to_string(), v, pal.fg(slot).patch(pal.bg(slot)))
        };
        let value = if selected && let Some(ed) = &st.editing {
            format!("{}▏", ed.text)
        } else {
            value
        };
        let st_row = if selected {
            pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiFg))
        } else {
            pal.fg(Slot::UiFg)
        };
        lines.push(Line::from(vec![
            Span::styled(format!(" {:<30}", label), st_row),
            Span::styled(" ██ ", swatch),
            Span::styled(value, st_row),
        ]));
    }
    if let Some(e) = &st.error {
        lines.push(Line::from(Span::styled(
            format!(" ✖ {e}"),
            pal.fg(Slot::DiagError),
        )));
    }
    f.render_widget(Paragraph::new(lines).style(pal.base()), left);
    let mut p = render_code_sample(pal, right.width as usize);
    let banner = clip(
        " ✖ ERROR [blink.ino:10:41] expected ';' before 'delay'",
        right.width as usize,
    );
    let pad = (right.width as usize).saturating_sub(display_width(&banner));
    p.push(Line::from(Span::styled(
        format!("{banner}{}", " ".repeat(pad)),
        pal.bg(Slot::DiagBannerErrorBg)
            .patch(pal.fg(Slot::DiagBannerErrorFg)),
    )));
    p.push(Line::from(Span::styled(
        clip(" status: Ln 10, Col 41 │ ✖1", right.width as usize),
        pal.bg(Slot::UiStatusBg).patch(pal.fg(Slot::UiStatusFg)),
    )));
    f.render_widget(Paragraph::new(p).style(pal.base()), right);
}
