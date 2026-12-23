// SPDX-License-Identifier: Apache-2.0
//! The oscilloscope: a bounded history per channel and an edge trigger that
//! puts the same edge at the same place in every capture, so that a
//! repeating signal stands still.

use std::collections::VecDeque;
use std::sync::Arc;

/// Points kept per channel. A steady level costs two points however long it
/// lasts, so a 490 Hz PWM fills about four seconds.
pub const SCOPE_SAMPLES: usize = 8192;
pub const CHANNELS: usize = 4;
/// Where the trigger edge sits in the window, from the left.
pub const TRIGGER_AT: f64 = 0.2;
const SAME: f32 = 1e-3;

/// One reading of the probes; `edge` marks the exact time of a pin's edge,
/// where only that pin's channel has a value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub volts: [Option<f32>; CHANNELS],
    pub edge: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    Rising,
    Falling,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trigger {
    pub channel: usize,
    pub slope: Slope,
    /// Volts; `None` is halfway between the signal's low and high.
    pub level: Option<f32>,
}

/// What one sweep shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Capture {
    pub t0: f64,
    pub t1: f64,
    /// The time and channel of the edge the sweep is aligned to.
    pub trigger: Option<(f64, usize)>,
    pub traces: [Vec<(f64, f32)>; CHANNELS],
}

/// When the scope sweeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sweep {
    /// Wait for an edge, but show a signal without one as well.
    Auto,
    /// One sweep at the next edge, then stop.
    Single,
    /// No trigger: always the newest samples.
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Width of the sweep in seconds; `None` fits about three periods.
    pub window: Option<f64>,
    pub trigger: Trigger,
    pub sweep: Sweep,
    pub hold: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            window: Some(0.1),
            trigger: Trigger {
                channel: 0,
                slope: Slope::Rising,
                level: None,
            },
            sweep: Sweep::Auto,
            hold: false,
        }
    }
}

/// The front panel: turns settings and samples into captures.
#[derive(Debug, Default)]
pub struct Panel {
    pub scope: Scope,
    pub set: Settings,
    /// When a single sweep was armed.
    armed: f64,
    /// A single sweep that waits for its edge or has been taken.
    pub waiting: bool,
    fitted: f64,
    pub shown: Arc<Capture>,
}

impl Panel {
    /// Apply new settings; choosing Single arms it (again).
    pub fn apply(&mut self, set: Settings) {
        self.set = set;
        if set.sweep == Sweep::Single && !set.hold {
            self.armed = self.scope.latest();
            self.waiting = true;
        } else {
            self.waiting = false;
        }
        let window = self.window();
        self.scope.set_window(window);
    }

    pub fn clear(&mut self) {
        self.scope.clear();
        self.shown = Arc::default();
        self.armed = 0.0;
        self.waiting = self.set.sweep == Sweep::Single;
    }

    /// The trigger channel's signal, or another one if it has none.
    fn source(&self) -> usize {
        let ch = self.set.trigger.channel.min(CHANNELS - 1);
        if !self.scope.channels[ch].is_empty() {
            return ch;
        }
        (0..CHANNELS)
            .find(|c| !self.scope.channels[*c].is_empty())
            .unwrap_or(ch)
    }

    fn window(&mut self) -> f64 {
        if let Some(w) = self.set.window {
            return w;
        }
        let period = self.scope.period(self.source());
        let want = period.map_or(0.1, |p| (p * 3.0).clamp(20e-6, 5.0));
        // a steady signal keeps its scale
        if self.fitted <= 0.0 || (want / self.fitted - 1.0).abs() > 0.1 {
            self.fitted = want;
        }
        self.fitted
    }

    /// Take a new sweep if there is one to show.
    pub fn refresh(&mut self) {
        let single = self.set.sweep == Sweep::Single;
        if self.set.hold {
            return;
        }
        let window = self.window();
        self.scope.set_window(window);
        if single && !self.waiting {
            // the taken sweep stays; only its width follows the timebase
            if self.shown.trigger.is_some() {
                self.shown = Arc::new(self.scope.capture(window, self.shown.trigger));
            }
            return;
        }
        let ch = self.source();
        let trig = Trigger {
            channel: ch,
            ..self.set.trigger
        };
        let since = if single { self.armed } else { 0.0 };
        let edge = (self.set.sweep != Sweep::Free)
            .then(|| self.scope.find_edge(&trig, window, since))
            .flatten()
            .map(|t| (t, ch));
        if single {
            if edge.is_none() {
                return;
            }
            self.waiting = false;
        }
        self.shown = Arc::new(self.scope.capture(window, edge));
    }
}

#[derive(Debug, Default)]
pub struct Scope {
    channels: [VecDeque<(f64, f32)>; CHANNELS],
    /// At most four points per this many seconds are kept, so that slow
    /// sweeps of fast signals still fit the history.
    step: f64,
    /// Counts pushes and clears.
    pub generation: u64,
}

impl Scope {
    pub fn clear(&mut self) {
        self.channels.iter_mut().for_each(VecDeque::clear);
        self.generation += 1;
    }

    pub fn channel(&self, ch: usize) -> &VecDeque<(f64, f32)> {
        &self.channels[ch]
    }

    pub fn active(&self) -> [bool; CHANNELS] {
        std::array::from_fn(|c| !self.channels[c].is_empty())
    }

    /// Match the resolution to a window `seconds` wide.
    pub fn set_window(&mut self, seconds: f64) {
        self.step = (seconds / 1900.0).max(0.0);
    }

    pub fn push(&mut self, s: &Sample) {
        self.generation += 1;
        for (q, v) in self.channels.iter_mut().zip(s.volts) {
            let Some(v) = v else { continue };
            let mut t = s.t;
            if let Some(b) = q.back() {
                if t < b.0 - 1e-6 {
                    q.clear(); // the simulation started over
                } else {
                    t = t.max(b.0);
                }
            }
            let n = q.len();
            if let Some(&(_, last)) = q.back() {
                if (v - last).abs() < SAME && n >= 2 && (q[n - 2].1 - v).abs() < SAME {
                    q[n - 1].0 = t;
                    continue;
                }
                // more points than the sweep can show: keep the extremes
                if n >= 5 && self.step > 0.0 {
                    let slot = (t / self.step).floor() * self.step;
                    if q[n - 4].0 >= slot {
                        let a = q[n - 2];
                        q[n - 2].1 = a.1.min(last).min(v);
                        q[n - 1] = (t, a.1.max(last).max(v));
                        continue;
                    }
                }
            }
            if n == SCOPE_SAMPLES {
                q.pop_front();
            }
            q.push_back((t, v));
        }
    }

    pub fn latest_of(&self, ch: usize) -> Option<f32> {
        self.channels[ch].back().map(|s| s.1)
    }

    pub fn latest(&self) -> f64 {
        self.channels
            .iter()
            .filter_map(|q| q.back().map(|s| s.0))
            .fold(0.0, f64::max)
    }

    fn range(&self, ch: usize) -> (f32, f32) {
        self.channels[ch]
            .iter()
            .fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.1), a.1.max(s.1)))
    }

    /// The newest edge that leaves room for the rest of a `window` after it
    /// and is not older than `since`.
    pub fn find_edge(&self, trig: &Trigger, window: f64, since: f64) -> Option<f64> {
        let q = self.channels.get(trig.channel)?;
        let (lo, hi) = self.range(trig.channel);
        let level = trig.level.unwrap_or((lo + hi) / 2.0);
        if !(lo < level && hi >= level) || hi - lo < 0.05 {
            return None;
        }
        let latest = self.latest() - window * (1.0 - TRIGGER_AT);
        let up = |v: f32| match trig.slope {
            Slope::Rising => v >= level,
            Slope::Falling => v < level,
        };
        // the signal has to leave the level by a little before it counts
        // again: noise on the level is not a train of edges
        let hyst = (hi - lo) * 0.05;
        let clear = |v: f32| match trig.slope {
            Slope::Rising => v < level - hyst.min(level - lo - SAME).max(0.0),
            Slope::Falling => v >= level + hyst.min(hi - level - SAME).max(0.0),
        };
        for i in (1..q.len()).rev() {
            let (a, b) = (q[i - 1], q[i]);
            if b.0 > latest {
                continue;
            }
            if b.0 < since {
                return None;
            }
            if !(up(b.1) && !up(a.1)) {
                continue;
            }
            let mut j = i;
            let armed = loop {
                if j == 0 {
                    break false;
                }
                j -= 1;
                if clear(q[j].1) {
                    break true;
                }
                if up(q[j].1) {
                    break false;
                }
            };
            if !armed {
                continue;
            }
            // a jump is where it was recorded; a slope crosses in between
            let dv = b.1 - a.1;
            return Some(if dv.abs() > (hi - lo) * 0.4 {
                b.0
            } else {
                a.0 + (b.0 - a.0) * f64::from((level - a.1) / dv)
            });
        }
        None
    }

    /// A sweep of `window` seconds. With an edge it starts [`TRIGGER_AT`]
    /// before it; without one it ends now.
    pub fn capture(&self, window: f64, edge: Option<(f64, usize)>) -> Capture {
        let t0 = match edge {
            Some((t, _)) => t - window * TRIGGER_AT,
            None => (self.latest() - window).max(0.0),
        };
        let t1 = t0 + window;
        let traces = std::array::from_fn(|c| {
            let q = &self.channels[c];
            let from = q.partition_point(|s| s.0 < t0).saturating_sub(1);
            let to = (q.partition_point(|s| s.0 <= t1) + 1).min(q.len());
            q.range(from.min(to)..to).copied().collect()
        });
        Capture {
            t0,
            t1,
            trigger: edge,
            traces,
        }
    }

    /// The time from one rising edge to the next, for a window that fits.
    pub fn period(&self, ch: usize) -> Option<f64> {
        let q = self.channels.get(ch)?;
        let (lo, hi) = self.range(ch);
        if hi - lo < 0.1 {
            return None;
        }
        let mid = (lo + hi) / 2.0;
        let mut rises = Vec::new();
        for i in (1..q.len()).rev() {
            if q[i - 1].1 < mid && q[i].1 >= mid {
                rises.push(q[i].0);
                if rises.len() == 9 {
                    break;
                }
            }
        }
        (rises.len() >= 2)
            .then(|| (rises[0] - rises[rises.len() - 1]) / (rises.len() - 1) as f64)
            .filter(|p| *p > 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(t: f64, v: f32, edge: bool) -> Sample {
        Sample {
            t,
            volts: [Some(v), None, None, None],
            edge,
        }
    }

    const CH1: Trigger = Trigger {
        channel: 0,
        slope: Slope::Rising,
        level: Some(2.5),
    };

    /// A 50 Hz PWM (1.5 ms high), read while it keeps running: every
    /// capture shows the edge at 20 % and the same picture.
    #[test]
    fn a_50_hz_pwm_stands_still() {
        let mut s = Scope::default();
        let window = 0.1;
        s.set_window(window);
        let (period, width) = (0.02, 0.0015);
        let level = |t: f64| if t % period < width { 5.0 } else { 0.0 };
        let mut first: Option<Vec<(f64, f32)>> = None;
        let mut next = 0.5;
        let mut captures = 0;
        let mut done = -1.0;
        for i in 0..60_000 {
            let t = i as f64 * 50e-6;
            // exact edges, as the simulation reports them
            let k = ((t + 1e-7) / period).floor() * period;
            for (e, v) in [(k, 5.0), (k + width, 0.0)] {
                if e > done + 1e-6 && e <= t + 1e-9 {
                    done = e;
                    s.push(&one(e, 5.0 - v, true));
                    s.push(&one(e, v, true));
                }
            }
            s.push(&one(t, level(t + 1e-7), false));
            if t < next {
                continue;
            }
            // an odd refresh time, unrelated to the signal
            next += 0.0573;
            let e = s.find_edge(&CH1, window, 0.0).expect("an edge");
            let c = s.capture(window, Some((e, 0)));
            assert!(((e - c.t0) / window - TRIGGER_AT).abs() < 1e-9);
            assert!(c.t1 <= t + 1e-6, "the window is complete");
            // edges relative to the start of the sweep
            let picture: Vec<(f64, f32)> = c.traces[0]
                .windows(2)
                .filter(|w| {
                    (w[0].1 - w[1].1).abs() > 1.0 && w[1].0 > c.t0 + 1e-6 && w[1].0 < c.t1 - 1e-4
                })
                .map(|w| (w[1].0 - c.t0, w[1].1))
                .collect();
            match &first {
                None => first = Some(picture),
                Some(p) => {
                    assert_eq!(p.len(), picture.len());
                    for (a, b) in p.iter().zip(&picture) {
                        assert!((a.0 - b.0).abs() < 2e-6 && a.1 == b.1, "{a:?} {b:?}");
                    }
                }
            }
            captures += 1;
        }
        assert!(captures > 30);
        assert!((s.period(0).unwrap() - period).abs() < 1e-6);
        assert!(s.channel(0).len() <= SCOPE_SAMPLES);
    }

    /// The front panel over a running signal: auto-fit, single shot, hold.
    #[test]
    fn the_panel_fits_holds_and_takes_single_sweeps() {
        let mut p = Panel::default();
        let feed = |p: &mut Panel, from: f64, to: f64, on: bool| {
            let mut t = (from / 0.01).ceil() * 0.01;
            while t < to {
                if on {
                    p.scope.push(&one(t, 0.0, true));
                    p.scope.push(&one(t, 5.0, true));
                    p.scope.push(&one(t + 0.004, 5.0, true));
                    p.scope.push(&one(t + 0.004, 0.0, true));
                } else {
                    p.scope.push(&one(t, 0.0, false));
                }
                t += 0.01;
            }
        };
        feed(&mut p, 0.0, 1.0, true);
        p.apply(Settings {
            window: None,
            ..Default::default()
        });
        p.refresh();
        let c = p.shown.clone();
        assert!((c.t1 - c.t0 - 0.03).abs() < 1e-6, "three periods: {c:?}");
        assert!(c.trigger.is_some());
        // hold keeps the picture
        p.apply(Settings {
            hold: true,
            ..p.set
        });
        feed(&mut p, 1.0, 2.0, true);
        p.refresh();
        assert!(Arc::ptr_eq(&c, &p.shown));
        // single: nothing happens until the next edge, then it stays
        feed(&mut p, 2.0, 3.0, false);
        p.apply(Settings {
            window: Some(0.05),
            sweep: Sweep::Single,
            ..Default::default()
        });
        p.refresh();
        assert!(p.waiting && Arc::ptr_eq(&c, &p.shown));
        feed(&mut p, 3.0, 4.0, false);
        p.refresh();
        assert!(p.waiting);
        feed(&mut p, 4.0, 5.0, true);
        p.refresh();
        let first = p.shown.trigger.unwrap().0;
        assert!(!p.waiting && first > 4.0);
        feed(&mut p, 5.0, 6.0, true);
        p.refresh();
        assert_eq!(p.shown.trigger.unwrap().0, first);
        // a channel without a signal borrows the trigger of one that has it
        p.apply(Settings {
            trigger: Trigger {
                channel: 2,
                ..Settings::default().trigger
            },
            ..Default::default()
        });
        p.refresh();
        assert_eq!(p.shown.trigger.unwrap().1, 0);
        // a 5 s sweep of a fast signal keeps to the cap
        p.apply(Settings {
            window: Some(5.0),
            ..Default::default()
        });
        for i in 0..40_000 {
            p.scope
                .push(&one(6.0 + i as f64 * 2e-4, (i % 2) as f32 * 5.0, false));
        }
        assert!(p.scope.channel(0).len() <= SCOPE_SAMPLES);
        let span = p.scope.latest() - p.scope.channel(0)[0].0;
        assert!(span >= 5.0, "{span}");
    }

    /// What the lesson on time constants asks for: Single, then Reset and Run.
    #[test]
    fn a_single_sweep_keeps_the_whole_charging_curve() {
        let mut p = Panel::default();
        p.apply(Settings {
            sweep: Sweep::Single,
            ..Default::default()
        });
        p.clear();
        for i in 0..4000u32 {
            let t = f64::from(i) * 1e-4;
            let v = 5.0 * (1.0 - (-t / 0.022).exp());
            p.scope.push(&one(t, v as f32, false));
            if i % 550 == 0 {
                p.refresh();
            }
        }
        p.refresh();
        let trace = &p.shown.traces[0];
        let at = |v: f32| trace.iter().find(|s| s.1 >= v).map(|s| s.0);
        let (start, tau) = (trace[0], at(3.16).unwrap());
        assert!(start.1 < 0.5, "the start is on the screen: {start:?}");
        assert!((tau - 0.022).abs() < 0.001, "63 % after RC: {tau}");
        assert!(trace.last().unwrap().1 > 4.7, "{:?}", trace.last());
    }

    #[test]
    fn falling_edges_analog_crossings_and_noise() {
        let mut s = Scope::default();
        for i in 0..40_000 {
            let t = i as f64 * 50e-6;
            let v = 2.5 + 2.0 * (t * 100.0 * std::f64::consts::PI).sin() as f32;
            s.push(&one(t, v, false));
        }
        assert_eq!(s.channel(0).len(), SCOPE_SAMPLES);
        let rise = s.find_edge(&CH1, 0.04, 0.0).unwrap();
        assert!(
            (rise / 0.02).fract().min(1.0 - (rise / 0.02).fract()) < 0.002,
            "{rise}"
        );
        let fall = s
            .find_edge(
                &Trigger {
                    slope: Slope::Falling,
                    ..CH1
                },
                0.04,
                0.0,
            )
            .unwrap();
        assert!(((fall / 0.02).fract() - 0.5).abs() < 0.002, "{fall}");
        // nothing newer than now: a single shot keeps waiting
        assert_eq!(s.find_edge(&CH1, 0.04, s.latest()), None);
        // a level the signal never reaches, and a flat line
        let high = Trigger {
            level: Some(4.9),
            ..CH1
        };
        assert_eq!(s.find_edge(&high, 0.04, 0.0), None);
        s.clear();
        s.push(&one(0.0, 3.3, false));
        s.push(&one(1.0, 3.3, false));
        assert_eq!(s.find_edge(&CH1, 0.04, 0.0), None);
        // starting over empties the history
        s.push(&one(0.1, 1.0, false));
        assert_eq!(s.channel(0).len(), 1);
    }
}
