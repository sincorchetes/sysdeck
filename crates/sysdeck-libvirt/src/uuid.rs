//! The key of a domain: 16 bytes, never a name taken from text (`docs/design/machines.md`,
//! "Names are keys, not trust").

use crate::error::HvError;
use std::fmt;

/// A domain's uuid. The nil uuid is refused: libvirt never gives it, so seeing it means a
/// reply that is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DomainUuid(u128);

impl DomainUuid {
    pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, HvError> {
        match u128::from_be_bytes(bytes) {
            0 => Err(HvError::Malformed("the nil uuid")),
            value => Ok(Self(value)),
        }
    }

    /// `8-4-4-4-12` hexadecimal digits, in either case.
    pub fn parse(text: &str) -> Result<Self, HvError> {
        let bad = HvError::Malformed("a uuid that is not 8-4-4-4-12 hexadecimal digits");
        let groups: Vec<&str> = text.split('-').collect();
        let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        if lengths != [8, 4, 4, 4, 12] {
            return Err(bad);
        }
        let digits = groups.concat();
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad);
        }
        let value = u128::from_str_radix(&digits, 16).map_err(|_| bad.clone())?;
        Self::from_bytes(value.to_be_bytes())
    }

    pub fn to_bytes(self) -> [u8; 16] {
        self.0.to_be_bytes()
    }
}

impl fmt::Display for DomainUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = self.to_bytes();
        write!(
            f,
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            b[0],
            b[1],
            b[2],
            b[3],
            b[4],
            b[5],
            b[6],
            b[7],
            b[8],
            b[9],
            b[10],
            b[11],
            b[12],
            b[13],
            b[14],
            b[15]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11";

    #[test]
    fn it_round_trips_through_text_and_bytes() {
        let uuid = DomainUuid::parse(TEXT).unwrap();
        assert_eq!(uuid.to_string(), TEXT);
        assert_eq!(DomainUuid::from_bytes(uuid.to_bytes()).unwrap(), uuid);
        assert_eq!(uuid.to_bytes()[0], 0x5d);
        assert_eq!(uuid.to_bytes()[15], 0x11);
    }

    #[test]
    fn upper_case_is_the_same_uuid() {
        assert_eq!(
            DomainUuid::parse(&TEXT.to_uppercase()).unwrap(),
            DomainUuid::parse(TEXT).unwrap()
        );
    }

    #[test]
    fn the_nil_uuid_is_refused() {
        assert!(DomainUuid::from_bytes([0; 16]).is_err());
        assert!(DomainUuid::parse("00000000-0000-0000-0000-000000000000").is_err());
    }

    #[test]
    fn malformed_text_is_refused() {
        for bad in [
            "",
            "5d1c3a6e0b0a4e5b9b617a2f3c0e8d11",
            "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d1",
            "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d111",
            "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d1g",
            "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d1+",
            "-5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11",
            "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11\n",
        ] {
            assert!(DomainUuid::parse(bad).is_err(), "{bad:?}");
        }
    }
}
