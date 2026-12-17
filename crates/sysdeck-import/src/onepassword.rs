//! `.1pux`, the export of 1Password: a zip with `export.data`. **Not built yet** (stage 8).

use sysdeck_vault::Entry;

use crate::{Error, LeftOut};

/// Whether the bytes begin as a zip does.
pub(crate) fn looks_like(_bytes: &[u8]) -> bool {
    false
}

pub(crate) fn read(_bytes: &[u8]) -> Result<(Vec<Entry>, LeftOut), Error> {
    Err(Error::NotRecognised)
}
