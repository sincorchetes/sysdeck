//! What the class says of the repository when it is asked to list: the snapshots, and the entries of a
//! folder of one. It **only reads**: it holds no lock of its own, makes no folder, opens none of the
//! places where a restore is made and is given nothing to give; it is what the writer and the delivery
//! of `restorer.rs` are not, and a test keeps it so (a list works where the folder of the restores is
//! not there). Everything it says comes from the repository and is cleaned by its layer; the rows are
//! escaped on the wire.

use sysdeck_backup_repo::{EntryKind, RepoError, Repository, SnapshotId, TreePath};
use sysdeck_backup_wire::RestoreFailure;
use sysdeck_backup_wire::{
    Kind, MAX_SNAPSHOTS, SnapshotRow, Snapshots, Tree, TreeRequest, TreeRow,
};

fn failure(error: RepoError) -> RestoreFailure {
    match error {
        RepoError::NotFound => RestoreFailure::Missing,
        RepoError::Busy => RestoreFailure::Busy,
        RepoError::TooMany => RestoreFailure::Limit,
        _ => RestoreFailure::Failed,
    }
}

/// The newest `MAX_SNAPSHOTS`, newest first; a repository with more says so.
pub(crate) fn snapshots<R: Repository>(repo: &R) -> Result<Snapshots, RestoreFailure> {
    let mut all = repo.snapshots().map_err(failure)?;
    all.sort_by(|a, b| (b.time, &b.id).cmp(&(a.time, &a.id)));
    let truncated = all.len() > MAX_SNAPSHOTS;
    all.truncate(MAX_SNAPSHOTS);
    let rows = all
        .into_iter()
        .map(|snapshot| SnapshotRow {
            id: snapshot.id.as_str().to_owned(),
            time: snapshot.time,
            host: if snapshot.host.is_empty() {
                "unknown".to_owned()
            } else {
                snapshot.host
            },
            paths: snapshot.paths.len(),
            path: snapshot
                .paths
                .first()
                .cloned()
                .unwrap_or_else(|| "/".to_owned()),
        })
        .collect();
    Ok(Snapshots { rows, truncated })
}

/// The entries of the folder that the request names.
pub(crate) fn tree<R: Repository>(repo: &R, request: &TreeRequest) -> Result<Tree, RestoreFailure> {
    let refused = |_| RestoreFailure::Refused;
    let snapshot = SnapshotId::new(&request.snapshot).map_err(refused)?;
    let dir = match request.path.trim_start_matches('/') {
        "" => TreePath::root(),
        inside => TreePath::new(inside).map_err(refused)?,
    };
    let listing = repo.list_dir(&snapshot, &dir).map_err(failure)?;
    let rows = listing
        .entries
        .into_iter()
        .map(|entry| TreeRow {
            kind: match entry.kind {
                EntryKind::File => Kind::File,
                EntryKind::Folder => Kind::Folder,
                EntryKind::Symlink => Kind::Link,
                EntryKind::Special => Kind::Special,
            },
            size: entry.size,
            id: entry.node.map(|id| id.as_str().to_owned()),
            name: entry.name,
        })
        .collect();
    Ok(Tree {
        rows,
        truncated: listing.truncated,
        hidden: listing.hidden_names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_way_a_read_can_stop_is_a_word_of_the_wire() {
        for (error, word) in [
            (RepoError::NotFound, RestoreFailure::Missing),
            (RepoError::Busy, RestoreFailure::Busy),
            (RepoError::TooMany, RestoreFailure::Limit),
            (RepoError::Corrupt, RestoreFailure::Failed),
            (RepoError::Io, RestoreFailure::Failed),
            (RepoError::Unavailable, RestoreFailure::Failed),
        ] {
            assert_eq!(failure(error), word, "{error:?}");
        }
    }
}
