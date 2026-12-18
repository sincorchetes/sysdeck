//! Names: `[A-Za-z0-9_.-]{1,max}`, so each is also a safe file name and a safe argument.
//!
//! Stricter than the record in two ways: a name that is only dots (`.`, `..`) and a name that
//! starts with `-` (an option for any program that gets it) are refused.

use crate::error::SpecError;
use serde::Deserialize;
use std::fmt;

fn checked(name: &str, max: usize, field: &'static str) -> Result<(), SpecError> {
    if name.is_empty() || name.len() > max {
        return Err(SpecError::invalid(field, "empty or too long"));
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    {
        return Err(SpecError::invalid(
            field,
            "only letters, digits, `_`, `.` and `-`",
        ));
    }
    if name.starts_with('-') || name.bytes().all(|b| b == b'.') {
        return Err(SpecError::invalid(field, "starts with `-` or is only dots"));
    }
    Ok(())
}

macro_rules! name_type {
    ($(#[$doc:meta])* $name:ident, $max:expr, $field:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl $name {
            pub const MAX_LEN: usize = $max;

            pub fn new(name: &str) -> Result<Self, SpecError> {
                checked(name, $max, $field)?;
                Ok(Self(name.to_owned()))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = SpecError;
            fn try_from(name: String) -> Result<Self, SpecError> {
                checked(&name, $max, $field)?;
                Ok(Self(name))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

name_type!(
    /// The name of a machine.
    MachineName, 64, "name"
);
name_type!(
    /// The name of a storage pool.
    PoolName, 64, "pool"
);
name_type!(
    /// The name of a volume in a pool.
    VolumeName, 128, "volume"
);
name_type!(
    /// The name of a virtual network of libvirt.
    NetworkName, 64, "network"
);
name_type!(
    /// The name of a host network interface (a bridge or the parent of a macvtap).
    InterfaceName, 15, "device"
);
name_type!(
    /// The id of a disk in a profile.
    DiskId, 32, "id"
);
name_type!(
    /// The mount tag of a shared folder.
    ShareTag, 36, "tag"
);
name_type!(
    /// The name of a CPU model of libvirt, for `mode = "named"`.
    CpuModel, 64, "model"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_names_pass_and_round_trip() {
        for good in ["win11-dev", "a", "A_b.c-d", "..hidden", "Win11_24H2.iso"] {
            assert_eq!(VolumeName::new(good).unwrap().as_str(), good);
            assert_eq!(
                VolumeName::try_from(good.to_owned()).unwrap().to_string(),
                good
            );
        }
    }

    #[test]
    fn hostile_names_are_refused() {
        let bad = [
            "",
            "a/b",
            "..",
            ".",
            "...",
            "-rf",
            "a b",
            "a\nb",
            "a\0b",
            "a<b",
            "a&b",
            "a\"b",
            "a'b",
            "a:b",
            "caf\u{e9}",
            "a\u{202E}b",
            "</name><qemu:commandline>",
            "~",
            "a*",
        ];
        for name in bad {
            assert!(MachineName::new(name).is_err(), "{name:?}");
            assert!(MachineName::try_from(name.to_owned()).is_err(), "{name:?}");
        }
    }

    #[test]
    fn the_length_limit_is_exact_for_each_type() {
        assert!(MachineName::new(&"a".repeat(64)).is_ok());
        assert!(MachineName::new(&"a".repeat(65)).is_err());
        assert!(VolumeName::new(&"a".repeat(128)).is_ok());
        assert!(VolumeName::new(&"a".repeat(129)).is_err());
        assert!(InterfaceName::new(&"a".repeat(15)).is_ok());
        assert!(InterfaceName::new(&"a".repeat(16)).is_err());
        assert!(DiskId::new(&"a".repeat(32)).is_ok());
        assert!(DiskId::new(&"a".repeat(33)).is_err());
        assert!(ShareTag::new(&"a".repeat(36)).is_ok());
        assert!(ShareTag::new(&"a".repeat(37)).is_err());
        assert_eq!((PoolName::MAX_LEN, NetworkName::MAX_LEN), (64, 64));
    }
}
