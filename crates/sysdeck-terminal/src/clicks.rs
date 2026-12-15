//! Tells a double click from two single ones: crossterm reports presses, not clicks.

use std::time::{Duration, Instant};

/// How long after a press the next one on the same cell still makes a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Debug, Default)]
pub struct Clicks {
    last: Option<(Instant, u16, u16)>,
}

impl Clicks {
    /// Records a press and says whether it is the second of a double click. A third
    /// press starts over, so it is a first one.
    pub fn is_double(&mut self, now: Instant, column: u16, row: u16) -> bool {
        let double = self.last.is_some_and(|(at, last_column, last_row)| {
            (last_column, last_row) == (column, row)
                && now.saturating_duration_since(at) <= DOUBLE_CLICK
        });
        self.last = (!double).then_some((now, column, row));
        double
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn two_quick_presses_on_one_cell_are_a_double_click() {
        let (mut clicks, now) = (Clicks::default(), Instant::now());
        assert!(!clicks.is_double(now, 3, 4));
        assert!(clicks.is_double(later(now, 400), 3, 4));
    }

    #[test]
    fn a_slow_second_press_is_a_first_one() {
        let (mut clicks, now) = (Clicks::default(), Instant::now());
        assert!(!clicks.is_double(now, 3, 4));
        assert!(!clicks.is_double(later(now, 401), 3, 4));
        assert!(clicks.is_double(later(now, 500), 3, 4));
    }

    #[test]
    fn a_press_on_another_cell_is_a_first_one() {
        let (mut clicks, now) = (Clicks::default(), Instant::now());
        assert!(!clicks.is_double(now, 3, 4));
        assert!(!clicks.is_double(later(now, 10), 4, 4));
        assert!(!clicks.is_double(later(now, 20), 4, 5));
    }

    #[test]
    fn a_third_press_starts_over() {
        let (mut clicks, now) = (Clicks::default(), Instant::now());
        clicks.is_double(now, 1, 1);
        assert!(clicks.is_double(later(now, 10), 1, 1));
        assert!(!clicks.is_double(later(now, 20), 1, 1));
    }
}
