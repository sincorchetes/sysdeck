//! What a copy that was cut leaves in the repository. The local backend of the library writes a
//! file under the name `<id>-tmp-` and renames it when it is whole; a process that is killed in
//! between leaves the temporary file, and the library never looks at it again: its prune lists
//! only whole files. They are packs of up to the size of a pack, a few for each cut copy, so they
//! are taken here, and only here, where the repository is held alone.
//!
//! Only a regular file that is called exactly `<64 hex digits>-tmp-`, in the folder of the kind of
//! file it would be (`data/<first two digits>/`, `index/`, `snapshots/`), is taken. A link is not
//! followed, a folder is not entered, and a repository with more entries than the bound is left.

use super::guard::file;
use crate::{error::RepoError, path::RepoPath};
use std::{fs, path::Path};

const SUFFIX: &str = "-tmp-";
/// A repository that has this many entries in one of these folders is not one that a prune tidies.
const MAX_ENTRIES: usize = 1_000_000;

/// How much was taken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Taken {
    pub files: u64,
    pub bytes: u64,
}

fn temporary(name: &str) -> bool {
    name.strip_suffix(SUFFIX).is_some_and(|id| {
        id.len() == 64
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn take_in(
    folder: &Path,
    within: Option<&str>,
    left: &mut usize,
    taken: &mut Taken,
) -> Result<(), RepoError> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(());
    };
    for entry in entries {
        *left = left.checked_sub(1).ok_or(RepoError::TooMany)?;
        let entry = entry.map_err(|_| RepoError::Io)?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let in_place = within.is_none_or(|prefix| name.starts_with(prefix));
        if meta.is_file() && temporary(name) && in_place {
            fs::remove_file(entry.path()).map_err(|_| RepoError::Io)?;
            taken.files += 1;
            taken.bytes += meta.len();
        }
    }
    Ok(())
}

/// Takes the temporary files of cut copies. The caller holds the repository alone.
pub(super) fn take(path: &RepoPath) -> Result<Taken, RepoError> {
    take_within(path, MAX_ENTRIES)
}

fn take_within(path: &RepoPath, bound: usize) -> Result<Taken, RepoError> {
    let (mut taken, mut left) = (Taken::default(), bound);
    for flat in ["index", "snapshots"] {
        take_in(&file(path, flat), None, &mut left, &mut taken)?;
    }
    let data = file(path, "data");
    let Ok(folders) = fs::read_dir(&data) else {
        return Ok(taken);
    };
    for folder in folders {
        let folder = folder.map_err(|_| RepoError::Io)?;
        let name = folder.file_name();
        let is_folder = fs::symlink_metadata(folder.path()).is_ok_and(|m| m.is_dir());
        if let Some(prefix) = name.to_str().filter(|n| n.len() == 2 && is_folder) {
            take_in(&folder.path(), Some(prefix), &mut left, &mut taken)?;
        }
    }
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use sysdeck_testutil::TempDir;

    fn id(first: &str) -> String {
        format!("{first}{}", "0".repeat(64 - first.len()))
    }

    fn make(root: &Path, relative: &str, bytes: usize) {
        let target = root.join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, vec![1u8; bytes]).unwrap();
    }

    #[test]
    fn only_a_temporary_file_of_the_right_name_in_the_right_place_is_taken() {
        let dir = TempDir::new("leftovers");
        let repo = RepoPath::new(dir.path().join("repo").to_str().unwrap()).unwrap();
        let root = dir.path().join("repo");
        let (a, b, c) = (id("ab"), id("cd"), id("ef"));
        // Taken: a pack, an index file and a snapshot file that a copy was cut in the middle of.
        make(&root, &format!("data/ab/{a}-tmp-"), 100);
        make(&root, &format!("index/{b}-tmp-"), 10);
        make(&root, &format!("snapshots/{c}-tmp-"), 1);
        // Kept: whole files, and names that are not exactly that.
        make(&root, &format!("data/ab/{a}"), 7);
        make(&root, &format!("data/cd/{a}-tmp-"), 7);
        make(&root, &format!("data/ab/{}-tmp-", a.to_uppercase()), 7);
        make(&root, &format!("data/ab/{}-tmp-", &a[..63]), 7);
        make(&root, &format!("data/ab/{a}-tmp"), 7);
        make(&root, &format!("data/ab/x{a}-tmp-"), 7);
        make(&root, &format!("data/{a}-tmp-"), 7);
        // A folder that is not two digits long is not one of the folders of packs, even if the name fits it.
        make(&root, &format!("data/abc/{}-tmp-", id("abc")), 7);
        make(&root, &format!("keys/{b}-tmp-"), 7);
        make(&root, &format!("config-tmp-{b}"), 7);
        fs::create_dir_all(root.join(format!("data/ab/{b}-tmp-"))).unwrap();
        symlink("/etc/passwd", root.join(format!("data/ab/{c}-tmp-"))).unwrap();
        symlink("/etc/passwd", root.join(format!("index/{c}-tmp-"))).unwrap();
        let before = fs::read_dir(&root).unwrap().count();

        let taken = take(&repo).unwrap();
        assert_eq!(
            taken,
            Taken {
                files: 3,
                bytes: 111
            }
        );
        assert!(!root.join(format!("data/ab/{a}-tmp-")).exists());
        assert!(!root.join(format!("index/{b}-tmp-")).exists());
        assert!(!root.join(format!("snapshots/{c}-tmp-")).exists());
        assert!(root.join(format!("data/ab/{a}")).is_file());
        assert!(
            root.join(format!("data/cd/{a}-tmp-")).is_file(),
            "not where its name says"
        );
        assert!(
            root.join(format!("data/ab/{b}-tmp-")).is_dir(),
            "a folder is not entered"
        );
        assert!(
            fs::symlink_metadata(root.join(format!("data/ab/{c}-tmp-")))
                .unwrap()
                .is_symlink()
        );
        assert!(
            fs::symlink_metadata(root.join(format!("index/{c}-tmp-")))
                .unwrap()
                .is_symlink()
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), before);
        assert_eq!(
            take(&repo).unwrap(),
            Taken::default(),
            "nothing is left to take"
        );
    }

    #[test]
    fn a_repository_with_nothing_to_tidy_or_no_folders_is_not_an_error() {
        let dir = TempDir::new("leftovers-empty");
        let repo = RepoPath::new(dir.path().join("none").to_str().unwrap()).unwrap();
        assert_eq!(take(&repo).unwrap(), Taken::default());
        fs::create_dir_all(dir.path().join("none/data/ab")).unwrap();
        assert_eq!(take(&repo).unwrap(), Taken::default());
    }

    #[test]
    fn more_entries_than_the_bound_are_left_alone_and_said() {
        let dir = TempDir::new("leftovers-bound");
        let repo = RepoPath::new(dir.path().join("repo").to_str().unwrap()).unwrap();
        for n in 0..5 {
            make(
                dir.path(),
                &format!("repo/index/{}-tmp-", id(&format!("a{n}"))),
                1,
            );
        }
        assert_eq!(take_within(&repo, 4), Err(RepoError::TooMany));
        assert_eq!(
            fs::read_dir(dir.path().join("repo/index")).unwrap().count(),
            1,
            "four were taken before the bound was met"
        );
        let exact = TempDir::new("leftovers-exact");
        let alone = RepoPath::new(exact.path().join("repo").to_str().unwrap()).unwrap();
        for n in 0..5 {
            make(
                exact.path(),
                &format!("repo/index/{}-tmp-", id(&format!("b{n}"))),
                1,
            );
        }
        assert_eq!(
            take_within(&alone, 5).unwrap().files,
            5,
            "five entries fit in five"
        );
    }
}
