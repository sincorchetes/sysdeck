//! The counters of a domain, summed over its disks and cards: one rule for every transport, so
//! that libvirt-dbus and the RPC client cannot disagree about which key is a counter.

use crate::error::HvError;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub cpu_time_ns: u64,
    pub balloon_kib: Option<u64>,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
}

/// `block.<n>.rd.bytes` and the like: the index is digits only.
fn indexed(key: &str, family: &str, suffix: &str) -> bool {
    key.strip_prefix(family)
        .and_then(|rest| rest.strip_prefix('.'))
        .and_then(|rest| rest.strip_suffix(suffix))
        .and_then(|rest| rest.strip_suffix('.'))
        .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
}

/// Sums what `entries` say. `number` reads a value as an unsigned number; it is asked only for
/// the keys that count, so a value of the wrong type under another key is ignored.
pub fn sum<'a, V>(
    entries: impl IntoIterator<Item = (&'a str, V)>,
    number: impl Fn(V) -> Result<u64, HvError>,
) -> Result<Counters, HvError> {
    let mut sums = Counters::default();
    for (key, value) in entries {
        if key == "balloon.current" {
            sums.balloon_kib = Some(number(value)?);
            continue;
        }
        let slot = if key == "cpu.time" {
            Some(&mut sums.cpu_time_ns)
        } else if indexed(key, "block", "rd.bytes") {
            Some(&mut sums.disk_read_bytes)
        } else if indexed(key, "block", "wr.bytes") {
            Some(&mut sums.disk_write_bytes)
        } else if indexed(key, "net", "rx.bytes") {
            Some(&mut sums.net_rx_bytes)
        } else if indexed(key, "net", "tx.bytes") {
            Some(&mut sums.net_tx_bytes)
        } else {
            None
        };
        if let Some(slot) = slot {
            *slot = slot.saturating_add(number(value)?);
        }
    }
    Ok(sums)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(value: &u64) -> Result<u64, HvError> {
        Ok(*value)
    }

    #[test]
    fn counters_are_summed_over_devices_and_other_keys_are_ignored() {
        let entries = [
            ("cpu.time", 5),
            ("balloon.current", 6),
            ("block.count", 2),
            ("block.0.rd.bytes", 10),
            ("block.1.rd.bytes", 20),
            ("block.0.wr.bytes", 1),
            ("block.1.wr.bytes", 2),
            ("net.0.rx.bytes", 100),
            ("net.1.rx.bytes", 200),
            ("net.0.tx.bytes", 3),
            ("net.x.tx.bytes", 99),
            ("netx.0.tx.bytes", 99),
            ("block..rd.bytes", 99),
        ];
        let sums = sum(entries.iter().map(|(k, v)| (*k, v)), num).unwrap();
        assert_eq!(
            sums,
            Counters {
                cpu_time_ns: 5,
                balloon_kib: Some(6),
                disk_read_bytes: 30,
                disk_write_bytes: 3,
                net_rx_bytes: 300,
                net_tx_bytes: 3,
            }
        );
    }

    #[test]
    fn nothing_is_nothing_and_the_sums_saturate() {
        assert_eq!(
            sum(std::iter::empty::<(&str, &u64)>(), num).unwrap(),
            Counters::default()
        );
        let big = [("block.0.rd.bytes", u64::MAX), ("block.1.rd.bytes", 5)];
        let sums = sum(big.iter().map(|(k, v)| (*k, v)), num).unwrap();
        assert_eq!(sums.disk_read_bytes, u64::MAX);
    }

    #[test]
    fn a_value_is_read_only_under_a_key_that_counts() {
        let refuse = |_: &u64| Err(HvError::Malformed("no"));
        let other = [("block.0.name", 1)];
        assert!(sum(other.iter().map(|(k, v)| (*k, v)), refuse).is_ok());
        for key in ["cpu.time", "balloon.current", "net.0.tx.bytes"] {
            let counted = [(key, 1)];
            assert!(sum(counted.iter().map(|(k, v)| (*k, v)), refuse).is_err());
        }
    }
}
