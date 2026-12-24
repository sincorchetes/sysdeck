//! The last values of one measure, and what to say of them.

use std::collections::VecDeque;
use std::time::Duration;

/// How many of the last values are remembered.
pub const KEPT: usize = 4096;

#[derive(Default)]
pub struct Samples {
    last: VecDeque<Duration>,
}

/// The middle, the tail and the worst of what is remembered, in microseconds.
pub struct Spread {
    pub count: usize,
    pub median_us: u128,
    pub p99_us: u128,
    pub max_us: u128,
}

impl Samples {
    pub fn add(&mut self, took: Duration) {
        if self.last.len() >= KEPT {
            self.last.pop_front();
        }
        self.last.push_back(took);
    }

    pub fn spread(&self) -> Spread {
        let mut sorted: Vec<Duration> = self.last.iter().copied().collect();
        sorted.sort_unstable();
        let at = |percent: usize| {
            let index = sorted.len().saturating_sub(1).saturating_mul(percent) / 100;
            sorted.get(index).copied().unwrap_or_default().as_micros()
        };
        Spread {
            count: sorted.len(),
            median_us: at(50),
            p99_us: at(99),
            max_us: at(100),
        }
    }
}

impl Spread {
    /// `n 3 median_us 1 p99_us 2 max_us 2`.
    pub fn told(&self) -> String {
        format!(
            "n {} median_us {} p99_us {} max_us {}",
            self.count, self.median_us, self.p99_us, self.max_us
        )
    }
}
