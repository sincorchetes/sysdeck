//! Sizes (`8GiB`) and bounded counts.

use crate::error::SpecError;
use crate::limits::MAX_BYTES;
use serde::{Deserialize, Deserializer};
use std::fmt;

const UNITS: [(&str, u64); 5] = [
    ("TiB", 1 << 40),
    ("GiB", 1 << 30),
    ("MiB", 1 << 20),
    ("KiB", 1 << 10),
    ("B", 1),
];

/// A number of bytes, between 1 and one pebibyte. Written `8GiB`: digits, then one unit, no space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct ByteSize(u64);

impl ByteSize {
    pub fn new(bytes: u64) -> Result<Self, SpecError> {
        if bytes == 0 || bytes > MAX_BYTES {
            return Err(SpecError::invalid(
                "size",
                "must be between 1 byte and 1 PiB",
            ));
        }
        Ok(Self(bytes))
    }

    pub fn parse(text: &str) -> Result<Self, SpecError> {
        let bad = || SpecError::invalid("size", "write it as digits and a unit, like 8GiB");
        let digits_end = text.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, unit) = text.split_at(digits_end);
        if digits.is_empty() || digits.len() > 19 || digits.starts_with('0') {
            return Err(bad());
        }
        let factor = UNITS
            .iter()
            .find(|(name, _)| *name == unit)
            .map(|&(_, f)| f)
            .ok_or_else(bad)?;
        let number: u64 = digits.parse().map_err(|_| bad())?;
        let bytes = number
            .checked_mul(factor)
            .ok_or_else(|| SpecError::invalid("size", "too large"))?;
        Self::new(bytes)
    }

    pub const fn bytes(self) -> u64 {
        self.0
    }
}

impl TryFrom<String> for ByteSize {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        Self::parse(&text)
    }
}

impl fmt::Display for ByteSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, factor) = UNITS
            .iter()
            .find(|(_, factor)| self.0.is_multiple_of(*factor))
            .copied()
            .unwrap_or(("B", 1));
        write!(f, "{}{name}", self.0 / factor)
    }
}

/// An integer that can only be built inside `MIN..=MAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ranged<const MIN: u32, const MAX: u32>(u32);

impl<const MIN: u32, const MAX: u32> Ranged<MIN, MAX> {
    pub fn new(value: u32) -> Result<Self, SpecError> {
        if (MIN..=MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(SpecError::invalid("number", "outside its range"))
        }
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

impl<const MIN: u32, const MAX: u32> Default for Ranged<MIN, MAX> {
    fn default() -> Self {
        Self(MIN)
    }
}

impl<'de, const MIN: u32, const MAX: u32> Deserialize<'de> for Ranged<MIN, MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(u32::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_parse_and_print_back() {
        for (text, bytes) in [
            ("8GiB", 8 << 30),
            ("1B", 1),
            ("512MiB", 512 << 20),
            ("2TiB", 2 << 40),
            ("3KiB", 3072),
        ] {
            let size = ByteSize::parse(text).unwrap();
            assert_eq!(size.bytes(), bytes);
            assert_eq!(size.to_string(), text);
        }
        assert_eq!(ByteSize::new(1500).unwrap().to_string(), "1500B");
    }

    #[test]
    fn spaces_units_and_zeros_are_refused() {
        for bad in [
            "8 GiB", "8gib", "8GB", "GiB", "", "8", "-8GiB", "+8GiB", "0GiB", "08GiB", "8GiB ",
            "8.5GiB", "8GiBB", "0x8GiB",
        ] {
            assert!(ByteSize::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn absurd_numbers_are_errors_not_panics() {
        for bad in [
            "1000000000000000000MiB",
            "18446744073709551615B",
            "99999999999999999999B",
            "17592186044416GiB",
            "1025TiB",
        ] {
            assert!(ByteSize::parse(bad).is_err(), "{bad:?}");
        }
        assert!(ByteSize::parse("1024TiB").is_ok());
        assert!(ByteSize::new(MAX_BYTES + 1).is_err());
        assert!(ByteSize::new(0).is_err());
    }

    #[test]
    fn ranged_numbers_hold_their_bounds() {
        type R = Ranged<1, 4>;
        assert_eq!(R::new(1).unwrap().get(), 1);
        assert_eq!(R::new(4).unwrap().get(), 4);
        assert!(R::new(0).is_err());
        assert!(R::new(5).is_err());
        assert_eq!(Ranged::<0, 4>::default().get(), 0);
        assert_eq!(R::default().get(), 1);
    }
}
