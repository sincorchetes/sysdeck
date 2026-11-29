//! The detail of one process: its latest figures and the history since it was opened.

use sysdeck_core::host::process::ProcessUsage;

use crate::history::History;

#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    /// The process as last seen; kept after it exits.
    pub latest: ProcessUsage,
    pub cpu: History,
    /// Resident memory in bytes.
    pub memory: History,
    /// Whether the process has left the list since the detail was opened.
    pub gone: bool,
}

impl Detail {
    pub fn open(usage: &ProcessUsage) -> Self {
        let mut detail = Self {
            latest: usage.clone(),
            cpu: History::default(),
            memory: History::default(),
            gone: false,
        };
        detail.record(usage);
        detail
    }

    /// Takes the newest list: records the process, or notes that it is gone. Pids are
    /// reused, so the start time has to match too.
    pub fn observe(&mut self, list: &[ProcessUsage]) {
        let mine = &self.latest.process;
        let found = list
            .iter()
            .find(|u| u.process.pid == mine.pid && u.process.start_ticks == mine.start_ticks);
        match found {
            Some(usage) => self.record(usage),
            None => self.gone = true,
        }
    }

    fn record(&mut self, usage: &ProcessUsage) {
        if let Some(cpu) = usage.cpu_percent {
            self.cpu.push(cpu);
        }
        self.memory.push(usage.process.resident_bytes as f64);
        self.latest = usage.clone();
    }
}

#[cfg(test)]
mod tests;
