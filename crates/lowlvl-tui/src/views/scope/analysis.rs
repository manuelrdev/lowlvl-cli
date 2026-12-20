// SPDX-License-Identifier: Apache-2.0
use lowlvl_core::serial::plot::PlotData;
use std::io::{self, Write};

/// Largest power-of-two suffix. Bin zero is DC and excluded from peak search.
pub(super) fn spectrum(samples: &[f64], rate: f64) -> String {
    if samples.len() < 8 || !rate.is_finite() {
        return "FFT · waiting for samples".into();
    }
    let n = 1usize << samples.len().ilog2();
    let mut bins = vec![(0., 0.); n];
    for (i, &v) in samples[samples.len() - n..].iter().enumerate() {
        bins[i.reverse_bits() >> (usize::BITS - n.ilog2())] = (v, 0.);
    }
    let mut size = 2;
    while size <= n {
        for chunk in bins.chunks_exact_mut(size) {
            for j in 0..size / 2 {
                let (s, c) = (-std::f64::consts::TAU * j as f64 / size as f64).sin_cos();
                let (a, b) = chunk[j];
                let (x, y) = chunk[j + size / 2];
                let (re, im) = (c * x - s * y, s * x + c * y);
                chunk[j] = (a + re, b + im);
                chunk[j + size / 2] = (a - re, b - im);
            }
        }
        size *= 2;
    }
    let mag = |&(a, b): &(f64, f64)| a.hypot(b);
    let (k, max) = bins[1..=n / 2]
        .iter()
        .map(mag)
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    if max == 0. {
        return "FFT · DC".into();
    }
    let bars: String = bins[1..=n / 2]
        .chunks((n / 2).div_ceil(48))
        .map(|b| {
            let level = b.iter().map(mag).fold(0., f64::max) / max;
            [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][(8. * level).round() as usize]
        })
        .collect();
    format!(
        " FFT {bars}  Peak {:.2} Hz",
        (k + 1) as f64 * rate / n as f64
    )
}
fn csv(data: &PlotData, mut out: impl Write) -> io::Result<()> {
    write!(out, "t_ms")?;
    for ch in &data.series {
        let name = ch.name.replace('"', "\"\"");
        let guard = if name.starts_with(['+', '-', '=', '@']) {
            "'"
        } else {
            ""
        };
        write!(out, ",\"{guard}{name}\"")?;
    }
    writeln!(out)?;
    for (i, ms) in data.times.iter().enumerate() {
        write!(out, "{ms:.6}")?;
        for ch in &data.series {
            write!(out, ",")?;
            if ch.values[i].is_finite() {
                write!(out, "{}", ch.values[i])?;
            }
        }
        writeln!(out)?;
    }
    Ok(())
}
pub(crate) fn export(app: &crate::app::App, data: PlotData) {
    let dir = app.package_root().join("exports");
    let tx = app.tx.clone();
    tokio::spawn(async move {
        let stamp = crate::board_diag::timestamp().await;
        let result = tokio::task::spawn_blocking(move || -> io::Result<String> {
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("plot-{stamp}.csv"));
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            let mut buf = io::BufWriter::new(tmp.as_file_mut());
            csv(&data, &mut buf)?;
            buf.flush()?;
            drop(buf);
            tmp.persist_noclobber(&path).map_err(|e| e.error)?;
            Ok(format!("Saved {}", path.display()))
        })
        .await
        .map_err(io::Error::other)
        .and_then(|x| x);
        let _ = tx.send(crate::msg::AppEvent::Status {
            error: result.is_err(),
            text: result.unwrap_or_else(|e| e.to_string()),
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fft_and_csv() {
        let signal: Vec<_> = (0..128)
            .map(|x| (std::f64::consts::TAU * x as f64 / 8.).sin())
            .collect();
        assert!(spectrum(&signal, 1024.).contains("128.00 Hz"));
        let mut d = PlotData::new(4);
        d.push_fields(1.25, vec![(Some("V".into()), -2.)]);
        let mut buf = vec![];
        csv(&d, &mut buf).unwrap();
        assert_eq!(String::from_utf8(buf).unwrap(), "t_ms,\"V\"\n1.250000,-2\n");
    }
}
