// SPDX-License-Identifier: Apache-2.0
//! Oscilloscope-style measurements on a sampled voltage.

/// `(seconds, volts)` in time order.
pub type Wave = [(f64, f64)];

fn range(w: &Wave) -> Option<(f64, f64)> {
    let lo = w.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let hi = w.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    (hi - lo > 1e-3).then_some((lo, hi))
}

/// Times at which the wave crosses `level` upward or downward, interpolated.
fn crossings(w: &Wave, level: f64, up: bool) -> Vec<f64> {
    w.windows(2)
        .filter_map(|p| {
            let ((t0, v0), (t1, v1)) = (p[0], p[1]);
            let crossed = if up {
                v0 < level && v1 >= level
            } else {
                v0 >= level && v1 < level
            };
            crossed.then(|| t0 + (t1 - t0) * (level - v0) / (v1 - v0))
        })
        .collect()
}

/// 10 % to 90 % of the first rise from the lowest to the highest voltage.
pub fn rise_time(w: &Wave) -> Option<f64> {
    let (lo, hi) = range(w)?;
    let a = *crossings(w, lo + 0.1 * (hi - lo), true).first()?;
    let b = crossings(w, lo + 0.9 * (hi - lo), true)
        .into_iter()
        .find(|t| *t >= a)?;
    Some(b - a)
}

/// Highest minus lowest voltage.
pub fn peak_to_peak(w: &Wave) -> f64 {
    range(w).map_or(0.0, |(lo, hi)| hi - lo)
}

/// Time from the first sample to 63.2 % of the way to the last one.
pub fn time_constant(w: &Wave) -> Option<f64> {
    let (first, last) = (w.first()?, w.last()?);
    if last.1 - first.1 < 1e-3 {
        return None;
    }
    let level = first.1 + (1.0 - (-1.0f64).exp()) * (last.1 - first.1);
    Some(crossings(w, level, true).first()? - first.0)
}

/// Mean time between rising edges at half height.
pub fn period(w: &Wave) -> Option<f64> {
    let (lo, hi) = range(w)?;
    let up = crossings(w, (lo + hi) / 2.0, true);
    let n = up.len().checked_sub(1).filter(|n| *n > 0)?;
    Some((up[n] - up[0]) / n as f64)
}

/// Fraction of whole periods spent above half height.
pub fn duty(w: &Wave) -> Option<f64> {
    let (lo, hi) = range(w)?;
    let mid = (lo + hi) / 2.0;
    let up = crossings(w, mid, true);
    let down = crossings(w, mid, false);
    let (first, last) = (*up.first()?, *up.last()?);
    if last <= first {
        return None;
    }
    let high: f64 = up[..up.len() - 1]
        .iter()
        .filter_map(|u| Some(down.iter().find(|d| *d > u)? - u))
        .sum();
    Some(high / (last - first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_square_and_rc_waves() {
        let square: Vec<_> = (0..5000)
            .map(|i| (i as f64 * 1e-6, if i % 1000 < 250 { 5.0 } else { 0.0 }))
            .collect();
        assert!((period(&square).unwrap() - 1e-3).abs() < 2e-6);
        assert!((duty(&square).unwrap() - 0.25).abs() < 0.002);
        let rc: Vec<_> = (0..10_000)
            .map(|i| i as f64 * 1e-3)
            .map(|t| (t, 5.0 * (1.0 - (-t).exp())))
            .collect();
        assert!((rise_time(&rc).unwrap() - 2.197).abs() < 0.01);
        assert!((time_constant(&rc).unwrap() - 1.0).abs() < 0.01);
        assert!((peak_to_peak(&square) - 5.0).abs() < 1e-9);
        assert_eq!(time_constant(&[(0.0, 1.0), (1.0, 1.0)]), None);
        assert_eq!(rise_time(&[(0.0, 1.0), (1.0, 1.0)]), None);
        assert_eq!(period(&rc), None);
    }
}
