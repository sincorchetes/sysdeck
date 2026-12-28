//! How this crate opens a file of its own: a link in the place of the file is never followed.

use std::fs::{File, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use rustix::fs::OFlags;

/// The owner writes and the group reads, and nobody else: the driver of the runs makes the journals
/// and the locks, and the service on the bus, which is in its group and not its user, reads the
/// former and tries the latter to say how the runs stand.
const MODE: u32 = 0o640;

/// A file that is made has `MODE` whatever the umask of the program is.
pub fn open(path: &Path, create: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(create)
        .create(create)
        .truncate(false)
        .mode(MODE)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)?;
    if create {
        file.set_permissions(Permissions::from_mode(MODE))?;
    }
    Ok(file)
}

pub fn run_file(dir: &Path, run: impl std::fmt::Display, suffix: &str) -> std::path::PathBuf {
    dir.join(format!("{run}.{suffix}"))
}
