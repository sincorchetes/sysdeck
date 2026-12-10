//! How long composing each frame takes, to be measured and not felt. It is the time of the
//! processor to prepare a frame, not the time the card then takes to draw it.

use std::collections::VecDeque;
use std::time::Duration;

/// How many of the last frames are remembered.
const KEPT: usize = 4096;

#[derive(Default)]
pub struct Timings {
    last: VecDeque<Duration>,
}

impl Timings {
    pub fn add(&mut self, took: Duration) {
        if self.last.len() >= KEPT {
            self.last.pop_front();
        }
        self.last.push_back(took);
    }

    pub fn summary(&self) -> String {
        let mut sorted: Vec<Duration> = self.last.iter().copied().collect();
        sorted.sort_unstable();
        let at = |percent: usize| {
            let index = sorted.len().saturating_sub(1).saturating_mul(percent) / 100;
            sorted.get(index).copied().unwrap_or_default().as_micros()
        };
        format!(
            "frames {} median_us {} p99_us {} max_us {}",
            sorted.len(),
            at(50),
            at(99),
            at(100)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_says_the_middle_the_tail_and_the_worst() {
        let mut timings = Timings::default();
        assert_eq!(timings.summary(), "frames 0 median_us 0 p99_us 0 max_us 0");
        for micros in (1..=101).rev() {
            timings.add(Duration::from_micros(micros));
        }
        assert_eq!(
            timings.summary(),
            "frames 101 median_us 51 p99_us 100 max_us 101"
        );
    }

    #[test]
    fn only_the_last_frames_are_kept() {
        let mut timings = Timings::default();
        timings.add(Duration::from_secs(1));
        for _ in 0..KEPT {
            timings.add(Duration::from_micros(2));
        }
        assert_eq!(
            timings.summary(),
            "frames 4096 median_us 2 p99_us 2 max_us 2"
        );
    }
}
