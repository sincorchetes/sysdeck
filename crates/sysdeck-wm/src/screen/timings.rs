//! How long composing each frame takes, to be measured and not felt. It is the time of the
//! processor to prepare a frame, not the time the card then takes to draw it.

use std::collections::VecDeque;
use std::time::Duration;

/// How many of the last frames are remembered.
const KEPT: usize = 4096;

#[derive(Default)]
pub struct Timings {
    last: VecDeque<Duration>,
    composed: u64,
    scanned_out: u64,
    overlays: u64,
    waits: u64,
    longest_wait: Duration,
}

impl Timings {
    /// The thread waited for the card to finish a frame, which the kernel could not be told to do.
    pub fn waited(&mut self, took: Duration) {
        self.waits = self.waits.saturating_add(1);
        self.longest_wait = self.longest_wait.max(took);
    }

    /// How a frame reached the screen: composed by us, or a program's own buffer shown by the
    /// primary plane with no drawing, plus the programs shown by planes of their own.
    pub fn plane(&mut self, scanned_out: bool, overlays: usize) {
        let counter = if scanned_out {
            &mut self.scanned_out
        } else {
            &mut self.composed
        };
        *counter = counter.saturating_add(1);
        let overlays = u64::try_from(overlays).unwrap_or(u64::MAX);
        self.overlays = self.overlays.saturating_add(overlays);
    }

    pub fn planes(&self) -> String {
        format!(
            "composed {} scanned_out {} overlay_elements {} waits {} longest_wait_us {}",
            self.composed,
            self.scanned_out,
            self.overlays,
            self.waits,
            self.longest_wait.as_micros()
        )
    }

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
    fn frames_are_told_apart_by_how_they_reached_the_screen() {
        let mut timings = Timings::default();
        timings.plane(false, 0);
        timings.plane(true, 2);
        timings.plane(true, 1);
        timings.waited(Duration::from_micros(300));
        timings.waited(Duration::from_micros(120));
        assert_eq!(
            timings.planes(),
            "composed 1 scanned_out 2 overlay_elements 3 waits 2 longest_wait_us 300"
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
