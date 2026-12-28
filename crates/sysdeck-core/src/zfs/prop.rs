//! The properties of a dataset that may be changed, and the values each takes.

use super::names::is_mountpoint;

const COMPRESSIONS: [&str; 6] = ["off", "on", "lz4", "zstd", "gzip", "zle"];
const RECORD_SIZES: [&str; 9] = [
    "4K", "8K", "16K", "32K", "64K", "128K", "256K", "512K", "1M",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Compression,
    Quota,
    Reservation,
    RecordSize,
    Atime,
    Mountpoint,
}

impl Property {
    pub const ALL: [Property; 6] = [
        Self::Compression,
        Self::Quota,
        Self::Reservation,
        Self::RecordSize,
        Self::Atime,
        Self::Mountpoint,
    ];

    /// The name ZFS knows it by.
    pub fn word(self) -> &'static str {
        match self {
            Self::Compression => "compression",
            Self::Quota => "quota",
            Self::Reservation => "reservation",
            Self::RecordSize => "recordsize",
            Self::Atime => "atime",
            Self::Mountpoint => "mountpoint",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.word() == word)
    }

    /// Whether `value` is one this property takes.
    pub fn accepts(self, value: &str) -> bool {
        match self {
            Self::Compression => COMPRESSIONS.contains(&value),
            Self::RecordSize => RECORD_SIZES.contains(&value),
            Self::Atime => matches!(value, "on" | "off"),
            Self::Quota | Self::Reservation => value == "none" || is_size(value),
            Self::Mountpoint => is_mountpoint(value),
        }
    }
}

/// A number of bytes: digits that do not start with zero, and `K`, `M`, `G`, `T` or `P`.
fn is_size(text: &str) -> bool {
    let digits = text.trim_end_matches(['K', 'M', 'G', 'T', 'P']);
    let unit = text.len().saturating_sub(digits.len());
    unit <= 1
        && (1..=15).contains(&digits.len())
        && !digits.starts_with('0')
        && digits.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_property_is_known_by_its_word() {
        for p in Property::ALL {
            assert_eq!(Property::parse(p.word()), Some(p));
        }
        assert_eq!(Property::parse("sharenfs"), None);
        assert_eq!(Property::parse(""), None);
    }

    #[test]
    fn each_property_takes_only_its_values() {
        let cases: [(Property, &[&str], &[&str]); 6] = [
            (
                Property::Compression,
                &["lz4", "off", "zstd"],
                &["", "lz5", "zstd-19", "LZ4"],
            ),
            (
                Property::RecordSize,
                &["4K", "128K", "1M"],
                &["", "3K", "2M", "128"],
            ),
            (Property::Atime, &["on", "off"], &["", "yes", "On"]),
            (
                Property::Quota,
                &["none", "10G", "512", "5P"],
                &[
                    "",
                    "0",
                    "010G",
                    "10GG",
                    "G",
                    "-1",
                    "1.5G",
                    "1000000000000000G",
                ],
            ),
            (Property::Reservation, &["none", "1M"], &["0", "1m", "10 G"]),
            (
                Property::Mountpoint,
                &["none", "legacy", "/srv/a"],
                &["", "/", "/usr/x", "a"],
            ),
        ];
        for (property, good, bad) in cases {
            good.iter()
                .for_each(|v| assert!(property.accepts(v), "{property:?} {v}"));
            bad.iter()
                .for_each(|v| assert!(!property.accepts(v), "{property:?} {v}"));
        }
    }
}
