//! The package managers that keep a text file: `dpkg` and `apk`.

use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

/// The most of a database read: the biggest real ones are a few megabytes.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// How many lines of the file `counts`, or `None` if it is not there or is not a regular file.
fn lines_that(path: &Path, counts: impl Fn(&[u8]) -> bool) -> Option<usize> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let lines = BufReader::new(file.take(MAX_BYTES)).split(b'\n');
    Some(lines.map_while(Result::ok).filter(|l| counts(l)).count())
}

/// The packages `dpkg` has installed: a stanza whose `Status` ends in `installed` (so what is
/// only configured or was removed is not counted).
pub fn dpkg(root: &Path) -> Option<usize> {
    lines_that(&root.join("var/lib/dpkg/status"), |line| {
        let Some(status) = line.strip_prefix(b"Status: ") else {
            return false;
        };
        let words: Vec<&[u8]> = status.split(|b| *b == b' ').collect();
        words.get(2).copied() == Some(b"installed".as_slice())
    })
}

/// The packages `apk` has installed: one `P:` line each.
pub fn apk(root: &Path) -> Option<usize> {
    lines_that(&root.join("lib/apk/db/installed"), |line| {
        line.starts_with(b"P:")
    })
}
