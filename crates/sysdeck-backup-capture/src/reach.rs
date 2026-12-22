//! Is the destination there? Asked by the schedule before it makes a snapshot, and answered here
//! because only this class can: the repository is its user's and closed to everyone else, and it
//! has the key and the pin.
//!
//! **Offline** is a folder that is not there or that holds nothing: the mount point of a disk that
//! is not plugged in. It is not an error, and the copy is skipped without a snapshot being made.
//! **Wrong** is a folder that holds something that is not the pinned repository (another one, a
//! disk of somebody else's, a repository whose key is not ours): that is not a disk that is away. A
//! folder with the pinned repository is **reachable**.

use std::fs::{self, File};

use sysdeck_backup_wire::Reach;

use crate::{
    paths::{Paths, Unready, open_repository, repository_folder},
    pin::read_pin,
};

pub fn reach(paths: &Paths) -> Result<Reach, Unready> {
    let folder = repository_folder(paths).ok_or(Unready::Repository)?;
    let mut entries = match fs::read_dir(folder.as_path()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Reach::Offline),
        Err(_) => return Err(Unready::Open),
        Ok(entries) => entries,
    };
    if entries.next().is_none() {
        return Ok(Reach::Offline);
    }
    let pinned = read_pin(paths)?;
    match open_repository(paths) {
        Ok(repo) => {
            use sysdeck_backup_repo::Repository;
            Ok(if repo.pin().id == pinned {
                Reach::Reachable
            } else {
                Reach::Wrong
            })
        }
        Err(Unready::Open) => Ok(Reach::Wrong),
        Err(other) => Err(other),
    }
}

/// Whether the destination is no longer there or no longer answers, asked after a round that failed in
/// the middle. What is in the cache of the kernel still reads after a cable is pulled (the file system
/// turns read-only and goes on serving what it has), so `reach` alone says it is there; the question is
/// also asked of the disk: a sync of the folder of the repository fails with an I/O error when the disk
/// under it does. Only asked on the way out of a failure, so it costs nothing on the way of a good round.
pub fn destination_failing(paths: &Paths) -> bool {
    let synced = repository_folder(paths).is_some_and(|folder| {
        File::open(folder.as_path())
            .and_then(|f| f.sync_all())
            .is_ok()
    });
    !synced || !matches!(reach(paths), Ok(Reach::Reachable))
}
