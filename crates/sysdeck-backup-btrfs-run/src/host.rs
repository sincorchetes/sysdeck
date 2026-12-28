//! The two things of the machine that are not a command: the table of mounts and the folder of our
//! snapshots at the top level of a file system.

use std::fs::{self, DirBuilder, File};
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

use sysdeck_backup_btrfs::{Host, HostError, MOST_OUTPUT};

const TABLE: &str = "/proc/self/mountinfo";

pub struct RealHost {
    table: PathBuf,
    owner: u32,
}

impl RealHost {
    /// Our folder is owned by the user that runs (root, in the unit).
    pub fn new() -> Self {
        Self::reading(Path::new(TABLE), rustix::process::geteuid().as_raw())
    }

    /// The table in another file and another owner of the folder: for the tests.
    pub fn reading(table: &Path, owner: u32) -> Self {
        Self {
            table: table.to_path_buf(),
            owner,
        }
    }

    /// A folder that is a folder (not a link) of this owner with the mode `0700`: nothing else is ours.
    fn is_ours(&self, path: &Path) -> Result<bool, HostError> {
        let meta = fs::symlink_metadata(path).map_err(|_| HostError)?;
        Ok(meta.is_dir() && meta.mode() & 0o7777 == 0o700 && meta.uid() == self.owner)
    }
}

impl Default for RealHost {
    fn default() -> Self {
        Self::new()
    }
}

/// The most that a table may be, and one byte more, which says that it is longer.
const MOST_READ: u64 = MOST_OUTPUT as u64 + 1;

impl Host for RealHost {
    /// The table, bounded: one that is longer than what is read is an error and not a short table.
    fn mountinfo(&mut self) -> Result<String, HostError> {
        let mut bytes = Vec::new();
        File::open(&self.table)
            .map_err(|_| HostError)?
            .take(MOST_READ)
            .read_to_end(&mut bytes)
            .map_err(|_| HostError)?;
        if bytes.len() > MOST_OUTPUT {
            return Err(HostError);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Made `0700` (under the mask of the process, which is `0077` in the unit) if it is not there;
    /// one that is there, or that is made and is not as it has to be, is judged by what it is: a plain
    /// folder of this owner with that mode, or it is refused and never adopted. Somebody who could
    /// write at the top level could have put a link or a folder of their own with the name.
    fn private_folder(&mut self, path: &Path) -> Result<(), HostError> {
        // Whether this makes it or it was there already, what is judged is what is there.
        let _ = DirBuilder::new().mode(0o700).create(path);
        if self.is_ours(path)? {
            Ok(())
        } else {
            Err(HostError)
        }
    }
}
