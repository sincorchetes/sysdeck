//! The files of root that say what the unit may do, and where the unit keeps its things. They are
//! read with a bound, without following a link and without waiting for a pipe; a file that is not
//! what it should be is **not read as if it were empty** (except the profile that is not there).

use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;
use sysdeck_backup_guest::{MAX_PROFILE_BYTES, Wanted, parse_profile};
use sysdeck_backup_snap::VolumeList;

use crate::bound::read_bounded;

/// 256 volumes of at most 4096 bytes of path are far below this.
const MAX_VOLUMES_BYTES: u64 = 1 << 20;

/// Where everything is. `system()` is the unit; a test gives its own.
#[derive(Debug, Clone)]
pub struct Paths {
    /// The socket of the unit, whose owner is the only user that may ask.
    pub socket: PathBuf,
    /// Who must own the folder of the socket: root, in the unit.
    pub folder_owner: u32,
    /// The volumes that may be backed up (root's).
    pub volumes: PathBuf,
    /// The profile of the machines that are frozen (root's).
    pub guests: PathBuf,
    /// `RuntimeDirectory=`: the lock and the journal of each run.
    pub runtime: PathBuf,
    /// `StateDirectory=`: the record of the last pass.
    pub state: PathBuf,
    /// Where libvirt keeps its configuration, which must say that polkit is asked (`asked`).
    /// Nothing where the unit was told that it is (`Action::ServeVouched`).
    pub libvirt: Option<PathBuf>,
}

impl Paths {
    pub fn system() -> Self {
        Self {
            socket: "/run/sysdeck-backup-guest.sock".into(),
            folder_owner: 0,
            volumes: "/etc/sysdeck/backup-volumes".into(),
            guests: "/etc/sysdeck/backup-guests".into(),
            runtime: "/run/sysdeck-backup-guest".into(),
            state: "/var/lib/sysdeck-backup-guest".into(),
            libvirt: Some(crate::asked::LIBVIRT_CONFIG.into()),
        }
    }
}

/// What a file said.
enum Read {
    Missing,
    Text(String),
    /// A link, a pipe, a folder, too long, not text, or a file that cannot be opened.
    Bad,
}

fn read_config(path: &Path, max: u64) -> Read {
    let flags = OFlags::NOFOLLOW
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC)
        .bits();
    let Ok(flags) = i32::try_from(flags) else {
        return Read::Bad;
    };
    let file: File = match OpenOptions::new().read(true).custom_flags(flags).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Read::Missing,
        Err(_) => return Read::Bad,
    };
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return Read::Bad;
    }
    read_bounded(file, max).map_or(Read::Bad, Read::Text)
}

/// The volumes of root. **What cannot be read is no volume**: with an empty list every request is
/// `refused volume`, and nothing is frozen on a guess.
pub fn read_volumes(path: &Path) -> VolumeList {
    match read_config(path, MAX_VOLUMES_BYTES) {
        Read::Text(text) => VolumeList::parse_all(&text).unwrap_or_default(),
        Read::Missing | Read::Bad => VolumeList::default(),
    }
}

/// The profile of root. **No file is no machine** (the option is off); a file that is there and cannot
/// be read as a profile is `None`: the request is refused and the sweep thaws what it knows nothing of.
pub fn read_profile(path: &Path) -> Option<Vec<Wanted>> {
    match read_config(path, MAX_PROFILE_BYTES as u64) {
        Read::Missing => Some(Vec::new()),
        Read::Text(text) => parse_profile(&text).ok(),
        Read::Bad => None,
    }
}

#[cfg(test)]
mod tests;
