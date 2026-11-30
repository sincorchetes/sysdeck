//! Per-core CPU percentages from the cumulative ticks of successive readings.

use super::{CpuTimes, HostSnapshot, HostUsage};

#[derive(Debug, Default)]
pub struct CoreSampler {
    last: Vec<CpuTimes>,
}

impl CoreSampler {
    /// Turns a reading into meter figures, using the difference with the previous call.
    pub fn usage(&mut self, snapshot: HostSnapshot) -> HostUsage {
        let cores = snapshot
            .cores
            .iter()
            .enumerate()
            .map(|(i, now)| self.last.get(i).and_then(|before| percent(before, now)))
            .collect();
        self.last = snapshot.cores;
        HostUsage {
            cores,
            memory: snapshot.memory,
            load: snapshot.load,
            uptime: snapshot.uptime,
            pressure: snapshot.pressure,
        }
    }
}

/// `None` when no time passed between the two readings.
fn percent(before: &CpuTimes, now: &CpuTimes) -> Option<f64> {
    let total = now.total.saturating_sub(before.total);
    (total > 0).then(|| now.busy.saturating_sub(before.busy) as f64 / total as f64 * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(cores: &[(u64, u64)]) -> HostSnapshot {
        HostSnapshot {
            cores: cores
                .iter()
                .map(|&(busy, total)| CpuTimes { busy, total })
                .collect(),
            ..HostSnapshot::default()
        }
    }

    #[test]
    fn the_pressure_goes_through_as_the_kernel_said_it() {
        use crate::host::pressure::{Averages, Pressure, Stall};

        let stall = Stall {
            some: Averages {
                ten_seconds: 9.5,
                minute: 1.0,
                five_minutes: 0.5,
            },
            full: None,
        };
        let reading = HostSnapshot {
            pressure: Pressure {
                io: Some(stall),
                ..Pressure::default()
            },
            ..snapshot(&[(1, 2)])
        };

        let usage = CoreSampler::default().usage(reading);

        assert_eq!(usage.pressure.io, Some(stall));
        assert_eq!(usage.pressure.cpu, None);
    }

    #[test]
    fn the_first_reading_has_no_percentages() {
        let usage = CoreSampler::default().usage(snapshot(&[(5, 10), (1, 10)]));
        assert_eq!(usage.cores, [None, None]);
    }

    #[test]
    fn busy_ticks_over_elapsed_ticks_is_the_percentage() {
        let mut sampler = CoreSampler::default();
        sampler.usage(snapshot(&[(100, 200), (0, 200)]));
        let usage = sampler.usage(snapshot(&[(125, 300), (100, 300)]));
        assert_eq!(usage.cores, [Some(25.0), Some(100.0)]);
    }

    #[test]
    fn a_core_with_no_elapsed_ticks_has_no_percentage() {
        let mut sampler = CoreSampler::default();
        sampler.usage(snapshot(&[(1, 10)]));
        assert_eq!(sampler.usage(snapshot(&[(1, 10)])).cores, [None]);
    }

    #[test]
    fn a_core_that_appears_later_starts_without_a_percentage() {
        let mut sampler = CoreSampler::default();
        sampler.usage(snapshot(&[(0, 10)]));
        let usage = sampler.usage(snapshot(&[(5, 20), (5, 20)]));
        assert_eq!(usage.cores, [Some(50.0), None]);
    }

    #[test]
    fn counters_that_went_backwards_read_zero_or_nothing() {
        let mut sampler = CoreSampler::default();
        sampler.usage(snapshot(&[(90, 100), (90, 100)]));
        let usage = sampler.usage(snapshot(&[(10, 200), (10, 50)]));
        assert_eq!(usage.cores, [Some(0.0), None]);
    }

    #[test]
    fn memory_load_and_uptime_pass_through() {
        let mut reading = snapshot(&[]);
        reading.memory.total = 7;
        reading.load.five = 1.5;
        reading.uptime = std::time::Duration::from_secs(9);
        let usage = CoreSampler::default().usage(reading);
        assert_eq!(usage.memory.total, 7);
        assert_eq!(usage.load.five, 1.5);
        assert_eq!(usage.uptime.as_secs(), 9);
    }
}
