//! The JSON that Bitwarden protects with a password. **Not built yet** (stage 8).

use sysdeck_vault::Entry;

use crate::{Credentials, Error, LeftOut};

/// Whether the JSON text says it is encrypted.
pub(crate) fn looks_like(_text: &str) -> bool {
    false
}

pub(crate) fn read(
    _text: &str,
    _credentials: &Credentials,
) -> Result<(Vec<Entry>, LeftOut), Error> {
    Err(Error::NotRecognised)
}
