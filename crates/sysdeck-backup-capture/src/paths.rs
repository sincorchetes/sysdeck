//! Where the class finds what it is told by root: the repository, its key and the volumes.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use sysdeck_backup_repo::{Password, RepoPath, RusticRepository};
use zeroize::Zeroizing;

/// Far more than a path or a password.
const MAX_FILE: u64 = 4096;
/// Room for the largest file that is taken and the byte more that says it is too large, so that
/// a secret that is read never has to be moved to grow.
const SECRET_ROOM: usize = MAX_FILE as usize + 2;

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

/// The text of a small file that is a secret, without the one end of line that an editor adds.
/// Unlike `small_file` it makes no copy that is left behind: the room is made once, for the whole
/// file, so the text is never moved while it is read; the end of line is taken off in place; and
/// what is read is wiped when it is dropped, also when it turns out not to be a secret.
fn secret_file(reader: impl Read) -> Option<Zeroizing<String>> {
    let mut text = Zeroizing::new(String::with_capacity(SECRET_ROOM));
    reader.take(MAX_FILE + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > MAX_FILE {
        return None;
    }
    if text.ends_with('\n') {
        text.pop();
    }
    Some(text)
}

pub fn key(paths: &Paths) -> Option<Password> {
    let mut text = secret_file(File::open(&paths.key).ok()?)?;
    // Moved, not copied: the password takes the very room that was read into.
    Password::new(std::mem::take(&mut *text)).ok()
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
    fn a_secret_is_read_into_room_that_never_grows_and_loses_one_end_of_line() {
        let read = |bytes: &[u8]| secret_file(bytes);
        assert_eq!(read(b"correct horse\n").unwrap().as_str(), "correct horse");
        assert_eq!(read(b"correct horse").unwrap().as_str(), "correct horse");
        assert_eq!(read(b"two\n\n").unwrap().as_str(), "two\n", "only one");
        assert_eq!(read(b"").unwrap().as_str(), "");
        // The largest that is taken, and one byte more.
        let most = vec![b'k'; MAX_FILE as usize];
        let taken = read(&most).unwrap();
        assert_eq!(taken.len(), MAX_FILE as usize);
        assert_eq!(taken.capacity(), SECRET_ROOM, "it was never moved");
        assert!(read(&vec![b'k'; MAX_FILE as usize + 1]).is_none());
        assert!(read(&[0xff, 0xfe]).is_none(), "not text");
        assert_eq!(read(b"k").unwrap().capacity(), SECRET_ROOM);
        // Two bytes more than the largest file, and not a room of another size.
        assert_eq!(SECRET_ROOM, 4098);
    }

    #[test]
    fn the_key_is_what_its_file_holds_and_nothing_is_a_key_when_it_holds_nothing() {
        let dir = TempDir::new("capture-key");
        let paths = Paths {
            key: dir.path().join("key"),
            ..Paths::system(dir.path())
        };
        assert!(key(&paths).is_none(), "no file");
        std::fs::write(&paths.key, "correct horse\n").unwrap();
        assert!(key(&paths).is_some());
        std::fs::write(&paths.key, "\n").unwrap();
        assert!(key(&paths).is_none(), "an empty line is no key");
        std::fs::write(&paths.key, "a\0b").unwrap();
        assert!(key(&paths).is_none());
    }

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
