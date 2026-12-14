//! What reading and copying each picture costs, to be measured and not felt. Nothing is kept
//! or said unless `SYSDECK_CAPTURE_TIMINGS` is set.

use std::env;
use std::time::{Duration, Instant};

const SWITCH: &str = "SYSDECK_CAPTURE_TIMINGS";

/// How many pictures are timed before the line about them is said.
const REPORT_EVERY: usize = 120;

pub struct Probe {
    label: &'static str,
    on: bool,
    took: Vec<Duration>,
    bytes: u64,
    since: Instant,
}

impl Probe {
    pub fn new(label: &'static str) -> Self {
        Self::with(label, env::var_os(SWITCH).is_some())
    }

    fn with(label: &'static str, on: bool) -> Self {
        Self {
            label,
            on,
            took: Vec::new(),
            bytes: 0,
            since: Instant::now(),
        }
    }

    /// Does the work, and if asked, times it as the handling of `bytes` bytes.
    pub fn time<T>(&mut self, bytes: usize, work: impl FnOnce() -> T) -> T {
        if !self.on {
            return work();
        }
        let started = Instant::now();
        let done = work();
        self.took.push(started.elapsed());
        self.bytes = self.bytes.saturating_add(bytes as u64);
        if self.took.len() >= REPORT_EVERY {
            eprintln!("sysdeck-capture: {}", self.summary());
            self.took.clear();
            self.bytes = 0;
            self.since = Instant::now();
        }
        done
    }

    fn summary(&self) -> String {
        let count = self.took.len().max(1);
        let seconds = self.since.elapsed().as_secs_f64().max(f64::EPSILON);
        format!(
            "{}: {} pictures, {:.1} a second, {:.1} MB each, took_us [{}]",
            self.label,
            self.took.len(),
            count as f64 / seconds,
            self.bytes as f64 / count as f64 / 1e6,
            spread(&self.took)
        )
    }
}

fn spread(samples: &[Duration]) -> String {
    let mut sorted = samples.to_vec();
    sorted.sort();
    let at = |per_cent: usize| {
        let last = sorted.len().saturating_sub(1);
        let index = (sorted.len() * per_cent / 100).min(last);
        sorted.get(index).map_or(0, Duration::as_micros)
    };
    format!("median {} p99 {} max {}", at(50), at(99), at(100))
}

#[cfg(test)]
mod tests;
