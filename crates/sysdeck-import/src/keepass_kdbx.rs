//! KDBX 3 and 4, which KeePass, KeePassXC and Passbolt write. **Not built yet** (stage 8).

use sysdeck_vault::Entry;

use crate::{Credentials, Error, LeftOut};

/// Whether the bytes begin as a KDBX file does.
pub(crate) fn looks_like(_bytes: &[u8]) -> bool {
    false
}

pub(crate) fn read(
    _bytes: &[u8],
    _credentials: &Credentials,
) -> Result<(Vec<Entry>, LeftOut), Error> {
    Err(Error::NotRecognised)
}
