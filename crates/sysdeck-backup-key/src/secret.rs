//! A secret as a value that keeps itself out of logs and wipes itself.

use std::fmt;

use zeroize::Zeroizing;

use crate::error::KeyError;

/// More than this is not a key of ours.
pub const MAX_SECRET: usize = 4096;

/// Bytes that are a key. `Debug` prints `<hidden>`; there is no `Display`, no `Clone` and no
/// `serde`; the bytes are wiped when the value is dropped.
pub struct Secret(Zeroizing<Vec<u8>>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Result<Self, KeyError> {
        if bytes.is_empty() || bytes.len() > MAX_SECRET {
            return Err(KeyError::Invalid("a secret is 1 to 4096 bytes"));
        }
        Ok(Self(Zeroizing::new(bytes)))
    }

    /// For the one place that hands it to a program or to the library; nowhere else.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<hidden>")
    }
}
