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
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptKind {
    NewSketch,
    NewProject,
    NewFile,
    Open,
    SaveAs,
    GotoLine,
    ImportPio,
    ThemeDownload,
    Programmer { burn: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmKind {
    CloseDirty(u64),
    QuitDirty,
    BurnBootloader { programmer: String },
    ImportPio(std::path::PathBuf),
    InstallUpdate(Box<lowlvl_engine::updater::Release>),
    DoctorInstall(Box<lowlvl_engine::doctor::InstallPlan>),
    DoctorUninstall(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerKind {
    Board,
    Port,
    Env,
    /// Baud rate for an open serial port.
    Baud(String),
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
    /// A connected board has updates; `sel` indexes `boardglue::BOARD_CHOICES`.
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
}

const SAMPLE: &[&str] = &[
    "#include <Wire.h>",
    "// Blink with a sensor check",
    "const int LED = 13;",
    "void setup() {",
    "  Serial.begin(115200);",
    "  pinMode(LED, OUTPUT);",
    "}",
    "void loop() {",
    "  float t = readTemp(0x48) * 1.5f;",
    "  digitalWrite(LED, t > 30 ? HIGH : LOW)",
    "  delay(250);",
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

/// Full-screen first-run / theme picker with a live preview of every UI part.
pub fn render_theme_picker(
    f: &mut Frame,
    area: Rect,
    pal: &Palette,
    names: &[String],
    sel: usize,
    first_run: bool,
) {
    f.render_widget(Clear, area);
    let base = pal.base();
    f.render_widget(Block::default().style(base), area);
    let left_w = 30.min(area.width / 2);
    let left = Rect {
        width: left_w,
        ..area
    };
    let right = Rect {
        x: area.x + left_w + 1,
        width: area.width.saturating_sub(left_w + 1),
        ..area
    };

    // Every line fits the 30-column list pane (clipped on very narrow terminals).
    let fit = |s: &str| clip(s, left_w as usize);
    let mut lines = Vec::new();
    if first_run {
        lines.push(Line::from(Span::styled(
            fit(" Welcome to lowlvl-cli"),
            pal.fg(Slot::UiAccent),
        )));
        lines.push(Line::from(Span::styled(
            fit(" Pick a theme"),
            pal.fg(Slot::UiFg),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            fit(" Theme Picker"),
            pal.fg(Slot::UiAccent),
        )));
    }
    lines.push(Line::from(""));
    let hints: &[&str] = if first_run {
        &[
            " ↑/↓ j/k  live preview",
            " Enter    keep this theme",
            " Esc      Terminal Native",
            " c        duplicate / edit",
            " d        download",
        ]
    } else {
        &[
            " ↑/↓ j/k  live preview",
            " Enter    apply",
            " Esc      cancel",
            " c        duplicate / edit",
            " d        download",
        ]
    };
    lines.extend(
        hints
            .iter()
            .map(|h| Line::from(Span::styled(fit(h), pal.fg(Slot::UiMuted)))),
    );
    lines.push(Line::from(""));
    for (i, n) in names.iter().enumerate() {
        let st = if i == sel {
            pal.bg(Slot::UiSelectionBg).patch(pal.fg(Slot::UiFg))
        } else {
            pal.fg(Slot::UiFg)
        };
        lines.push(Line::from(Span::styled(
            format!(
                " {} {}",
                if i == sel { "▸" } else { " " },
                clip(n, left_w as usize - 4)
            ),
            st,
        )));
    }
    f.render_widget(Paragraph::new(lines).style(base), left);

    // preview: tabs, code, banner, plotter, status
    let w = right.width as usize;
    let tabs = Line::from(vec![
        Span::styled(" 1: Home ", pal.fg(Slot::UiTabInactiveFg)),
        Span::styled(
            " 2: blink.ino ",
            pal.bg(Slot::UiTabActiveBg)
                .patch(pal.fg(Slot::UiTabActiveFg)),
        ),
        Span::styled(" 3: sensor.cpp ", pal.fg(Slot::UiTabInactiveFg)),
        Span::styled(" 4: Serial ", pal.fg(Slot::UiTabInactiveFg)),
    ]);
    let mut p = vec![tabs];
    p.extend(render_code_sample(pal, w));
    let banner = clip(
        " ✖ ERROR [blink.ino:10:41] expected ';' before 'delay' · Enter jump · F8 next",
        w,
    );
    let pad = w.saturating_sub(display_width(&banner));
    p.push(Line::from(Span::styled(
        format!("{banner}{}", " ".repeat(pad)),
        pal.bg(Slot::DiagBannerErrorBg)
            .patch(pal.fg(Slot::DiagBannerErrorFg)),
    )));
    let code_rows = p.len() as u16;
    f.render_widget(
        Paragraph::new(p).style(base),
        Rect {
            height: code_rows.min(right.height),
            ..right
        },
    );

    let plot_h = right.height.saturating_sub(code_rows + 1).min(8);
    if plot_h >= 3 {
        let plot = Rect {
            y: right.y + code_rows,
            height: plot_h,
            ..right
        };
        let a: Vec<(f64, f64)> = (0..400)
            .map(|i| (f64::from(i) / 4.0, (f64::from(i) / 12.0).sin()))
            .collect();
        let b: Vec<(f64, f64)> = (0..400)
            .map(|i| (f64::from(i) / 4.0, 0.5 * (f64::from(i) / 7.0).cos()))
            .collect();
        let (ca, cb) = (pal.series(0), pal.series(1));
        let canvas = Canvas::default()
            .block(
                Block::default()
                    .borders(Borders::TOP)
                    .border_style(pal.border(false))
                    .title(Span::styled(
                        " Serial Plotter · temp · humidity ",
                        pal.fg(Slot::PlotLabel),
                    )),
            )
            .marker(Marker::Braille)
            .background_color(pal.bg_color(Slot::UiBg))
            .x_bounds([0.0, 100.0])
            .y_bounds([-1.1, 1.1])
            .paint(move |ctx| {
                ctx.draw(&Points {
                    coords: &a,
                    color: ca,
                });
                ctx.draw(&Points {
                    coords: &b,
                    color: cb,
                });
            });
        f.render_widget(canvas, plot);
    }
    let status = clip(
        " lowlvl-cli │ XIAO_ESP32S3 │ ttyACM0 │ Ln 10, Col 41 │ ✖1 ⚠0 │ clangd ●",
        w,
    );
    let pad = w.saturating_sub(display_width(&status));
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!("{status}{}", " ".repeat(pad)),
            pal.bg(Slot::UiStatusBg).patch(pal.fg(Slot::UiStatusFg)),
        ))),
        Rect {
            y: right.y + right.height.saturating_sub(1),
            height: 1,
            ..right
        },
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
    f.render_widget(Clear, area);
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
    f.render_widget(Clear, area);
    let block = popup_block(title, pal).title_bottom(Span::styled(
        " y yes · n no · Esc cancel ",
        pal.fg(Slot::UiMuted),
    ));
    let inner = block.inner(area);
    f.render_widget(block, area);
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
    f.render_widget(Clear, area);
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

#[allow(clippy::too_many_arguments)]
pub fn render_list(
    f: &mut Frame,
    screen: Rect,
    pal: &Palette,
    title: &str,
    input: Option<&LineInput>,
    items: &[(String, String)],
    sel: usize,
    footer: &str,
) {
    let h = (items.len() as u16 + 4).clamp(6, screen.height.saturating_sub(4).max(6));
    let area = centered(screen, screen.width.saturating_sub(10).clamp(40, 90), h);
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

pub const PREF_ROWS: usize = 12;

pub fn render_prefs(
    f: &mut Frame,
    screen: Rect,
    pal: &Palette,
    rows: &[(String, String)],
    sel: usize,
) {
    render_list(
        f,
        screen,
        pal,
        "Preferences",
        None,
        rows,
        sel,
        "Enter/←/→ change · Esc close",
    );
}

pub fn render_creator(f: &mut Frame, screen: Rect, pal: &Palette, st: &CreatorState) {
    f.render_widget(Clear, screen);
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
                " Enter edit · values: reset, ANSI name, 0-255, #RRGGBB · Ctrl+S save · Esc cancel",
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
