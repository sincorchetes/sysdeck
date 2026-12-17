//! The XML that KeePass exports (`<KeePassFile>`). **Not built yet** (stage 8).

use sysdeck_vault::Entry;

use crate::{Error, LeftOut};

/// Whether the text (trimmed at its start) is this format.
pub(crate) fn looks_like(_text: &str) -> bool {
    false
}

pub(crate) fn read(_text: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    Err(Error::NotRecognised)
}
