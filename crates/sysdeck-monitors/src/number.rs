//! A number in a small file of the folder of the session, written whole through one renamed
//! over it, so it is never read halfway, and read with a limit: what is not a number is none.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use crate::Folders;

/// More than a number of this kind takes.
const LONGEST: u64 = 32;

/// Writes `value` to the file `name` of the folder of the session, made if it is not there.
pub(crate) fn put(folders: &Folders, name: &str, value: u64) -> io::Result<()> {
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
    file.write_all(value.to_string().as_bytes())?;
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
    let mut text = String::new();
    // One byte more than is believed, to tell a long file from one that just fits.
    fs::File::open(path)
        .ok()?
        .take(LONGEST + 1)
        .read_to_string(&mut text)
        .ok()?;
    if u64::try_from(text.len()).ok()? > LONGEST {
        return None;
    }
    text.trim().parse().ok()
}
