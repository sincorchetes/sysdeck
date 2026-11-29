//! CPU percentages of processes from the ticks of successive readings.

use std::collections::HashMap;

use super::{ProcessSnapshot, ProcessUsage};

#[derive(Debug, Default)]
pub struct ProcessSampler {
    last_machine: u64,
    /// Ticks per process, keyed by pid and start time so a reused pid starts afresh.
    last: HashMap<(u32, u64), u64>,
}

impl ProcessSampler {
    /// Turns a reading into usages, using the difference with the previous call.
    pub fn usage(&mut self, snapshot: ProcessSnapshot) -> Vec<ProcessUsage> {
        let per_core = snapshot.machine_ticks.saturating_sub(self.last_machine) as f64
            / snapshot.cores.max(1) as f64;
        let first = self.last.is_empty();
        let mut now = HashMap::with_capacity(snapshot.processes.len());
        let usages = snapshot
            .processes
            .into_iter()
            .map(|process| {
                let key = (process.pid, process.start_ticks);
                now.insert(key, process.cpu_ticks);
                let cpu_percent = self
                    .last
                    .get(&key)
                    .filter(|_| !first && per_core > 0.0)
                    .map(|before| {
                        process.cpu_ticks.saturating_sub(*before) as f64 / per_core * 100.0
                    });
                ProcessUsage {
                    process,
                    cpu_percent,
                }
            })
            .collect();
        self.last = now;
        self.last_machine = snapshot.machine_ticks;
        usages
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::process::RawProcess;

    fn proc(pid: u32, start: u64, ticks: u64) -> RawProcess {
        RawProcess {
            pid,
            start_ticks: start,
            cpu_ticks: ticks,
            ..RawProcess::default()
        }
    }

    fn snap(machine: u64, cores: usize, procs: Vec<RawProcess>) -> ProcessSnapshot {
        ProcessSnapshot {
            processes: procs,
            machine_ticks: machine,
            cores,
        }
    }

    #[test]
    fn the_first_reading_has_no_percentages() {
        let usage = ProcessSampler::default().usage(snap(400, 4, vec![proc(1, 0, 50)]));
        assert_eq!(usage[0].cpu_percent, None);
    }

    #[test]
    fn one_busy_core_is_one_hundred_percent() {
        let mut sampler = ProcessSampler::default();
        sampler.usage(snap(400, 4, vec![proc(1, 0, 10), proc(2, 0, 0)]));
        // 4 cores x 100 ticks elapsed: 100 ticks per core.
        let usage = sampler.usage(snap(800, 4, vec![proc(1, 0, 110), proc(2, 0, 25)]));
        assert_eq!(usage[0].cpu_percent, Some(100.0));
        assert_eq!(usage[1].cpu_percent, Some(25.0));
    }

    #[test]
    fn a_new_process_or_a_reused_pid_starts_without_a_percentage() {
        let mut sampler = ProcessSampler::default();
        sampler.usage(snap(100, 1, vec![proc(1, 5, 10)]));
        let usage = sampler.usage(snap(200, 1, vec![proc(1, 9, 90), proc(2, 9, 90)]));
        assert_eq!(usage[0].cpu_percent, None);
        assert_eq!(usage[1].cpu_percent, None);
    }

    #[test]
    fn no_elapsed_machine_time_gives_no_percentage() {
        let mut sampler = ProcessSampler::default();
        sampler.usage(snap(100, 1, vec![proc(1, 0, 10)]));
        assert_eq!(
            sampler.usage(snap(100, 1, vec![proc(1, 0, 20)]))[0].cpu_percent,
            None
        );
    }

    #[test]
    fn a_counter_that_went_backwards_reads_zero() {
        let mut sampler = ProcessSampler::default();
        sampler.usage(snap(100, 1, vec![proc(1, 0, 50)]));
        let usage = sampler.usage(snap(200, 1, vec![proc(1, 0, 10)]));
        assert_eq!(usage[0].cpu_percent, Some(0.0));
    }
}
