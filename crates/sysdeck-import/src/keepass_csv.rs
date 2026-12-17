//! The CSV that KeePass 2 and KeePassXC export: `"Group","Title","Username","Password","URL","Notes"`
//! (KeePassXC adds `"TOTP"` and more). **Not built yet** (`docs/design/keyring.md`, stage 8).

use sysdeck_vault::Entry;

use crate::{Error, LeftOut};

/// Whether the first line (in lower case) is the header of this format.
pub(crate) fn looks_like(_header: &str) -> bool {
    false
}

pub(crate) fn read(_text: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    Err(Error::NotRecognised)
}
