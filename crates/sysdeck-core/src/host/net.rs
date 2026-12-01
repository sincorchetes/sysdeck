//! Network traffic of the machine per interface, from `/proc/net/dev`.
//!
//! The kernel counts the bytes each interface has received and sent since it appeared; how
//! fast they move is the difference between two readings over the time between them, as
//! for the CPU. Pure parsing and arithmetic, no I/O.

use std::{collections::HashMap, time::Instant};

/// What one interface has moved since it appeared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceCounters {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// An interface as the meters show it: its totals, and how fast it moved since the
/// previous reading (`None` on the first one).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InterfaceUsage {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    /// Bytes a second received and sent.
    pub rx_rate: Option<f64>,
    pub tx_rate: Option<f64>,
}

impl InterfaceUsage {
    /// Both directions together; `None` until there is a rate.
    pub fn rate(&self) -> Option<f64> {
        match (self.rx_rate, self.tx_rate) {
            (None, None) => None,
            (rx, tx) => Some(rx.unwrap_or(0.0) + tx.unwrap_or(0.0)),
        }
    }

    /// Whether it has never moved a byte: an interface that is there and unused.
    pub fn is_unused(&self) -> bool {
        self.rx_bytes == 0 && self.tx_bytes == 0
    }
}

/// How many numbers a line has for the received side before the sent side starts:
/// bytes, packets, errs, drop, fifo, frame, compressed, multicast.
const RECEIVED: usize = 8;

/// Reads the text of `/proc/net/dev`: two lines of headers, then `name: ` and the counters
/// of what was received and what was sent.
pub fn parse(text: &str) -> Result<Vec<InterfaceCounters>, String> {
    text.lines()
        .skip(2)
        .filter(|line| !line.trim().is_empty())
        .map(counters)
        .collect()
}

fn counters(line: &str) -> Result<InterfaceCounters, String> {
    let (name, numbers) = line
        .split_once(':')
        .ok_or_else(|| format!("net/dev line without an interface: {line:?}"))?;
    let name = name.trim();
    let fields: Vec<&str> = numbers.split_whitespace().collect();
    let number = |at: usize| -> Result<u64, String> {
        fields
            .get(at)
            .ok_or_else(|| format!("net/dev {name}: too few fields"))?
            .parse()
            .map_err(|e| format!("net/dev {name} field {at}: {e}"))
    };
    Ok(InterfaceCounters {
        name: name.to_owned(),
        rx_bytes: number(0)?,
        tx_bytes: number(RECEIVED)?,
    })
}

/// What each interface had moved at a reading, by its name: bytes received and sent.
type Totals = HashMap<String, (u64, u64)>;

/// Derives how fast each interface moves from the counters of successive readings.
#[derive(Debug, Default)]
pub struct NetSampler {
    last: Option<(Instant, Totals)>,
}

impl NetSampler {
    /// The interfaces with their rates since the previous call, in the order given.
    pub fn usage(
        &mut self,
        now_counters: Vec<InterfaceCounters>,
        now: Instant,
    ) -> Vec<InterfaceUsage> {
        let seconds = self.last.as_ref().map_or(0.0, |(at, _)| {
            now.saturating_duration_since(*at).as_secs_f64()
        });
        let usage = now_counters
            .iter()
            .map(|now_counters| {
                let before = self
                    .last
                    .as_ref()
                    .and_then(|(_, interfaces)| interfaces.get(&now_counters.name));
                let rate = |before: Option<u64>, now: u64| {
                    // A counter that went down is an interface that came back.
                    (seconds > 0.0).then_some(())?;
                    Some(now.saturating_sub(before?) as f64 / seconds)
                };
                InterfaceUsage {
                    name: now_counters.name.clone(),
                    rx_bytes: now_counters.rx_bytes,
                    tx_bytes: now_counters.tx_bytes,
                    rx_rate: rate(before.map(|b| b.0), now_counters.rx_bytes),
                    tx_rate: rate(before.map(|b| b.1), now_counters.tx_bytes),
                }
            })
            .collect();
        let remembered = now_counters
            .into_iter()
            .map(|c| (c.name, (c.rx_bytes, c.tx_bytes)))
            .collect();
        self.last = Some((now, remembered));
        usage
    }
}

#[cfg(test)]
mod tests;
