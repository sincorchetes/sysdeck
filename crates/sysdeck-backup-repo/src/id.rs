//! Identifiers of the repository: 64 lowercase hexadecimal digits, never a prefix (what a
//! person confirmed must be exactly what is acted on, `docs/design/backups.md`, anti-TOCTOU).

use crate::error::RepoError;
use std::fmt;

const HEX_LEN: usize = 64;

fn check_hex(text: &str) -> Result<(), RepoError> {
    let good =
        text.len() == HEX_LEN && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if good {
        Ok(())
    } else {
        Err(RepoError::InvalidInput("an id is 64 lowercase hex digits"))
    }
}

macro_rules! hex_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            pub fn new(text: &str) -> Result<Self, RepoError> {
                check_hex(text)?;
                Ok(Self(text.to_owned()))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), &self.0[..8])
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

hex_id!(
    /// A snapshot, by its full id.
    SnapshotId
);
hex_id!(
    /// What a file or folder of a snapshot is made of: the id of its tree (a folder) or a hash
    /// of its content blobs (a file). A confirmation pins it with the snapshot id and the path.
    NodeId
);
hex_id!(
    /// A repository, by the id of its config file (the same for restic and rustic).
    RepoId
);

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn a_full_lowercase_hex_id_is_accepted() {
        let id = SnapshotId::new(GOOD).unwrap();
        assert_eq!(id.as_str(), GOOD);
        assert_eq!(id.to_string(), GOOD);
        assert_eq!(format!("{id:?}"), "SnapshotId(01234567)");
        assert!(RepoId::new(GOOD).is_ok());
    }

    #[test]
    fn prefixes_uppercase_and_other_text_are_refused() {
        assert!(SnapshotId::new(&GOOD[..8]).is_err());
        assert!(SnapshotId::new(&format!("{GOOD}0")).is_err());
        assert!(SnapshotId::new(&GOOD[..63]).is_err());
        assert!(SnapshotId::new(&GOOD.to_uppercase()).is_err());
        assert!(SnapshotId::new(&format!("{}g", &GOOD[..63])).is_err());
        assert!(SnapshotId::new("latest").is_err());
        assert!(SnapshotId::new("").is_err());
    }
}
