// SPDX-License-Identifier: Apache-2.0
//! Sample only this process. A single watch slot drops stale readings.
use crate::style::Palette;
use lowlvl_core::{config::TelemetryStyle, theme::Slot};
use ratatui::text::Span;
use std::time::Instant;
use tokio::sync::watch;

#[derive(Default, Clone, Copy)]
pub struct Reading {
    pub(crate) cpu: Option<f64>,
    pub(crate) mb: Option<f64>,
}

#[cfg(target_os = "linux")]
async fn sample() -> Option<(f64, f64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let rss = status
        .lines()
        .find_map(|s| s.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()?;
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let ticks = fields.next()?.parse::<f64>().ok()? + fields.next()?.parse::<f64>().ok()?;
    // Linux exports /proc process times in USER_HZ (100 on x86_64 and arm64).
    Some((ticks / 100., rss * 1024. / 1e6))
}
#[cfg(all(unix, not(target_os = "linux")))]
async fn sample() -> Option<(f64, f64)> {
    let out = tokio::process::Command::new("/bin/ps")
        .args([
            "-p",
            &std::process::id().to_string(),
            "-o",
            "rss=",
            "-o",
            "time=",
        ])
        .env("LC_ALL", "C")
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    let mut fields = std::str::from_utf8(&out.stdout).ok()?.split_whitespace();
    let rss = fields.next()?.parse::<f64>().ok()?;
    let time = fields
        .next()?
        .split(':')
        .try_fold(0., |acc, x| Some(acc * 60. + x.parse::<f64>().ok()?))?;
    Some((time, rss * 1024. / 1e6))
}
#[cfg(windows)]
async fn windows_reader() -> Option<(
    tokio::process::Child,
    tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
)> {
    use tokio::io::AsyncBufReadExt;
    let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    if !shell.is_absolute() {
        return None;
    }
    // Fixed script. The PID is data, never interpolated into script text.
    let mut child=tokio::process::Command::new(shell).env("LOWLVL_METER_PID",std::process::id().to_string())
 .args(["-NoProfile","-NonInteractive","-Command",r#"$p=[Diagnostics.Process]::GetProcessById([int]$env:LOWLVL_METER_PID); while(!$p.HasExited){$p.Refresh(); [Console]::WriteLine("{0} {1}",$p.TotalProcessorTime.Ticks,$p.WorkingSet64); Start-Sleep -Milliseconds 1000}"#])
 .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
 // CREATE_NO_WINDOW: never attach to (and reset the mouse mode of) our console.
 .creation_flags(0x0800_0000).kill_on_drop(true).spawn().ok()?;
    let lines = tokio::io::BufReader::new(child.stdout.take()?).lines();
    Some((child, lines))
}
pub async fn monitor(tx: watch::Sender<Reading>) {
    let mut last: Option<(Instant, f64)> = None;
    #[cfg(windows)]
    let Some((_child, mut lines)) = windows_reader().await else {
        return;
    };
    loop {
        #[cfg(unix)]
        let value = sample().await;
        #[cfg(windows)]
        let value = {
            let Ok(Some(line)) = lines.next_line().await else {
                return;
            };
            line.split_once(' ').and_then(|(a, b)| {
                Some((a.parse::<f64>().ok()? / 1e7, b.parse::<f64>().ok()? / 1e6))
            })
        };
        #[cfg(not(any(unix, windows)))]
        let value: Option<(f64, f64)> = None;
        let mut reading = Reading::default();
        if let Some((total, mb)) = value {
            let now = Instant::now();
            reading.mb = Some(mb);
            reading.cpu = last.replace((now, total)).map(|(at, prev)| {
                100. * (total - prev).max(0.) / now.duration_since(at).as_secs_f64().max(0.001)
            });
        }
        if tx.send(reading).is_err() {
            break;
        }
        #[cfg(not(windows))]
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}
/// Full scale of the RAM bar in MB: what the app should stay under. The
/// desktop edition also holds its window's pixels and font.
const fn ram_ceiling(desktop: bool) -> f64 {
    if desktop { 256. } else { 64. }
}

/// Color of a bar that is `ratio` full.
fn level(ratio: f64) -> Slot {
    if ratio >= 0.85 {
        Slot::DiagError
    } else if ratio >= 0.6 {
        Slot::DiagWarning
    } else {
        Slot::UiOk
    }
}

impl Reading {
    pub fn spans(self, mode: TelemetryStyle, available: usize, p: &Palette) -> Vec<Span<'static>> {
        if mode == TelemetryStyle::Off {
            return vec![];
        }
        let ceiling = ram_ceiling(crate::is_desktop());
        for bars in [true, false] {
            if bars && mode != TelemetryStyle::Bar {
                continue;
            }
            let spans: Vec<_> = [
                ("CPU", self.cpu, 100., "%"),
                ("RAM", self.mb, ceiling, " MB"),
            ]
            .into_iter()
            .flat_map(|(name, value, max, unit)| {
                let ratio = value.unwrap_or_default() / max;
                let slot = if value.is_none() {
                    Slot::UiMuted
                } else {
                    level(ratio)
                };
                let n = (ratio * 5.).ceil().clamp(0., 5.) as usize;
                let dim = p.fg(Slot::UiMuted);
                let mut parts = vec![Span::styled(format!(" {name} "), p.fg(Slot::UiFg))];
                if bars {
                    parts.push(Span::styled("[", dim));
                    if n > 0 {
                        parts.push(Span::styled("█".repeat(n), p.fg(slot)));
                    }
                    parts.push(Span::styled(format!("{}] ", "░".repeat(5 - n)), dim));
                }
                let number = value.map_or_else(|| "–".to_owned(), |v| format!("{v:.1}"));
                parts.push(Span::styled(format!("{number}{unit} "), p.fg(Slot::UiFg)));
                parts
            })
            .collect();
            if spans.iter().map(Span::width).sum::<usize>() <= available {
                return spans;
            }
        }
        vec![]
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_bar_scale_follows_the_edition() {
        let ram = |mb: f64, desktop| level(mb / ram_ceiling(desktop));
        // Idle use, as measured: 11 MB in a terminal, 121 to 148 MB on the desktop.
        assert_eq!(ram(11.1, false), Slot::UiOk);
        assert_eq!(ram(148., true), Slot::UiOk);
        assert_eq!(ram(148., false), Slot::DiagError);
        for desktop in [false, true] {
            let max = ram_ceiling(desktop);
            assert_eq!(ram(max * 0.59, desktop), Slot::UiOk);
            assert_eq!(ram(max * 0.6, desktop), Slot::DiagWarning);
            assert_eq!(ram(max * 0.84, desktop), Slot::DiagWarning);
            assert_eq!(ram(max * 0.85, desktop), Slot::DiagError);
        }
    }

    #[test]
    fn widths() {
        let pal = Palette::new(lowlvl_core::theme::Theme::terminal_native());
        let empty = Reading {
            cpu: Some(0.),
            mb: Some(0.),
        }
        .spans(TelemetryStyle::Bar, 100, &pal);
        assert_eq!(
            empty
                .iter()
                .filter(|s| s.content.contains("░░░░░") && s.style == pal.fg(Slot::UiMuted))
                .count(),
            2
        );
        let reading = Reading {
            cpu: Some(1.2),
            mb: Some(18.4),
        };
        for (style, width, expected) in [
            (TelemetryStyle::Off, 100, ""),
            (TelemetryStyle::Bar, 100, "[█░░░░] 1.2%"),
            (TelemetryStyle::Numbers, 100, "CPU 1.2%"),
            (TelemetryStyle::Bar, 30, "CPU 1.2%"),
            (TelemetryStyle::Numbers, 10, ""),
        ] {
            let spans = reading.spans(style, width, &pal);
            assert_eq!(spans.is_empty(), expected.is_empty());
            assert!(spans.iter().map(Span::width).sum::<usize>() <= width);
            assert!(
                spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
                    .contains(expected)
            );
        }
    }
}
