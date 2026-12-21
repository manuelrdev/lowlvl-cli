// SPDX-License-Identifier: Apache-2.0
//! RTOS task snapshots and execution traces from serial / RTT / log lines.
//!
//! Task rows come from any of:
//! - lowlvl-cli's own format, printed by the RTOS templates:
//!   `lowlvl:task name=adc state=running prio=3 stack=512 used=430 cpu=12.5`
//! - FreeRTOS `vTaskList()`: `adc  X  3  112  2` (free stack = high-water mark)
//! - FreeRTOS `vTaskGetRunTimeStats()`: `adc  12345  12%`
//! - Zephyr's thread analyzer:
//!   ` main : STACK: unused 2104 usage 2008 / 4112 (48 %); CPU: 0 %`
//!
//! Trace events: `lowlvl:trace <time_us> <in|out|block|ready|isr|isr_end> <name>`.

use std::collections::BTreeMap;

/// Longest task name kept (FreeRTOS default is 16, Zephyr 32).
const NAME_MAX: usize = 32;
/// Rows kept in one snapshot.
const TASKS_MAX: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TaskState {
    Running,
    Ready,
    Blocked,
    Suspended,
    Deleted,
    Unknown,
}

impl TaskState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Ready => "Ready",
            Self::Blocked => "Blocked",
            Self::Suspended => "Suspended",
            Self::Deleted => "Deleted",
            Self::Unknown => "—",
        }
    }
    fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "x" | "running" | "run" => Self::Running,
            "r" | "ready" => Self::Ready,
            "b" | "blocked" | "pending" | "pend" => Self::Blocked,
            "s" | "suspended" => Self::Suspended,
            "d" | "deleted" | "dead" => Self::Deleted,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskRow {
    pub name: String,
    pub state: TaskState,
    pub priority: Option<i64>,
    /// Bytes or words, as the source reports them.
    pub stack_size: Option<u64>,
    pub stack_used: Option<u64>,
    /// Free stack at its lowest (FreeRTOS high-water mark).
    pub stack_free: Option<u64>,
    pub cpu: Option<f64>,
}

/// How close a stack is to overflowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackLevel {
    Ok,
    /// More than 75 % used.
    Warn,
    /// More than 90 % used: overflow risk.
    Danger,
    Unknown,
}

impl TaskRow {
    fn new(name: &str) -> Self {
        Self {
            name: name.chars().take(NAME_MAX).collect(),
            state: TaskState::Unknown,
            priority: None,
            stack_size: None,
            stack_used: None,
            stack_free: None,
            cpu: None,
        }
    }

    /// Peak stack use in percent, when the size is known.
    pub fn stack_pct(&self) -> Option<f64> {
        let size = self.stack_size.filter(|&s| s > 0)?;
        let used = self
            .stack_used
            .or_else(|| self.stack_free.map(|f| size.saturating_sub(f)))?;
        Some((used as f64 * 100. / size as f64).min(100.))
    }

    pub fn stack_level(&self) -> StackLevel {
        match self.stack_pct() {
            Some(p) if p > 90. => StackLevel::Danger,
            Some(p) if p > 75. => StackLevel::Warn,
            Some(_) => StackLevel::Ok,
            // FreeRTOS reports only the high-water mark: under 16 words
            // left is a near-overflow on any port.
            None => match self.stack_free {
                Some(f) if f < 16 => StackLevel::Danger,
                Some(f) if f < 32 => StackLevel::Warn,
                Some(_) => StackLevel::Ok,
                None => StackLevel::Unknown,
            },
        }
    }
}

/// The latest known state of every task, updated line by line.
#[derive(Debug, Clone, Default)]
pub struct TaskTable {
    rows: BTreeMap<String, TaskRow>,
    pub updates: u64,
}

impl TaskTable {
    pub fn rows(&self) -> Vec<&TaskRow> {
        let mut v: Vec<&TaskRow> = self.rows.values().collect();
        v.sort_by(|a, b| {
            b.priority
                .unwrap_or(i64::MIN)
                .cmp(&a.priority.unwrap_or(i64::MIN))
                .then_with(|| a.name.cmp(&b.name))
        });
        v
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    fn row(&mut self, name: &str) -> Option<&mut TaskRow> {
        let name: String = name.chars().take(NAME_MAX).collect();
        if name.is_empty() || name.chars().any(char::is_control) {
            return None;
        }
        if !self.rows.contains_key(&name) && self.rows.len() >= TASKS_MAX {
            return None;
        }
        self.updates += 1;
        Some(
            self.rows
                .entry(name.clone())
                .or_insert_with(|| TaskRow::new(&name)),
        )
    }

    /// Feed one line; returns whether it was understood.
    pub fn feed(&mut self, line: &str) -> bool {
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(rest) = line.trim_start().strip_prefix("lowlvl:task ") {
            return self.feed_lowlvl(rest);
        }
        if line.contains(": STACK: unused ") {
            return self.feed_zephyr(line);
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        // vTaskList: name state prio hwm num
        if f.len() == 5
            && f[1].len() == 1
            && "XRBSD".contains(f[1])
            && f[2..].iter().all(|x| x.parse::<u64>().is_ok())
        {
            let (state, prio, free) =
                (TaskState::parse(f[1]), f[2].parse().ok(), f[3].parse().ok());
            if let Some(r) = self.row(f[0]) {
                r.state = state;
                r.priority = prio;
                r.stack_free = free;
            }
            return true;
        }
        // vTaskGetRunTimeStats: name abs pct%
        if f.len() == 3
            && f[1].parse::<u64>().is_ok()
            && let Some(p) = f[2].strip_suffix('%')
        {
            let pct = p.trim_start_matches('<').parse::<f64>().ok();
            if let Some(r) = self.row(f[0]) {
                r.cpu = pct.filter(|p| p.is_finite());
            }
            return pct.is_some();
        }
        false
    }

    fn feed_lowlvl(&mut self, rest: &str) -> bool {
        let mut kv = BTreeMap::new();
        for pair in rest.split_whitespace() {
            if let Some((k, v)) = pair.split_once('=') {
                kv.insert(k, v);
            }
        }
        let Some(name) = kv.get("name").copied() else {
            return false;
        };
        let num = |k: &str| kv.get(k).and_then(|v| v.parse::<u64>().ok());
        let (state, prio, size, used, free) = (
            kv.get("state").map(|s| TaskState::parse(s)),
            kv.get("prio").and_then(|v| v.parse::<i64>().ok()),
            num("stack"),
            num("used"),
            num("free"),
        );
        let cpu = kv
            .get("cpu")
            .and_then(|v| v.trim_end_matches('%').parse::<f64>().ok())
            .filter(|c| c.is_finite() && *c >= 0.);
        let Some(r) = self.row(name) else {
            return false;
        };
        if let Some(s) = state {
            r.state = s;
        }
        r.priority = prio.or(r.priority);
        r.stack_size = size.or(r.stack_size);
        r.stack_used = used.or(r.stack_used);
        r.stack_free = free.or(r.stack_free);
        r.cpu = cpu.or(r.cpu);
        true
    }

    fn feed_zephyr(&mut self, line: &str) -> bool {
        let Some((name, rest)) = line.split_once(": STACK: unused ") else {
            return false;
        };
        let nums: Vec<u64> = rest
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect();
        // unused, usage, size, pct, cpu
        if nums.len() < 3 {
            return false;
        }
        let cpu = rest
            .split_once("CPU:")
            .and_then(|(_, c)| c.trim().trim_end_matches('%').trim().parse::<f64>().ok());
        let Some(r) = self.row(name.trim()) else {
            return false;
        };
        r.stack_free = Some(nums[0]);
        r.stack_used = Some(nums[1]);
        r.stack_size = Some(nums[2]);
        if cpu.is_some() {
            r.cpu = cpu;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanKind {
    Run,
    Block,
    Isr,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub lane: usize,
    pub start: f64,
    pub end: f64,
    pub kind: SpanKind,
}

/// Lanes (one per task or ISR) and closed spans, in microseconds.
#[derive(Debug, Clone, Default)]
pub struct Timeline {
    pub lanes: Vec<String>,
    pub spans: Vec<Span>,
    open: BTreeMap<(usize, u8), f64>,
    running: Option<usize>,
    last: f64,
    pub events: u64,
}

/// Spans kept; older ones are dropped first.
const SPANS_MAX: usize = 50_000;
const LANES_MAX: usize = 64;

impl Timeline {
    fn lane(&mut self, name: &str) -> Option<usize> {
        let name: String = name.chars().take(NAME_MAX).collect();
        if let Some(i) = self.lanes.iter().position(|l| *l == name) {
            return Some(i);
        }
        if self.lanes.len() >= LANES_MAX || name.is_empty() {
            return None;
        }
        self.lanes.push(name);
        Some(self.lanes.len() - 1)
    }

    fn close(&mut self, lane: usize, kind: SpanKind, t: f64) {
        let key = (lane, kind as u8);
        if let Some(start) = self.open.remove(&key)
            && t >= start
        {
            if self.spans.len() >= SPANS_MAX {
                self.spans.drain(..SPANS_MAX / 10);
            }
            self.spans.push(Span {
                lane,
                start,
                end: t,
                kind,
            });
        }
    }

    fn open(&mut self, lane: usize, kind: SpanKind, t: f64) {
        self.open.entry((lane, kind as u8)).or_insert(t);
    }

    /// Feed one line; returns whether it was a trace event.
    pub fn feed(&mut self, line: &str) -> bool {
        let Some(rest) = line.trim().strip_prefix("lowlvl:trace ") else {
            return false;
        };
        let mut it = rest.split_whitespace();
        let (Some(t), Some(ev), Some(name)) = (
            it.next().and_then(|t| t.parse::<f64>().ok()),
            it.next(),
            it.next(),
        ) else {
            return false;
        };
        // Malformed or out-of-order timestamps are ignored, not panicked on.
        if !t.is_finite() || t < 0. || t < self.last {
            return false;
        }
        let isr = matches!(ev, "isr" | "isr_end");
        let lane_name = if isr {
            format!("ISR {name}")
        } else {
            name.to_string()
        };
        let Some(lane) = self.lane(&lane_name) else {
            return false;
        };
        self.last = t;
        self.events += 1;
        match ev {
            "in" => {
                if let Some(prev) = self.running.take()
                    && prev != lane
                {
                    self.close(prev, SpanKind::Run, t);
                }
                self.close(lane, SpanKind::Block, t);
                self.open(lane, SpanKind::Run, t);
                self.running = Some(lane);
            }
            "out" | "ready" => {
                self.close(lane, SpanKind::Run, t);
                self.close(lane, SpanKind::Block, t);
                if self.running == Some(lane) {
                    self.running = None;
                }
            }
            "block" => {
                self.close(lane, SpanKind::Run, t);
                if self.running == Some(lane) {
                    self.running = None;
                }
                self.open(lane, SpanKind::Block, t);
            }
            "isr" => self.open(lane, SpanKind::Isr, t),
            "isr_end" => self.close(lane, SpanKind::Isr, t),
            _ => {
                self.events -= 1;
                return false;
            }
        }
        true
    }

    /// Time covered by closed spans, plus still-open spans up to the last event.
    pub fn bounds(&self) -> Option<(f64, f64)> {
        let start = self
            .spans
            .iter()
            .map(|s| s.start)
            .chain(self.open.values().copied())
            .reduce(f64::min)?;
        Some((start, self.last.max(start)))
    }

    /// Spans overlapping `[from, to]`, with open spans ending at the last event.
    pub fn visible(&self, from: f64, to: f64) -> Vec<Span> {
        let kinds = [SpanKind::Run, SpanKind::Block, SpanKind::Isr];
        self.spans
            .iter()
            .copied()
            .chain(self.open.iter().map(|(&(lane, k), &start)| Span {
                lane,
                start,
                end: self.last,
                kind: kinds[k as usize],
            }))
            .filter(|s| s.end >= from && s.start <= to)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freertos_task_list_and_stats() {
        let mut t = TaskTable::default();
        for l in [
            "adc             X       3       112     2",
            "uart            B       2       12      3\r",
            "IDLE            R       0       100     1",
            "adc             3410    45%",
            "uart            12      <1%",
            "garbage line here",
        ] {
            t.feed(l);
        }
        let rows = t.rows();
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["adc", "uart", "IDLE"]
        );
        assert_eq!(rows[0].state, TaskState::Running);
        assert_eq!(rows[0].cpu, Some(45.));
        assert_eq!(rows[1].stack_level(), StackLevel::Danger);
        assert_eq!(rows[2].stack_level(), StackLevel::Ok);
        assert_eq!(rows[1].cpu, Some(1.));
    }

    #[test]
    fn lowlvl_and_zephyr_rows_with_thresholds() {
        let mut t = TaskTable::default();
        assert!(t.feed("lowlvl:task name=sensor state=blocked prio=4 stack=1024 used=700 cpu=3.5"));
        assert!(t.feed("lowlvl:task name=radio state=running prio=5 stack=1000 used=800"));
        assert!(t.feed("lowlvl:task name=log state=ready prio=1 stack=1000 used=950"));
        assert!(
            t.feed(" main                : STACK: unused 2104 usage 2008 / 4112 (48 %); CPU: 7 %")
        );
        assert!(!t.feed("lowlvl:task state=running"));
        let get = |n: &str| t.rows().into_iter().find(|r| r.name == n).unwrap().clone();
        assert_eq!(get("sensor").stack_level(), StackLevel::Ok);
        assert_eq!(get("radio").stack_level(), StackLevel::Warn);
        assert_eq!(get("log").stack_level(), StackLevel::Danger);
        let main = get("main");
        assert_eq!(
            (main.stack_size, main.stack_used, main.cpu),
            (Some(4112), Some(2008), Some(7.))
        );
        assert!((main.stack_pct().unwrap() - 48.83).abs() < 0.1);
    }

    #[test]
    fn malformed_input_never_panics() {
        let mut t = TaskTable::default();
        let mut tl = Timeline::default();
        for l in [
            "",
            "lowlvl:task",
            "lowlvl:task name=",
            "lowlvl:task name=x stack=0 used=9",
            "lowlvl:task name=\u{7} ",
            ": STACK: unused ",
            "x : STACK: unused 1",
            "lowlvl:trace",
            "lowlvl:trace NaN in a",
            "lowlvl:trace -1 in a",
            "lowlvl:trace 5 dance a",
            "lowlvl:trace 1e400 in a",
            "a X 1 2",
            "a 1 nan%",
        ] {
            t.feed(l);
            tl.feed(l);
        }
        for r in t.rows() {
            let _ = (r.stack_pct(), r.stack_level());
        }
        assert!(tl.spans.is_empty());
        assert!(tl.bounds().is_none());
        assert!(tl.visible(0., 1e9).is_empty());
        for i in 0..400 {
            t.feed(&format!("lowlvl:task name=t{i} stack=10 used=1"));
        }
        assert!(t.rows().len() <= TASKS_MAX);
    }

    #[test]
    fn timeline_spans() {
        let mut tl = Timeline::default();
        for l in [
            "lowlvl:trace 0 in idle",
            "lowlvl:trace 100 in sensor",
            "lowlvl:trace 150 isr uart",
            "lowlvl:trace 160 isr_end uart",
            "lowlvl:trace 300 block sensor",
            "lowlvl:trace 300 in idle",
            "lowlvl:trace 250 in late", // out of order: ignored
            "lowlvl:trace 900 ready sensor",
            "lowlvl:trace 900 in sensor",
        ] {
            tl.feed(l);
        }
        assert_eq!(tl.lanes, ["idle", "sensor", "ISR uart"]);
        let has = |lane, kind, s, e| {
            tl.spans
                .iter()
                .any(|x| x.lane == lane && x.kind == kind && x.start == s && x.end == e)
        };
        assert!(has(0, SpanKind::Run, 0., 100.));
        assert!(has(1, SpanKind::Run, 100., 300.));
        assert!(has(2, SpanKind::Isr, 150., 160.));
        assert!(has(1, SpanKind::Block, 300., 900.));
        assert!(has(0, SpanKind::Run, 300., 900.));
        assert_eq!(tl.bounds(), Some((0., 900.)));
        assert_eq!(tl.visible(140., 170.).len(), 2);
        for i in 0..70 {
            tl.feed(&format!("lowlvl:trace {} in task{i}", 1000 + i));
        }
        assert!(tl.lanes.len() <= LANES_MAX);
    }
}
