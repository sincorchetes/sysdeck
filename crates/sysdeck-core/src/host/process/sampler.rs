//! CPU percentages and I/O rates of processes from successive readings.

use std::{collections::HashMap, time::Instant};

use super::{IoCounters, IoRate, ProcessSnapshot, ProcessUsage};

/// What a process was at a reading, keyed by pid and start time so a reused pid starts
/// afresh.
type Key = (u32, u64);

#[derive(Debug, Default)]
pub struct ProcessSampler {
    last_machine: u64,
    last: HashMap<Key, u64>,
    last_io: HashMap<Key, IoCounters>,
    last_at: Option<Instant>,
}

impl ProcessSampler {
    /// Turns a reading into usages, using the difference with the previous call.
    pub fn usage(&mut self, snapshot: ProcessSnapshot) -> Vec<ProcessUsage> {
        self.usage_at(snapshot, Instant::now())
    }

    /// Like [`ProcessSampler::usage`], for a reading taken at `now`: the I/O rates need the
    /// time between readings, the CPU is told in ticks.
    pub fn usage_at(&mut self, snapshot: ProcessSnapshot, now: Instant) -> Vec<ProcessUsage> {
        let per_core = snapshot.machine_ticks.saturating_sub(self.last_machine) as f64
            / snapshot.cores.max(1) as f64;
        let first = self.last.is_empty();
        let seconds = self
            .last_at
            .map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f64());
        let mut now_ticks = HashMap::with_capacity(snapshot.processes.len());
        let mut now_io = HashMap::new();
        let usages = snapshot
            .processes
            .into_iter()
            .map(|process| {
                let key = (process.pid, process.start_ticks);
                now_ticks.insert(key, process.cpu_ticks);
                let cpu_percent = self
                    .last
                    .get(&key)
                    .filter(|_| !first && per_core > 0.0)
                    .map(|before| {
                        process.cpu_ticks.saturating_sub(*before) as f64 / per_core * 100.0
                    });
                let io_rate = process.io.and_then(|io| {
                    now_io.insert(key, io);
                    let before = self.last_io.get(&key).filter(|_| seconds > 0.0)?;
                    Some(rate(before, &io, seconds))
                });
                ProcessUsage {
                    process,
                    cpu_percent,
                    io_rate,
                }
            })
            .collect();
        self.last = now_ticks;
        self.last_io = now_io;
        self.last_at = Some(now);
        self.last_machine = snapshot.machine_ticks;
        usages
    }
}

/// A counter that went down is a process that started again; it moved nothing.
fn rate(before: &IoCounters, now: &IoCounters, seconds: f64) -> IoRate {
    IoRate {
        read: now.read_bytes.saturating_sub(before.read_bytes) as f64 / seconds,
        write: now.write_bytes.saturating_sub(before.write_bytes) as f64 / seconds,
    }
}

#[cfg(test)]
mod tests;
