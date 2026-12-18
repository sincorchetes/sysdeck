//! Installation media: the states of an ISO, as types only. The hashing and the file handling
//! are the later storage guard (`docs/design/machines.md`, "Installation media").
//!
//! An image is attachable only as `Verified` (the SHA-256 the user wrote matches the one that was
//! computed) or `UserConfirmed` (no hash was given; the computed one, the size and the origin
//! were shown and confirmed). The fields are private and only `verify` and `confirm` build them.

use crate::error::SpecError;
use crate::ids::Sha256Hex;
use crate::size::ByteSize;
use crate::text::Origin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    sha256: Sha256Hex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserConfirmed {
    sha256: Sha256Hex,
    size: ByteSize,
    origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum InstallMedia {
    /// Not through either state: never attached.
    #[default]
    Unverified,
    Verified(Verified),
    UserConfirmed(UserConfirmed),
}

impl Verified {
    /// The claimed and the computed hash must be the same.
    pub fn verify(claimed: &Sha256Hex, computed: &Sha256Hex) -> Result<Self, SpecError> {
        if claimed == computed {
            Ok(Self {
                sha256: computed.clone(),
            })
        } else {
            Err(SpecError::invalid(
                "sha256",
                "the image does not match the hash of the profile",
            ))
        }
    }

    pub fn sha256(&self) -> &Sha256Hex {
        &self.sha256
    }
}

impl UserConfirmed {
    /// The origin must say something: an empty one is no confirmation.
    pub fn confirm(computed: Sha256Hex, size: ByteSize, origin: Origin) -> Result<Self, SpecError> {
        if origin.as_str().trim().is_empty() {
            return Err(SpecError::invalid(
                "origin",
                "say where the image came from",
            ));
        }
        Ok(Self {
            sha256: computed,
            size,
            origin,
        })
    }

    pub fn sha256(&self) -> &Sha256Hex {
        &self.sha256
    }

    pub const fn size(&self) -> ByteSize {
        self.size
    }

    pub fn origin(&self) -> &Origin {
        &self.origin
    }
}

impl InstallMedia {
    pub const fn may_attach(&self) -> bool {
        !matches!(self, Self::Unverified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(c: char) -> Sha256Hex {
        Sha256Hex::parse(&c.to_string().repeat(64)).unwrap()
    }

    #[test]
    fn only_a_matching_hash_verifies() {
        let verified = Verified::verify(&hash('a'), &hash('a')).unwrap();
        assert_eq!(verified.sha256(), &hash('a'));
        assert!(Verified::verify(&hash('a'), &hash('b')).is_err());
    }

    #[test]
    fn a_confirmation_needs_an_origin() {
        let size = ByteSize::parse("5GiB").unwrap();
        let ok = UserConfirmed::confirm(
            hash('c'),
            size,
            Origin::new("vendor page, 2026-12-18").unwrap(),
        )
        .unwrap();
        assert_eq!(
            (ok.size(), ok.sha256(), ok.origin().as_str()),
            (size, &hash('c'), "vendor page, 2026-12-18")
        );
        for empty in ["", "   "] {
            assert!(UserConfirmed::confirm(hash('c'), size, Origin::new(empty).unwrap()).is_err());
        }
    }

    #[test]
    fn unverified_media_is_never_attachable() {
        assert!(!InstallMedia::default().may_attach());
        let verified = Verified::verify(&hash('a'), &hash('a')).unwrap();
        assert!(InstallMedia::Verified(verified).may_attach());
        let size = ByteSize::parse("1GiB").unwrap();
        let confirmed = UserConfirmed::confirm(hash('a'), size, Origin::new("o").unwrap()).unwrap();
        assert!(InstallMedia::UserConfirmed(confirmed).may_attach());
    }
}
