//! Where the class finds what it is told by root: the repository, its key and the volumes.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use sysdeck_backup_repo::{Password, RepoPath, RusticRepository};

/// Far more than a path or a password.
const MAX_FILE: u64 = 4096;

#[derive(Debug, Clone)]
pub struct Paths {
    /// A file of root's with one line: the folder of the repository.
    pub repository: PathBuf,
    /// The id of the repository that may be written to: one line of 64 hex digits, a file of
    /// root's that the tool of the pin makes. A repository with another id is refused.
    pub pin: PathBuf,
    /// The key of the repository: the credential of the unit, a file that only this unit sees.
    pub key: PathBuf,
    /// The record that the recovery key of this repository was confirmed (`sysdeck-backup-key`):
    /// the programs that open the repository refuse to start without it.
    pub recovery: PathBuf,
    /// The volumes that may be copied, and the path each is recorded under.
    pub volumes: PathBuf,
    /// What a copy leaves out besides the fixed list: a file of root's, optional (`exclude.rs`).
    pub exclude: PathBuf,
    /// Where a restore is done and where it is left for the person: `.work/<run>` and `<uid>/<run>`.
    pub restore_root: PathBuf,
    /// Where the snapshots are mounted, `<mount root>/<run>`.
    pub mount_root: PathBuf,
}

impl Paths {
    /// The place of the system; the folder of the credentials is the one that systemd names.
    pub fn system(credentials: &Path) -> Self {
        Self {
            repository: "/etc/sysdeck/backup-repository".into(),
            pin: "/etc/sysdeck/backup-repository-pin".into(),
            key: credentials.join("repokey"),
            recovery: "/etc/sysdeck/backup-recovery-confirmed".into(),
            volumes: "/etc/sysdeck/backup-volumes".into(),
            exclude: "/etc/sysdeck/backup-exclude".into(),
            restore_root: "/var/lib/sysdeck-backup-restore".into(),
            mount_root: "/run/sysdeck-backup-mnt".into(),
        }
    }
}

/// Why the class could not get ready. A word; what the files say is never repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unready {
    Repository,
    Key,
    Pin,
    /// The list of volumes cannot be read.
    Volumes,
    /// The file of exclusions is there and is not what it must be.
    Exclude,
    /// The recovery key is not confirmed for the pinned repository.
    Recovery,
    Open,
}

/// The text of a small file, without the one end of line that an editor adds.
pub(crate) fn small_file(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_FILE {
        return None;
    }
    Some(text.strip_suffix('\n').map_or(text.clone(), str::to_owned))
}

pub fn repository_folder(paths: &Paths) -> Option<RepoPath> {
    small_file(&paths.repository).and_then(|text| RepoPath::new(&text).ok())
}

pub fn key(paths: &Paths) -> Option<Password> {
    small_file(&paths.key).and_then(|text| Password::new(text).ok())
}

pub fn open_repository(paths: &Paths) -> Result<RusticRepository, Unready> {
    let folder = repository_folder(paths).ok_or(Unready::Repository)?;
    let key = key(paths).ok_or(Unready::Key)?;
    RusticRepository::open(&folder, &key).map_err(|_| Unready::Open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sysdeck_testutil::TempDir;

    #[test]
    fn a_small_file_is_read_whole_up_to_its_bound_and_not_a_byte_more() {
        let dir = TempDir::new("capture-small");
        let at = dir.path().join("f");
        let size = MAX_FILE as usize;
        std::fs::write(&at, "k".repeat(size)).unwrap();
        assert_eq!(small_file(&at), Some("k".repeat(size)));
        std::fs::write(&at, format!("{}\n", "k".repeat(size))).unwrap();
        assert_eq!(small_file(&at), None, "the end of line counts");
        std::fs::write(&at, "k".repeat(size + 1)).unwrap();
        assert_eq!(small_file(&at), None);
        std::fs::write(&at, "one\n").unwrap();
        assert_eq!(small_file(&at).as_deref(), Some("one"));
        std::fs::write(&at, "one\n\n").unwrap();
        assert_eq!(small_file(&at).as_deref(), Some("one\n"));
        assert_eq!(small_file(&dir.path().join("absent")), None);
    }
}
