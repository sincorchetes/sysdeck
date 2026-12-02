//! How each sensor has gone: the last few minutes of readings, bounded.

use std::collections::{HashMap, VecDeque};

use crate::model::Snapshot;

/// Readings kept for each sensor: five minutes at one a second.
pub const KEPT: usize = 300;

#[derive(Debug, Default)]
pub struct History {
    series: HashMap<String, VecDeque<f64>>,
}

impl History {
    /// Adds a reading of every sensor and forgets those that are gone.
    pub fn push(&mut self, snapshot: &Snapshot) {
        self.series
            .retain(|id, _| snapshot.sensors.iter().any(|s| &s.id == id));
        for sensor in &snapshot.sensors {
            let line = self.series.entry(sensor.id.clone()).or_default();
            if line.len() == KEPT {
                line.pop_front();
            }
            line.push_back(sensor.value);
        }
    }

    pub fn series(&self, id: &str) -> Vec<f64> {
        self.series
            .get(id)
            .map_or(vec![], |l| l.iter().copied().collect())
    }

    /// Lowest, highest and average of what was kept.
    pub fn summary(&self, id: &str) -> Option<(f64, f64, f64)> {
        let line = self.series.get(id).filter(|l| !l.is_empty())?;
        let (low, high) = line
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        Some((low, high, line.iter().sum::<f64>() / line.len() as f64))
    }
}

#[cfg(test)]
mod tests;
