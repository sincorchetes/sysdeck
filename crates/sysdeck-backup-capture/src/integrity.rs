//! The restore test of the round of maintenance (`docs/design/backups.md`, "Retention, integrity and
//! alarms"): a few files of the **latest** snapshot, picked at random, are read back whole and checked
//! against what the snapshot says of them. A backup that cannot be restored is not a backup, and a `check`
//! of the structure does not say it.
//!
//! The record asks for the files to be restored into a scratch folder and compared. They are not written
//! here: `Repository::copy_file` verifies every blob against its hash as it is read and checks the content
//! id and the size against the record, so reading into a sink proves the same and writes nothing, which
//! lets the round keep its promise of writing only the repository and having no capability at all. The
//! writer that puts files on a disk (the hardened one of the restore) is tested by its own machine.
//!
//! Bounded on every side, because the repository is the one thing here that is not trusted: at most
//! `MAX_FILES` files, none over `MAX_FILE_BYTES`, `MAX_TOTAL_BYTES` in all, and the walk that finds them
//! stops at a number of folders and of entries.

use sysdeck_backup_repo::{EntryKind, NodeId, RepoError, Repository, SnapshotId, TreePath};

pub const MAX_FILES: u8 = 10;
pub const MAX_FILE_BYTES: u64 = 64 << 20;
pub const MAX_TOTAL_BYTES: u64 = 256 << 20;

/// How far the walk that looks for files goes: the repository is not trusted, so a tree with no end (or a
/// very wide one) costs a bounded time. What is not reached is not part of the sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub folders: usize,
    pub entries: usize,
    pub depth: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            folders: 20_000,
            entries: 500_000,
            depth: 64,
        }
    }
}

/// What the test did: how many files it read back, how many bytes, and how many did not read back as
/// the snapshot says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tested {
    pub files: u32,
    pub bytes: u64,
    pub failed: u32,
}

/// A file that may be picked: where it is, the id of its content and its size, as the record says.
struct Candidate {
    path: TreePath,
    content: NodeId,
    size: u64,
}

/// A number below `bound` (which is not 0) that nobody can predict: the keys of `RandomState` come from
/// the system, and a sample that could be predicted is one that a damaged file could hide from.
pub fn unpredictable(bound: u64) -> u64 {
    use std::hash::BuildHasher;
    std::collections::hash_map::RandomState::new()
        .hash_one(bound)
        .checked_rem(bound)
        .unwrap_or(0)
}

/// Walks the snapshot and keeps `wanted` of the files at random, each as likely as any other
/// (reservoir sampling), without ever holding more than `wanted` of them.
fn pick<R: Repository>(
    repo: &R,
    snapshot: &SnapshotId,
    wanted: usize,
    bounds: &Bounds,
    random: &mut dyn FnMut(u64) -> u64,
) -> Result<Vec<Candidate>, RepoError> {
    let mut chosen: Vec<Candidate> = Vec::with_capacity(wanted);
    let (mut eligible, mut entries, mut folders) = (0_u64, 0_usize, 0_usize);
    let mut stack = vec![(TreePath::root(), 0_usize)];
    // The counts stop at the most a number holds, which is over every bound but that one.
    while let Some((dir, depth)) = stack.pop() {
        folders = folders.saturating_add(1);
        if folders > bounds.folders {
            break;
        }
        for (name, node) in repo.list_nodes(snapshot, &dir)?.entries {
            entries = entries.saturating_add(1);
            if entries > bounds.entries {
                return Ok(chosen);
            }
            let Ok(path) = dir.join(&name) else { continue };
            match (node.kind, node.id) {
                (EntryKind::Folder, _) if depth < bounds.depth => {
                    stack.push((path, depth.saturating_add(1)));
                }
                (EntryKind::File, Some(content)) if (1..=MAX_FILE_BYTES).contains(&node.size) => {
                    eligible = eligible.saturating_add(1);
                    let one = Candidate {
                        path,
                        content,
                        size: node.size,
                    };
                    if chosen.len() < wanted {
                        chosen.push(one);
                    } else if let Some(kept) = usize::try_from(random(eligible))
                        .ok()
                        .and_then(|slot| chosen.get_mut(slot))
                    {
                        *kept = one;
                    }
                }
                _ => {}
            }
        }
    }
    Ok(chosen)
}

/// Reads back up to `files` random files of the latest snapshot. A snapshot with nothing to read is a
/// test of nothing (`Tested::default()`), not a failure. A file that does not read back as the snapshot
/// says (a blob that fails its hash, a size or an id that is not the record's) counts in `failed`; a
/// disk or a destination that fails is an error of the round, not a verdict on the data.
pub fn restore_test<R: Repository>(
    repo: &R,
    files: u8,
    random: &mut dyn FnMut(u64) -> u64,
) -> Result<Tested, RepoError> {
    restore_test_within(repo, files, &Bounds::default(), random)
}

/// The same with the bounds of the walk said, so that a test can reach them.
pub fn restore_test_within<R: Repository>(
    repo: &R,
    files: u8,
    bounds: &Bounds,
    random: &mut dyn FnMut(u64) -> u64,
) -> Result<Tested, RepoError> {
    let wanted = usize::from(files.min(MAX_FILES));
    if wanted == 0 {
        return Ok(Tested::default());
    }
    let Some(latest) = repo.snapshots()?.pop() else {
        return Ok(Tested::default());
    };
    let mut done = Tested::default();
    for one in pick(repo, &latest.id, wanted, bounds, random)? {
        let within = done
            .bytes
            .checked_add(one.size)
            .filter(|bytes| *bytes <= MAX_TOTAL_BYTES);
        let Some(bytes) = within else {
            continue;
        };
        done.files = done.files.saturating_add(1);
        done.bytes = bytes;
        let read = repo.copy_file(
            &latest.id,
            &one.path,
            &one.content,
            one.size,
            &mut std::io::sink(),
        );
        if !read_back(read, one.size)? {
            done.failed = done.failed.saturating_add(1);
        }
    }
    Ok(done)
}

/// Whether one file read back as the snapshot says: whole, or not. What the data does is a verdict (a blob
/// that fails its hash, an id or a size that is not the record's); what the disk or the destination does
/// is not, and goes up as the error of the round.
fn read_back(read: Result<u64, RepoError>, size: u64) -> Result<bool, RepoError> {
    match read {
        Ok(bytes) => Ok(bytes == size),
        Err(RepoError::Corrupt | RepoError::Changed | RepoError::NotFound) => Ok(false),
        Err(other) => Err(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_data_says_is_a_verdict() {
        assert_eq!(read_back(Ok(7), 7), Ok(true));
        assert_eq!(read_back(Ok(6), 7), Ok(false));
        assert_eq!(read_back(Ok(8), 7), Ok(false));
        for data in [RepoError::Corrupt, RepoError::Changed, RepoError::NotFound] {
            assert_eq!(read_back(Err(data), 7), Ok(false), "{data:?}");
        }
    }

    #[test]
    fn what_the_disk_says_is_an_error_of_the_round() {
        for disk in [
            RepoError::Io,
            RepoError::Unavailable,
            RepoError::Busy,
            RepoError::Internal,
            RepoError::TooMany,
        ] {
            assert_eq!(read_back(Err(disk), 7), Err(disk), "{disk:?}");
        }
    }
}
