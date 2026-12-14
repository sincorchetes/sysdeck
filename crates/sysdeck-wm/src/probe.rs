//! What a resize with the pointer costs, to be measured and not felt: how long the program
//! takes to answer each size asked, and how long we take to handle each movement.

use std::env;
use std::time::{Duration, Instant};

/// How many samples of each kind one drag remembers.
const KEPT: usize = 8192;

const SWITCH: &str = "SYSDECK_WM_TIMINGS";

#[derive(Default)]
pub struct ResizeProbe {
    asked_at: Option<Instant>,
    answers: Vec<Duration>,
    handling: Vec<Duration>,
    movements: u64,
}

impl ResizeProbe {
    /// A size was asked of the program.
    pub fn asked(&mut self) {
        self.asked_at = Some(Instant::now());
    }

    /// The program committed: it answers the size asked, if one was waiting.
    pub fn answered(&mut self) {
        if let Some(asked_at) = self.asked_at.take() {
            push(&mut self.answers, asked_at.elapsed());
        }
    }

    /// One movement of the pointer was handled, from the start it was given at.
    pub fn handled(&mut self, started: Instant) {
        self.movements = self.movements.saturating_add(1);
        push(&mut self.handling, started.elapsed());
    }

    pub fn summary(&self) -> String {
        format!(
            "resize: movements {} asks answered {} answer_us [{}] handling_us [{}]",
            self.movements,
            self.answers.len(),
            spread(&self.answers),
            spread(&self.handling)
        )
    }

    /// Says the summary on the error output, if the user asked for measurements.
    pub fn report(&self) {
        if env::var_os(SWITCH).is_some() && self.movements > 0 {
            eprintln!("sysdeck-wm: {}", self.summary());
        }
    }
}

fn push(samples: &mut Vec<Duration>, sample: Duration) {
    if samples.len() < KEPT {
        samples.push(sample);
    }
}

fn spread(samples: &[Duration]) -> String {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let at = |percent: usize| {
        let index = sorted.len().saturating_sub(1).saturating_mul(percent) / 100;
        sorted.get(index).copied().unwrap_or_default().as_micros()
    };
    format!("median {} p99 {} max {}", at(50), at(99), at(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_counted_once_and_only_after_a_size_was_asked() {
        let mut probe = ResizeProbe::default();
        probe.answered();
        assert!(probe.answers.is_empty());
        probe.asked();
        probe.answered();
        probe.answered();
        assert_eq!(probe.answers.len(), 1);
    }

    #[test]
    fn the_spread_says_the_middle_the_tail_and_the_worst() {
        assert_eq!(spread(&[]), "median 0 p99 0 max 0");
        let samples: Vec<_> = (1..=101).rev().map(Duration::from_micros).collect();
        assert_eq!(spread(&samples), "median 51 p99 100 max 101");
    }

    #[test]
    fn the_summary_counts_movements_and_answers() {
        let mut probe = ResizeProbe::default();
        probe.handled(Instant::now());
        probe.handled(Instant::now());
        probe.asked();
        probe.answered();
        assert!(
            probe
                .summary()
                .starts_with("resize: movements 2 asks answered 1 ")
        );
    }

    #[test]
    fn samples_stop_at_the_limit() {
        let mut samples = Vec::new();
        for _ in 0..KEPT + 5 {
            push(&mut samples, Duration::from_micros(1));
        }
        assert_eq!(samples.len(), KEPT);
    }
}
