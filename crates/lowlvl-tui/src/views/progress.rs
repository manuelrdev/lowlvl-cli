// SPDX-License-Identifier: Apache-2.0
use crate::style::Palette;
use lowlvl_core::theme::Slot;
use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Block, Gauge, Paragraph},
};
use std::time::Instant;

pub struct TaskProgressView {
    start: Instant,
    finished: Option<(bool, u64)>,
    stage: usize,
    ratio: Option<f64>,
    detail: String,
    target: String,
    sample: Option<(String, Instant, f64)>,
}

fn amount(text: &str) -> Option<f64> {
    let mut parts = text.split_whitespace();
    let n = parts.next()?.parse::<f64>().ok()?;
    Some(
        n * match parts.next().unwrap_or("B").to_ascii_lowercase().as_str() {
            "b" => 1.,
            "kb" => 1e3,
            "mb" => 1e6,
            "gb" => 1e9,
            "kib" => 1024.,
            "mib" => 1048576.,
            "gib" => 1073741824.,
            _ => return None,
        },
    )
}
fn fraction(s: &str) -> Option<f64> {
    if let Some((left, _)) = s.split_once('%') {
        let n = left
            .trim_end()
            .rsplit(|c: char| !c.is_ascii_digit() && c != '.')
            .next()?
            .parse::<f64>()
            .ok()?;
        return (0.0..=100.).contains(&n).then_some(n / 100.);
    }
    let (_, done, total) = transfer(s)?;
    let ratio = done / total;
    (0.0..=1.).contains(&ratio).then_some(ratio)
}
fn transfer(s: &str) -> Option<(&str, f64, f64)> {
    let (a, b) = s.split_once(" / ")?;
    let start = a.rfind(|c: char| c.is_ascii_digit())?;
    let from = a[..=start]
        .rfind(|c: char| !c.is_ascii_digit() && c != '.')
        .map_or(0, |i| i + 1);
    let done = amount(&a[from..])?;
    let total = amount(b)?;
    (done.is_finite() && done >= 0. && total.is_finite() && total > 0.).then_some((
        a[..from].trim(),
        done,
        total,
    ))
}
impl TaskProgressView {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            finished: None,
            stage: 0,
            ratio: None,
            detail: String::new(),
            target: String::new(),
            sample: None,
        }
    }
    pub fn finish(&mut self, ok: bool) {
        self.finished = Some((ok, self.start.elapsed().as_secs()));
    }
    pub fn observe(&mut self, line: &str) {
        if self.finished.is_some() || line.is_empty() {
            return;
        }
        if line.starts_with('▶') {
            self.target = line.to_owned();
            self.stage = 0;
        }
        let mut label = line.to_owned();
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            let p = v
                .get("download_progress")
                .or(v.get("progress"))
                .unwrap_or(&v);
            let name = p["file"]
                .as_str()
                .or(p["name"].as_str())
                .unwrap_or("Download");
            if let (Some(done), Some(total)) = (
                p["downloaded"].as_u64(),
                p["total_size"].as_u64().or(p["total"].as_u64()),
            ) {
                label = format!("{name}  {done} B / {total} B");
            } else if let Some(percent) = p["percent"].as_f64() {
                label = format!("{name}  {percent}%");
            }
        }
        let l = label.to_ascii_lowercase();
        self.stage = if l.contains("sha-256") {
            2
        } else if l.contains("verif") || l.contains("checksum") {
            3
        } else if [
            "installing",
            "extract",
            "unpack",
            "writing",
            "upload",
            "flash",
            "erasing",
            "removing",
        ]
        .iter()
        .any(|w| l.contains(w))
        {
            2
        } else if l.contains("download") || l.contains("compiling") || l.contains(" / ") {
            1
        } else {
            self.stage
        };
        self.ratio = fraction(&label);
        if !label.contains("/s")
            && let Some((pkg, done, _)) = transfer(&label)
        {
            let now = Instant::now();
            let speed = self.sample.as_ref().and_then(|(prev, at, old)| {
                let seconds = now.duration_since(*at).as_secs_f64();
                (prev == pkg && done > *old && seconds >= 0.001)
                    .then(|| (done - old) / seconds / 1e6)
            });
            self.sample = Some((pkg.to_owned(), now, done));
            if let Some(speed) = speed {
                label.push_str(&format!(" • {speed:.2} MB/s"));
            }
        }
        self.detail = label;
    }
    pub fn draw(&self, f: &mut Frame, r: Rect, p: &Palette, title: &str) {
        if r.width < 10 || r.height < 8 {
            return;
        }
        let alt = p.bg(Slot::UiBgAlt).patch(p.fg(Slot::UiFg));
        let card = p.bg(Slot::UiBgElev).patch(p.fg(Slot::UiFg));
        f.render_widget(Block::default().style(alt), r);
        let row = |i| Rect::new(r.x + 2, r.y + i, r.width - 4, 1);
        let sec = self
            .finished
            .map_or_else(|| self.start.elapsed().as_secs(), |x| x.1);
        let (status, color) = match self.finished {
            Some((true, _)) => ("✔ Done   [Enter / Esc: Return]", Slot::UiOk),
            Some((false, _)) => ("✖ Failed   [Enter / Esc: Return]", Slot::DiagError),
            None => ("● Running", Slot::UiAccent),
        };
        f.render_widget(
            Paragraph::new(format!(
                " {:02}:{:02}   {status}    {title}",
                sec / 60,
                sec % 60
            ))
            .style(card.patch(p.fg(color))),
            row(1),
        );
        f.render_widget(
            Paragraph::new(format!(" {}", self.target)).style(card),
            row(2),
        );
        let steps = if title.starts_with("Build") {
            ["Prepare", "Compile", "Link", "Report"]
        } else if title.starts_with("Upload") {
            ["Prepare", "Connect", "Flash", "Verify"]
        } else if title.starts_with("Remove") {
            ["Check manifest", "Check ownership", "Remove", "Refresh"]
        } else if title.starts_with("lowlvl-cli") {
            ["Signature", "Download", "SHA-256", "Install"]
        } else {
            ["Index", "Download", "Extract & Install", "Verify"]
        };
        let tracker = steps
            .iter()
            .enumerate()
            .map(|(i, s)| {
                format!(
                    "{} {}/4 {s}",
                    if i < self.stage || matches!(self.finished, Some((true, _))) {
                        "✔"
                    } else if i == self.stage {
                        "▶"
                    } else {
                        "·"
                    },
                    i + 1
                )
            })
            .collect::<Vec<_>>()
            .join("   →   ");
        f.render_widget(
            Paragraph::new(tracker).style(alt.patch(p.fg(Slot::UiAccent2))),
            row(4),
        );
        f.render_widget(Paragraph::new(self.detail.as_str()).style(card), row(6));
        let bar = row(7);
        let style = p.bg(Slot::UiSelectionBg).patch(p.fg(color));
        if let Some(n) = if matches!(self.finished, Some((true, _))) {
            Some(1.)
        } else {
            self.ratio
        } {
            f.render_widget(Gauge::default().gauge_style(style).ratio(n), bar);
        } else {
            f.render_widget(Block::default().style(p.bg(Slot::UiSelectionBg)), bar);
            let w = bar.width / 5;
            let span = bar.width - w;
            let pos = self.start.elapsed().as_millis() / 45 % (2 * u128::from(span));
            f.render_widget(
                Gauge::default().gauge_style(style).ratio(1.).label(""),
                Rect {
                    x: bar.x + u128::from(span).abs_diff(pos) as u16,
                    width: w,
                    ..bar
                },
            );
        }
    }
}
impl Default for TaskProgressView {
    fn default() -> Self {
        Self::new()
    }
}
/// Keep redirected output line-oriented. A terminal gets the same job view as
/// the interactive updater, with the cursor restored before restarting.
pub async fn update_cli(
    release: &lowlvl_engine::updater::Release,
    target: &str,
    exe: &std::path::Path,
) -> Result<String, String> {
    use super::output::{LineKind, OutputView};
    use lowlvl_engine::updater::install_with_progress;
    use ratatui::{Terminal, TerminalOptions, Viewport, backend::CrosstermBackend};
    use std::io::{IsTerminal, stdout};
    let mut terminal = if stdout().is_terminal() {
        Terminal::with_options(
            CrosstermBackend::new(stdout()),
            TerminalOptions {
                viewport: Viewport::Inline(15),
            },
        )
        .ok()
    } else {
        None
    };
    let Some(term) = terminal.as_mut() else {
        return install_with_progress(release, target, exe, |line| println!("{line}")).await;
    };
    let mut view = OutputView::new(format!(
        "lowlvl-cli  v{} → v{}",
        env!("CARGO_PKG_VERSION"),
        release.version
    ));
    view.busy = true;
    view.job = Some(1);
    let pal = Palette::new(
        lowlvl_core::theme::ThemeRegistry::load(None)
            .resolve("Lowlvl Dark")
            .0,
    );
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let update = install_with_progress(release, target, exe, move |line| {
        let _ = tx.send(line);
    });
    tokio::pin!(update);
    let mut timer = tokio::time::interval(std::time::Duration::from_millis(80));
    let mut frame = 0;
    let result = loop {
        tokio::select! {
        r=&mut update=>break r,
        _=timer.tick()=>{
        while let Ok(line)=rx.try_recv(){view.push(line,LineKind::Normal);}
        let _=term.draw(|f|view.render(f,f.area(),&pal,false,crate::app::SPINNER[frame]));
        frame=(frame+1)%crate::app::SPINNER.len();
        }
        }
    };
    while let Ok(line) = rx.try_recv() {
        view.push(line, LineKind::Normal);
    }
    view.busy = false;
    view.progress.finish(result.is_ok());
    let _ = term.draw(|f| view.render(f, f.area(), &pal, false, ""));
    let _ = term.show_cursor();
    println!();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streams() {
        let mut p = TaskProgressView::new();
        for s in [
            r#"{"download_progress":{"downloaded":50,"total_size":100}}"#,
            "Writing at 0x4321... (50 %)",
            "esp32 12.0 MiB / 24.0 MiB",
            "Download 250000 B / 500000 B",
            "Writing | #### | 50%",
        ] {
            p.observe(s);
            assert_eq!(p.ratio, Some(0.5), "{s}");
        }
        for s in [
            "Downloading packages...",
            "Download 20 B / 0 B",
            "Extracting",
        ] {
            p.observe(s);
            assert_eq!(p.ratio, None);
        }
    }
}
