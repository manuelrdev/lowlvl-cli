// SPDX-License-Identifier: Apache-2.0
//! Arduino Serial Plotter line protocol: one sample per line, values
//! separated by spaces, tabs or commas, each optionally `label:value`.
//! Lines without any number (banners, labels-only headers) are ignored.

use std::collections::VecDeque;

pub const MAX_SERIES: usize = 16;

/// Parse one line into `(label, value)` fields. Unlabelled values get `None`.
pub fn parse_line(line: &str) -> Option<Vec<(Option<String>, f64)>> {
    let mut out = Vec::new();
    for field in line
        .split([',', '\t', ' '])
        .map(str::trim)
        .filter(|f| !f.is_empty())
    {
        let (label, value) = match field.rsplit_once([':', '=']) {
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

/// Rolling plot data: series are matched by label, else by position.
#[derive(Debug, Clone)]
pub struct PlotData {
    pub series: Vec<Series>,
    pub capacity: usize,
    pub samples: u64,
}

#[cfg(test)]
#[test]
fn plot_capacity_is_bounded() {
    let mut p = PlotData::new(usize::MAX);
    assert_eq!(p.capacity, 2048);
    p.set_capacity(9999);
    assert_eq!(p.capacity, 2048);
}
impl PlotData {
    pub fn new(capacity: usize) -> Self {
        Self {
            series: Vec::new(),
            capacity: capacity.clamp(2, 2048),
            samples: 0,
        }
    }

    pub fn push_line(&mut self, line: &str) -> bool {
        let Some(fields) = parse_line(line) else {
            return false;
        };
        for (i, (label, v)) in fields.into_iter().enumerate() {
            let idx = match &label {
                Some(l) => self.series.iter().position(|s| &s.name == l),
                None => (i < self.series.len()).then_some(i),
            };
            let idx = match idx {
                Some(i) => i,
                None if self.series.len() < MAX_SERIES => {
                    let name = label.unwrap_or_else(|| format!("value {}", i + 1));
                    // pad new series so all share the time axis
                    let pad = self
                        .series
                        .first()
                        .map_or(0, |s| s.values.len().saturating_sub(1));
                    self.series.push(Series {
                        name,
                        values: std::iter::repeat_n(f64::NAN, pad).collect(),
                    });
                    self.series.len() - 1
                }
                None => continue,
            };
            let s = &mut self.series[idx];
            s.values.push_back(v);
            while s.values.len() > self.capacity {
                s.values.pop_front();
            }
        }
        self.samples += 1;
        true
    }

    pub fn set_capacity(&mut self, cap: usize) {
        self.capacity = cap.clamp(10, 2048);
        for s in &mut self.series {
            while s.values.len() > self.capacity {
                s.values.pop_front();
            }
        }
    }

    pub fn clear(&mut self) {
        self.series.clear();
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
            Some(vec![(None, 21.5)]),
            "space splits the label off"
        );
        assert_eq!(parse_line("Booting..."), None);
        assert_eq!(parse_line("a b c"), None);
        assert_eq!(
            parse_line("x:nan y:inf z:1e3"),
            Some(vec![(Some("z".into()), 1000.0)])
        );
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
        assert!(lo < 2.0 && hi > 7.0);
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
