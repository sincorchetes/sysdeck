//! A number, or a few, in a small file of the folder of the session, written whole through one
//! renamed over it, so it is never read halfway, and read with a limit: what is not what was
//! meant is none.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use crate::Folders;

/// More than a number of this kind takes.
const LONGEST: u64 = 32;
/// More than a few numbers take.
const LONGEST_LIST: u64 = 128;

/// Writes `value` to the file `name` of the folder of the session, made if it is not there.
pub(crate) fn put(folders: &Folders, name: &str, value: u64) -> io::Result<()> {
    put_text(folders, name, &value.to_string())
}

/// Writes some words to the file `name` of the folder of the session.
pub(crate) fn put_text(folders: &Folders, name: &str, text: &str) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folders.session)?;
    let temporary = folders
        .session
        .join(format!(".{name}.{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(text.as_bytes())?;
    fs::rename(&temporary, folders.session.join(name))
}

/// Takes the file away. A file that is not there is not an error.
pub(crate) fn take_away(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The number in the file, if there is one that makes sense.
pub(crate) fn get(path: &Path) -> Option<u64> {
    read_limited(path, LONGEST)?.trim().parse().ok()
}

/// The few words in the file, if it is not longer than `longest` bytes.
pub(crate) fn get_text(path: &Path, longest: u64) -> Option<String> {
    read_limited(path, longest)
}

/// Exactly `N` numbers in the file, separated by spaces.
pub(crate) fn get_list<const N: usize>(path: &Path) -> Option<[u32; N]> {
    let text = read_limited(path, LONGEST_LIST)?;
    let mut words = text.split_whitespace();
    let mut list = [0; N];
    for number in &mut list {
        *number = words.next()?.parse().ok()?;
    }
    words.next().is_none().then_some(list)
}

fn read_limited(path: &Path, longest: u64) -> Option<String> {
    let mut text = String::new();
    // One byte more than is believed, to tell a long file from one that just fits.
    fs::File::open(path)
        .ok()?
        .take(longest + 1)
        .read_to_string(&mut text)
        .ok()?;
    (u64::try_from(text.len()).ok()? <= longest).then_some(text)
}
