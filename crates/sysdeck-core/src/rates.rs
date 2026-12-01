//! How fast a unit reads and writes the disk and sends and receives over the network.
//!
//! systemd only says how much, in counters that add up from the start; to find who is
//! hammering the disk *now* the counters of two readings are subtracted and divided by the
//! time between them, as the CPU is. Nothing here reads anything: it works on the
//! [`UnitUsage`] the D-Bus reading filled.

use std::{collections::HashMap, time::Instant};

use crate::usage::{UnitUsage, identity};

/// Less than this, in bytes a second, a unit is not doing anything worth a row: a few
/// bytes now and then is what an idle service still does.
const IDLE_BELOW: f64 = 1024.0;

/// Bytes a second since the previous reading; `None` where there is nothing to compare
/// (the first reading, or a unit that systemd does not account for).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rates {
    pub io_read: Option<f64>,
    pub io_write: Option<f64>,
    pub net_in: Option<f64>,
    pub net_out: Option<f64>,
}

impl Rates {
    /// Disk traffic, read and write together; `None` when neither is known.
    pub fn io(&self) -> Option<f64> {
        sum(self.io_read, self.io_write)
    }

    /// Network traffic, in and out together; `None` when neither is known.
    pub fn net(&self) -> Option<f64> {
        sum(self.net_in, self.net_out)
    }

    /// Whether the unit moves next to no data over the disk and the network.
    pub fn is_idle(&self) -> bool {
        [self.io(), self.net()]
            .into_iter()
            .all(|rate| rate.is_none_or(|bytes| bytes < IDLE_BELOW))
    }
}

fn sum(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
    }
}

/// The counters of one unit at one reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Counters {
    io_read: Option<u64>,
    io_write: Option<u64>,
    net_in: Option<u64>,
    net_out: Option<u64>,
}

impl Counters {
    fn of(unit: &UnitUsage) -> Self {
        Self {
            io_read: unit.io_read_bytes,
            io_write: unit.io_write_bytes,
            net_in: unit.ip_in_bytes,
            net_out: unit.ip_out_bytes,
        }
    }
}

/// Derives the rates of every unit from the counters of successive readings.
#[derive(Debug, Default)]
pub struct RateSampler {
    last: Option<(Instant, HashMap<String, Counters>)>,
}

impl RateSampler {
    /// Fills `rates` of every unit from the difference with the previous call.
    pub fn fill(&mut self, units: &mut [UnitUsage], now: Instant) {
        let seconds = self.last.as_ref().map_or(0.0, |(at, _)| {
            now.saturating_duration_since(*at).as_secs_f64()
        });
        for unit in units.iter_mut() {
            let before = self
                .last
                .as_ref()
                .and_then(|(_, counters)| counters.get(identity(unit)));
            unit.rates = match before {
                Some(before) if seconds > 0.0 => rates(before, &Counters::of(unit), seconds),
                _ => Rates::default(),
            };
        }
        let counters = units
            .iter()
            .map(|unit| (identity(unit).to_owned(), Counters::of(unit)))
            .collect();
        self.last = Some((now, counters));
    }
}

fn rates(before: &Counters, now: &Counters, seconds: f64) -> Rates {
    let rate = |before: Option<u64>, now: Option<u64>| {
        // A counter that went down is a unit that started again: nothing moved.
        Some(now?.saturating_sub(before?) as f64 / seconds)
    };
    Rates {
        io_read: rate(before.io_read, now.io_read),
        io_write: rate(before.io_write, now.io_write),
        net_in: rate(before.net_in, now.net_in),
        net_out: rate(before.net_out, now.net_out),
    }
}

#[cfg(test)]
mod tests;
