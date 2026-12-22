// SPDX-License-Identifier: Apache-2.0
//! The status bar's own-process CPU and memory figures, sampled every two
//! seconds (nothing leaves the machine).

use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub struct Telemetry {
    sys: System,
    pid: Option<Pid>,
    last: Option<Instant>,
    /// CPU use of this process, percent of one core.
    pub cpu: f32,
    /// Resident memory, bytes.
    pub ram: u64,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            sys: System::new(),
            pid: sysinfo::get_current_pid().ok(),
            last: None,
            cpu: 0.0,
            ram: 0,
        }
    }
}

impl Telemetry {
    /// Refresh when two seconds have passed; true if the figures changed.
    pub fn poll(&mut self) -> bool {
        let Some(pid) = self.pid else {
            return false;
        };
        if self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return false;
        }
        self.last = Some(Instant::now());
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let Some(p) = self.sys.process(pid) else {
            return false;
        };
        let (cpu, ram) = (p.cpu_usage(), p.memory());
        let changed = (cpu - self.cpu).abs() > 0.05 || ram != self.ram;
        (self.cpu, self.ram) = (cpu, ram);
        changed
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_this_process() {
        let mut t = super::Telemetry::default();
        t.poll();
        assert!(t.ram > 1 << 20, "resident memory: {}", t.ram);
        assert!(!t.poll(), "a second poll within 2 s is skipped");
    }
}
