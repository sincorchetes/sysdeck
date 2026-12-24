//! What is in `/dev`, for the nodes that only some machines have.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

/// How many names of a folder are looked at: `/dev` has hundreds, and what is read from outside is
/// bounded.
pub const MOST_LISTED: usize = 8192;

/// The names in `folder`; none if it cannot be read.
pub fn names_in(folder: &Path) -> impl Iterator<Item = OsString> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .take(MOST_LISTED)
        .map(|entry| entry.file_name())
}

#[cfg(test)]
mod tests;
