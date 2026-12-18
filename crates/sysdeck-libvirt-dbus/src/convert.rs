//! The values of a reply of libvirt-dbus, as untrusted `a{sv}` dictionaries, into the raw
//! types of `sysdeck_libvirt::wire`. A key of the wrong type or a missing one is `Malformed`.

use std::collections::HashMap;
use sysdeck_libvirt::HvError;
use zbus::OwnedVariant as OwnedValue;

/// More keys than any real answer has: a counter for each disk and card of a domain.
const MAX_KEYS: usize = 4096;

pub type Dict = HashMap<String, OwnedValue>;

pub fn number(value: &OwnedValue) -> Result<u64, HvError> {
    let bad = || HvError::Malformed("a number of the wrong type");
    if let Ok(n) = u64::try_from(value) {
        return Ok(n);
    }
    if let Ok(n) = u32::try_from(value) {
        return Ok(u64::from(n));
    }
    if let Ok(n) = i64::try_from(value) {
        return u64::try_from(n).map_err(|_| bad());
    }
    if let Ok(n) = i32::try_from(value) {
        return u64::try_from(n).map_err(|_| bad());
    }
    Err(bad())
}

pub fn text(value: &OwnedValue) -> Result<String, HvError> {
    String::try_from(value.clone()).map_err(|_| HvError::Malformed("a text of the wrong type"))
}

pub fn flag(value: &OwnedValue) -> Result<bool, HvError> {
    bool::try_from(value).map_err(|_| HvError::Malformed("a flag of the wrong type"))
}

fn bounded(dict: &Dict) -> Result<(), HvError> {
    if dict.len() > MAX_KEYS {
        return Err(HvError::TooMany {
            what: "keys in a reply",
            limit: MAX_KEYS,
        });
    }
    Ok(())
}

fn required<'a>(dict: &'a Dict, key: &'static str) -> Result<&'a OwnedValue, HvError> {
    dict.get(key).ok_or(HvError::Malformed("a key is missing"))
}

/// What the properties of a domain say.
#[derive(Debug, PartialEq, Eq)]
pub struct Properties {
    pub uuid: String,
    pub name: String,
    pub autostart: bool,
    pub persistent: bool,
}

pub fn properties(dict: &Dict) -> Result<Properties, HvError> {
    bounded(dict)?;
    Ok(Properties {
        uuid: text(required(dict, "UUID")?)?,
        name: text(required(dict, "Name")?)?,
        autostart: flag(required(dict, "Autostart")?)?,
        persistent: flag(required(dict, "Persistent")?)?,
    })
}

/// The size of a domain, from `GetStats` with the vCPU and balloon groups.
pub fn size(dict: &Dict) -> Result<(u32, u64), HvError> {
    bounded(dict)?;
    let vcpus = number(required(dict, "vcpu.maximum")?)?;
    let vcpus = u32::try_from(vcpus).map_err(|_| HvError::Malformed("too many virtual CPUs"))?;
    let memory = number(required(dict, "balloon.maximum")?)?;
    Ok((vcpus, memory))
}

/// The counters of a domain, summed over its disks and cards.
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

pub fn counters(dict: &Dict) -> Result<Counters, HvError> {
    bounded(dict)?;
    let mut sums = Counters::default();
    for (key, value) in dict {
        let key = key.as_str();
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
    sums.balloon_kib = dict.get("balloon.current").map(number).transpose()?;
    Ok(sums)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::Variant as Value;

    fn dict(items: Vec<(&str, Value<'_>)>) -> Dict {
        items
            .into_iter()
            .map(|(k, v)| (k.to_owned(), OwnedValue::try_from(v).unwrap()))
            .collect()
    }

    #[test]
    fn numbers_come_in_any_unsigned_width_and_never_negative() {
        let n = |v: Value<'_>| number(&OwnedValue::try_from(v).unwrap());
        assert_eq!(n(Value::U64(7)), Ok(7));
        assert_eq!(n(Value::U32(8)), Ok(8));
        assert_eq!(n(Value::I64(9)), Ok(9));
        assert_eq!(n(Value::I32(10)), Ok(10));
        assert!(n(Value::I64(-1)).is_err());
        assert!(n(Value::I32(-1)).is_err());
        assert!(n(Value::Bool(true)).is_err());
        assert!(n(Value::Str("1".into())).is_err());
    }

    #[test]
    fn properties_need_all_four_keys_of_the_right_type() {
        let good = dict(vec![
            ("UUID", Value::Str("u".into())),
            ("Name", Value::Str("n".into())),
            ("Autostart", Value::Bool(true)),
            ("Persistent", Value::Bool(false)),
        ]);
        assert_eq!(
            properties(&good).unwrap(),
            Properties {
                uuid: "u".into(),
                name: "n".into(),
                autostart: true,
                persistent: false
            }
        );
        for missing in ["UUID", "Name", "Autostart", "Persistent"] {
            let mut d = dict(vec![]);
            for (k, v) in &good {
                if k != missing {
                    d.insert(k.clone(), v.try_clone().unwrap());
                }
            }
            assert!(properties(&d).is_err(), "{missing}");
        }
        let wrong = dict(vec![
            ("UUID", Value::U32(1)),
            ("Name", Value::Str("n".into())),
            ("Autostart", Value::Bool(true)),
            ("Persistent", Value::Bool(false)),
        ]);
        assert!(properties(&wrong).is_err());
        let wrong = dict(vec![
            ("UUID", Value::Str("u".into())),
            ("Name", Value::Str("n".into())),
            ("Autostart", Value::U32(1)),
            ("Persistent", Value::Bool(false)),
        ]);
        assert!(properties(&wrong).is_err());
    }

    #[test]
    fn the_size_needs_both_keys() {
        let d = dict(vec![
            ("vcpu.maximum", Value::U32(4)),
            ("balloon.maximum", Value::U64(1024)),
        ]);
        assert_eq!(size(&d), Ok((4, 1024)));
        assert!(size(&dict(vec![("vcpu.maximum", Value::U32(4))])).is_err());
        assert!(size(&dict(vec![("balloon.maximum", Value::U64(1))])).is_err());
        let huge = dict(vec![
            ("vcpu.maximum", Value::U64(u64::MAX)),
            ("balloon.maximum", Value::U64(1)),
        ]);
        assert!(size(&huge).is_err());
    }

    #[test]
    fn counters_are_summed_over_devices_and_ignore_other_keys() {
        let d = dict(vec![
            ("cpu.time", Value::U64(5)),
            ("balloon.current", Value::U64(6)),
            ("block.count", Value::U32(2)),
            ("block.0.rd.bytes", Value::U64(10)),
            ("block.1.rd.bytes", Value::U64(20)),
            ("block.0.wr.bytes", Value::U64(1)),
            ("block.1.wr.bytes", Value::U64(2)),
            ("block.0.name", Value::Str("vda".into())),
            ("net.0.rx.bytes", Value::U64(100)),
            ("net.1.rx.bytes", Value::U64(200)),
            ("net.0.tx.bytes", Value::U64(3)),
            ("net.x.tx.bytes", Value::Str("ignored".into())),
            ("netx.0.tx.bytes", Value::Str("ignored".into())),
            ("block..rd.bytes", Value::Str("ignored".into())),
        ]);
        assert_eq!(
            counters(&d).unwrap(),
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
    fn counters_saturate_and_refuse_a_wrong_type() {
        let d = dict(vec![
            ("block.0.rd.bytes", Value::U64(u64::MAX)),
            ("block.1.rd.bytes", Value::U64(5)),
        ]);
        assert_eq!(counters(&d).unwrap().disk_read_bytes, u64::MAX);
        assert_eq!(counters(&dict(vec![])).unwrap(), Counters::default());
        let bad = dict(vec![("cpu.time", Value::Str("x".into()))]);
        assert!(counters(&bad).is_err());
        let bad = dict(vec![("balloon.current", Value::Bool(true))]);
        assert!(counters(&bad).is_err());
    }

    #[test]
    fn a_reply_with_too_many_keys_is_refused_before_it_is_read() {
        let mut d = Dict::new();
        for i in 0..=MAX_KEYS {
            d.insert(
                format!("k{i}"),
                OwnedValue::try_from(Value::U32(1)).unwrap(),
            );
        }
        assert!(matches!(
            counters(&d),
            Err(HvError::TooMany {
                limit: MAX_KEYS,
                ..
            })
        ));
        assert!(properties(&d).is_err());
        assert!(size(&d).is_err());
        d.remove("k0");
        assert!(counters(&d).is_ok());
    }
}
