// SPDX-License-Identifier: Apache-2.0
//! One-time "What's New" summary after an update. It is shown at most once
//! per installed version: the version is recorded as soon as it appears.

use crate::app::App;
use crate::overlays::Overlay;
use crate::style::Palette;
use lowlvl_core::config::UpdatesConfig;
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CLOSE: &str = "[Enter / Esc] Close";
pub const NEVER: &str = "[D] Don't show again";

/// The `## [version]` section of CHANGELOG.md (without its heading).
pub fn notes(changelog: &str, version: &str) -> Option<String> {
    let head = format!("## [{version}]");
    let start = changelog
        .lines()
        .position(|l| l.trim_start().starts_with(&head))?;
    let body: Vec<&str> = changelog
        .lines()
        .skip(start + 1)
        .take_while(|l| !l.starts_with("## ["))
        .collect();
    let text = body.join("\n").trim().to_string();
    (!text.is_empty()).then_some(text)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Already seen (or nothing to record).
    Nothing,
    /// Remember this version silently (fresh install, downgrade, or turned off).
    Record,
    /// Show the summary once, then remember the version.
    Show,
}

pub fn decide(u: &UpdatesConfig, existing_user: bool, current: &str, has_notes: bool) -> Decision {
    use lowlvl_engine::library_index::version_cmp;
    if u.last_seen_changelog_version == current {
        return Decision::Nothing;
    }
    let newer = u.last_seen_changelog_version.is_empty()
        || version_cmp(current, &u.last_seen_changelog_version) == std::cmp::Ordering::Greater;
    if existing_user && newer && u.show_update_changelog && has_notes {
        Decision::Show
    } else {
        Decision::Record
    }
}

fn lines(text: &str, width: usize, p: &Palette) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let t = raw.trim_end();
        if let Some(h) = t.strip_prefix("### ") {
            out.push(Line::from(""));
            out.push(Line::styled(
                format!(" {h}"),
                p.fg(Slot::UiAccent).add_modifier(Modifier::BOLD),
            ));
            continue;
        }
        let (lead, rest) = match t.trim_start().strip_prefix("- ") {
            Some(r) => (" • ", r),
            None => (" ", t.trim_start()),
        };
        let clean = rest.replace("**", "").replace('`', "");
        if clean.is_empty() {
            out.push(Line::from(""));
            continue;
        }
        for (i, row) in crate::catalog::wrap(&clean, width.saturating_sub(4))
            .into_iter()
            .enumerate()
        {
            out.push(Line::from(vec![
                Span::styled(
                    if i == 0 {
                        lead.to_string()
                    } else {
                        "   ".into()
                    },
                    p.fg(Slot::UiAccent2),
                ),
                Span::styled(row, p.fg(Slot::UiFg)),
            ]));
        }
    }
    out
}

pub fn area(screen: Rect) -> Rect {
    crate::widgets::centered(
        screen,
        screen.width.saturating_sub(8).min(92),
        screen.height.saturating_sub(4).min(34),
    )
}

pub fn title() -> String {
    format!("Updated to lowlvl-cli v{VERSION} — What's New")
}

pub fn render(f: &mut Frame, screen: Rect, p: &Palette, scroll: u16) -> u16 {
    let r = area(screen);
    f.render_widget(Clear, r);
    let title = title();
    let block = crate::widgets::popup_block(&title, p);
    let inner = block.inner(r);
    f.render_widget(block, r);
    let body = lines(
        &notes(CHANGELOG, VERSION).unwrap_or_default(),
        inner.width as usize,
        p,
    );
    let room = inner.height.saturating_sub(2);
    let scroll = scroll.min((body.len() as u16).saturating_sub(room));
    f.render_widget(
        Paragraph::new(body).scroll((scroll, 0)),
        Rect {
            height: room,
            ..inner
        },
    );
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw(" "),
            Span::styled(
                CLOSE,
                p.bg(Slot::UiSelectionBg)
                    .patch(p.fg(Slot::UiAccent))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("   "),
            Span::styled(NEVER, p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiAccent))),
            Span::styled("   ↑/↓ scroll", p.fg(Slot::UiMuted)),
        ])),
        Rect::new(inner.x, r.bottom().saturating_sub(2), inner.width, 1),
    );
    scroll
}

pub fn click(screen: Rect, x: u16, y: u16) -> Option<KeyCode> {
    let r = area(screen);
    if y + 2 != r.bottom() || !r.contains((x, y).into()) {
        return None;
    }
    let close = r.x + 2;
    let never = close + CLOSE.chars().count() as u16 + 3;
    if (close..close + CLOSE.chars().count() as u16).contains(&x) {
        Some(KeyCode::Esc)
    } else if (never..never + NEVER.chars().count() as u16).contains(&x) {
        Some(KeyCode::Char('d'))
    } else {
        None
    }
}

impl App {
    /// After start-up: show this release's summary once, or just record it.
    pub(crate) fn maybe_show_changelog(&mut self, existing_user: bool) {
        let has = notes(CHANGELOG, VERSION).is_some();
        match decide(&self.config.updates, existing_user, VERSION, has) {
            Decision::Nothing => return,
            Decision::Show => self.overlays.push(Overlay::Changelog { scroll: 0 }),
            Decision::Record => {}
        }
        // Strict show-once: remember the version the moment it is decided.
        self.config.updates.last_seen_changelog_version = VERSION.into();
        self.save_config();
    }

    pub(crate) fn changelog_key(&mut self, scroll: u16, k: &KeyEvent) -> Option<Overlay> {
        let scroll = match k.code {
            KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q') => return None,
            KeyCode::Char('d' | 'D') => {
                self.config.updates.show_update_changelog = false;
                self.save_config();
                self.set_status(
                    "Update summaries are off (Preferences → Application).",
                    false,
                );
                return None;
            }
            KeyCode::Up => scroll.saturating_sub(1),
            KeyCode::Down => scroll.saturating_add(1),
            KeyCode::PageUp => scroll.saturating_sub(10),
            KeyCode::PageDown | KeyCode::Char(' ') => scroll.saturating_add(10),
            KeyCode::Home => 0,
            _ => scroll,
        };
        Some(Overlay::Changelog { scroll })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(last: &str, show: bool) -> UpdatesConfig {
        UpdatesConfig {
            last_seen_changelog_version: last.into(),
            show_update_changelog: show,
            ..Default::default()
        }
    }

    #[test]
    fn shows_once_per_upgrade_and_never_on_fresh_or_repeat_launches() {
        assert_eq!(
            decide(&cfg("1.0.0", true), true, "1.1.0", true),
            Decision::Show
        );
        // Upgrading from a release that predates the setting.
        assert_eq!(decide(&cfg("", true), true, "1.1.0", true), Decision::Show);
        // Same version again: nothing, so it never repeats.
        assert_eq!(
            decide(&cfg("1.1.0", true), true, "1.1.0", true),
            Decision::Nothing
        );
        // Brand-new install, turned off, downgrade, or no notes: only record.
        assert_eq!(
            decide(&cfg("", true), false, "1.1.0", true),
            Decision::Record
        );
        assert_eq!(
            decide(&cfg("1.0.0", false), true, "1.1.0", true),
            Decision::Record
        );
        assert_eq!(
            decide(&cfg("1.2.0", true), true, "1.1.0", true),
            Decision::Record
        );
        assert_eq!(
            decide(&cfg("1.0.0", true), true, "1.1.0", false),
            Decision::Record
        );
    }

    #[test]
    fn this_release_has_notes() {
        let text =
            notes(CHANGELOG, VERSION).expect("CHANGELOG.md needs a section for this version");
        assert!(!text.contains("## ["));
        assert_eq!(
            notes("## [2.0.0]\n- a\n## [1.0.0]\n- b\n", "2.0.0").unwrap(),
            "- a"
        );
        assert!(notes("## [2.0.0]\n- a\n", "9.9.9").is_none());
    }
}
