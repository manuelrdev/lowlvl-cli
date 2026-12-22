// SPDX-License-Identifier: Apache-2.0
//! Arduino Serial Plotter line protocol: one sample per line, values
//! separated by spaces, tabs or commas, each optionally `label:value`.
//! Lines without any number (banners, labels-only headers) are ignored.

use std::collections::VecDeque;

pub const MAX_SERIES: usize = 16;

/// Parse one line into `(label, value)` fields. Unlabelled values get `None`.
///
/// Accepts every Arduino Serial Plotter flavour: `sin:0.48 cos:0.87`,
/// `temp:21.5,hum:40.2`, `V_bus=3.28 I_load=142`, `0.48, 0.87`, `1\t2\t3`
/// and a lone `3.28`, with CR/LF and stray spaces (`temp: 21.5`) tolerated.
pub fn parse_line(line: &str) -> Option<Vec<(Option<String>, f64)>> {
    let mut out = Vec::new();
    let mut fields = line
        .split([',', '\t', ' ', ';', '\r', '\n'])
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .peekable();
    while let Some(field) = fields.next() {
        let (label, value) = match field.rsplit_once([':', '=']) {
            // `temp: 21.5` / `V = 3.3`: the value is the next field
            Some((l, "")) => match fields.peek() {
                Some(next) if next.parse::<f64>().is_ok() => (
                    Some(l.trim().to_string()),
                    fields.next().unwrap_or_default(),
                ),
                _ => continue,
            },
            Some((l, v)) => (Some(l.trim().to_string()), v.trim()),
            None => (None, field),
        };
        match value.parse::<f64>() {
            Ok(v) if v.is_finite() => out.push((label.filter(|l| !l.is_empty()), v)),
            _ => {}
        }
        if out.len() >= MAX_SERIES {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

#[derive(Debug, Clone)]
pub struct Series {
    pub name: String,
    pub values: VecDeque<f64>,
}

/// Rolling plot data: series are matched by label, and unlabelled values by
/// their position among unlabelled ones.
#[derive(Debug, Clone)]
pub struct PlotData {
    pub series: Vec<Series>,
    pub capacity: usize,
    pub samples: u64,
    pub times: VecDeque<f64>,
    epoch: std::time::Instant,
}

#[cfg(test)]
#[test]
fn plot_capacity_is_bounded() {
    let mut p = PlotData::new(usize::MAX);
    assert_eq!(p.capacity, 4096);
    p.set_capacity(9999);
    assert_eq!(p.capacity, 4096);
}
impl PlotData {
    pub fn new(capacity: usize) -> Self {
        Self {
            series: Vec::new(),
            capacity: capacity.clamp(2, 4096),
            samples: 0,
            times: VecDeque::new(),
            epoch: std::time::Instant::now(),
        }
    }

    pub fn push_line(&mut self, line: &str) -> bool {
        let Some(fields) = parse_line(line) else {
            return false;
        };
        self.push_fields(self.epoch.elapsed().as_secs_f64() * 1000., fields);
        true
    }
    pub fn push_fields(&mut self, ms: f64, fields: Vec<(Option<String>, f64)>) {
        let ms = self.times.back().map_or(ms, |t| ms.max(t + 0.000001));
        if self.times.len() >= self.capacity {
            self.times.pop_front();
        }
        self.times.push_back(ms);
        // Advance every channel together, including missing fields.
        let pad = self
            .series
            .first()
            .map_or(0, |s| s.values.len().min(self.capacity - 1));
        for ch in &mut self.series {
            if ch.values.len() == self.capacity {
                ch.values.pop_front();
            }
            ch.values.push_back(f64::NAN);
        }
        for (i, (label, v)) in fields.into_iter().enumerate() {
            // A bare number belongs to its own unnamed series, never to a
            // labelled one that happens to be at the same position.
            let name = label.unwrap_or_else(|| format!("value {}", i + 1));
            let idx = match self.series.iter().position(|s| s.name == name) {
                Some(i) => i,
                None if self.series.len() < MAX_SERIES => {
                    // pad new series so all share the time axis
                    self.series.push(Series {
                        name,
                        values: std::iter::repeat_n(f64::NAN, pad + 1).collect(),
                    });
                    self.series.len() - 1
                }
                None => continue,
            };
            self.series[idx].values[pad] = v;
        }
        self.samples += 1;
    }

    pub fn set_capacity(&mut self, cap: usize) {
        self.capacity = cap.clamp(10, 4096);
        while self.times.len() > self.capacity {
            self.times.pop_front();
        }
        for s in &mut self.series {
            while s.values.len() > self.capacity {
                s.values.pop_front();
            }
        }
    }

    pub fn clear(&mut self) {
        self.series.clear();
        self.times.clear();
        self.epoch = std::time::Instant::now();
        self.samples = 0;
    }

    /// (min, max) over all visible finite values, padded so flat lines show.
    pub fn bounds(&self) -> Option<(f64, f64)> {
        self.visible_bounds(0)
    }
    pub fn visible_bounds(&self, hidden: u16) -> Option<(f64, f64)> {
        let mut it = self
            .series
            .iter()
            .enumerate()
            .filter(|(i, _)| hidden & (1 << i) == 0)
            .flat_map(|(_, s)| s.values.iter().copied())
            .filter(|v| v.is_finite());
        let first = it.next()?;
        let (mut lo, mut hi) = it.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
        if (hi - lo).abs() < f64::EPSILON {
            lo -= 1.0;
            hi += 1.0;
        } else {
            let pad = (hi - lo) * 0.05;
            lo -= pad;
            hi += pad;
        }
        Some((lo, hi))
    }

    /// Latest value of each series.
    pub fn latest(&self) -> Vec<(&str, Option<f64>)> {
        self.series
            .iter()
            .map(|s| {
                (
                    s.name.as_str(),
                    s.values.back().copied().filter(|v| v.is_finite()),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing_formats() {
        assert_eq!(parse_line("x=1.5"), Some(vec![(Some("x".into()), 1.5)]));
        assert_eq!(
            parse_line("1 2.5\t-3"),
            Some(vec![(None, 1.0), (None, 2.5), (None, -3.0)])
        );
        assert_eq!(
            parse_line("temp:21.5,hum:40"),
            Some(vec![
                (Some("temp".into()), 21.5),
                (Some("hum".into()), 40.0)
            ])
        );
        assert_eq!(
            parse_line("temp: 21.5"),
            Some(vec![(Some("temp".into()), 21.5)]),
            "a space after the colon keeps the label"
        );
        assert_eq!(parse_line("Booting..."), None);
        assert_eq!(parse_line("a b c"), None);
        assert_eq!(
            parse_line("x:nan y:inf z:1e3"),
            Some(vec![(Some("z".into()), 1000.0)])
        );
    }

    #[test]
    fn arduino_plotter_formats() {
        let l = |n: &str| Some(n.to_string());
        // SineAndCosinePlot.ino
        assert_eq!(
            parse_line("sin:0.482 cos:0.876\r\n"),
            Some(vec![(l("sin"), 0.482), (l("cos"), 0.876)])
        );
        assert_eq!(
            parse_line("  sin:-0.482   cos:-0.876  "),
            Some(vec![(l("sin"), -0.482), (l("cos"), -0.876)])
        );
        assert_eq!(
            parse_line("temp:21.5,hum:40.2"),
            Some(vec![(l("temp"), 21.5), (l("hum"), 40.2)])
        );
        assert_eq!(
            parse_line("V_bus=3.28 I_load=142.0"),
            Some(vec![(l("V_bus"), 3.28), (l("I_load"), 142.0)])
        );
        assert_eq!(
            parse_line("V_bus=3.28, I_load=142"),
            Some(vec![(l("V_bus"), 3.28), (l("I_load"), 142.0)])
        );
        assert_eq!(
            parse_line("0.482, 0.876"),
            Some(vec![(None, 0.482), (None, 0.876)])
        );
        assert_eq!(
            parse_line("1 2 3\r"),
            Some(vec![(None, 1.0), (None, 2.0), (None, 3.0)])
        );
        assert_eq!(
            parse_line("1\t-2.5\t3e-2"),
            Some(vec![(None, 1.0), (None, -2.5), (None, 0.03)])
        );
        assert_eq!(parse_line("3.28\r\n"), Some(vec![(None, 3.28)]));
        assert_eq!(parse_line("-12"), Some(vec![(None, -12.0)]));
        assert_eq!(parse_line("label:"), None);
        assert_eq!(parse_line("\u{fffd}\u{fffd}\u{1b}"), None);
    }

    #[test]
    fn keys_become_trace_names() {
        let mut p = PlotData::new(100);
        for i in 0..10 {
            let x = f64::from(i) / 10.0;
            assert!(p.push_line(&format!("sin:{:.3} cos:{:.3}\r", x.sin(), x.cos())));
        }
        let names: Vec<&str> = p.series.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["sin", "cos"]);
        assert_eq!(p.samples, 10);
        assert_eq!(p.series[0].values.len(), 10);
    }

    #[test]
    fn series_by_label_and_position() {
        let mut p = PlotData::new(3);
        assert!(p.push_line("a:1 b:2"));
        assert!(p.push_line("b:20 a:10"));
        assert!(!p.push_line("hello"));
        assert_eq!(p.series.len(), 2);
        assert_eq!(p.series[0].values, VecDeque::from(vec![1.0, 10.0]));
        assert_eq!(p.series[1].values, VecDeque::from(vec![2.0, 20.0]));
        for i in 0..5 {
            p.push_line(&format!("a:{i}"));
        }
        assert_eq!(p.series[0].values.len(), 3);
        p.push_line("c:7");
        assert_eq!(
            p.series[2].values.len(),
            3,
            "new series padded to the time axis"
        );
        let (lo, hi) = p.bounds().unwrap();
        assert!(p.series[1].values.iter().all(|v| v.is_nan()));
        assert!(p.series[0].values[2].is_nan());
        assert!(lo > 2. && lo < 3. && hi > 7.);
    }

    #[test]
    fn bare_numbers_stay_out_of_labelled_series() {
        let mut p = PlotData::new(10);
        p.push_line("CH1:0.0 CH2:4.7");
        p.push_line("tick 47");
        p.push_line("CH1:0.0 CH2:4.7");
        p.push_line("tick 48");
        let names: Vec<_> = p.series.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["CH1", "CH2", "value 1"]);
        let max = |i: usize| p.series[i].values.iter().copied().fold(f64::MIN, f64::max);
        assert_eq!((max(0), max(1), max(2)), (0.0, 4.7, 48.0));
    }

    #[test]
    fn unlabelled_get_names_and_cap() {
        let mut p = PlotData::new(10);
        let line: Vec<String> = (0..40).map(|i| i.to_string()).collect();
        p.push_line(&line.join(" "));
        assert_eq!(p.series.len(), MAX_SERIES);
        assert_eq!(p.series[0].name, "value 1");
    }
}
