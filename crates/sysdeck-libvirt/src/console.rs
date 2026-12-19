//! A serial console of a machine, as a pair of byte streams. What the guest prints is **not
//! trusted**: it is raw bytes that may hold any escape sequence, so whoever reads it must feed it
//! to something that understands and drops what reaches outside (the Terminal panel does:
//! `docs/design/terminal.md`). Nothing here interprets it.

use std::io::{Read, Write};

pub struct Console {
    /// What is typed to the guest. Dropping it ends the console.
    pub input: Box<dyn Write + Send>,
    /// What the guest prints. It ends (reads 0) when the console is closed by either side.
    pub output: Box<dyn Read + Send>,
}

impl std::fmt::Debug for Console {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Console")
    }
}
