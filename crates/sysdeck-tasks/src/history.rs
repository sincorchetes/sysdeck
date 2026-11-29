//! A bounded run of recent readings, oldest first, for the graphs.

/// Enough for a 250-column graph (two readings per column) at one reading a second.
pub const CAPACITY: usize = 500;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct History {
    values: Vec<f64>,
}

impl History {
    /// Adds the newest reading, forgetting the oldest ones beyond [`CAPACITY`].
    pub fn push(&mut self, value: f64) {
        self.values.push(value);
        self.values
            .drain(..self.values.len().saturating_sub(CAPACITY));
    }

    pub fn values(&self) -> &[f64] {
        &self.values
    }

    pub fn latest(&self) -> Option<f64> {
        self.values.last().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_kept_oldest_first() {
        let mut history = History::default();
        history.push(1.0);
        history.push(2.0);
        assert_eq!(history.values(), [1.0, 2.0]);
        assert_eq!(history.latest(), Some(2.0));
    }

    #[test]
    fn a_new_history_is_empty() {
        let history = History::default();
        assert!(history.is_empty());
        assert_eq!(history.latest(), None);
    }

    #[test]
    fn a_history_with_a_reading_is_not_empty() {
        let mut history = History::default();
        history.push(0.0);
        assert!(!history.is_empty());
    }

    #[test]
    fn the_oldest_readings_are_dropped_past_the_capacity() {
        let mut history = History::default();
        for i in 0..CAPACITY + 3 {
            history.push(i as f64);
        }
        assert_eq!(history.values().len(), CAPACITY);
        assert_eq!(history.values()[0], 3.0);
        assert_eq!(history.latest(), Some((CAPACITY + 2) as f64));
    }

    #[test]
    fn exactly_the_capacity_drops_nothing() {
        let mut history = History::default();
        for i in 0..CAPACITY {
            history.push(i as f64);
        }
        assert_eq!(history.values()[0], 0.0);
    }
}
