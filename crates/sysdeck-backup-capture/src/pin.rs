//! The pin of the repository: the id of the only repository that the class writes to. Without
//! it, whatever stands in the folder of the repository (another disk, a copy that somebody put
//! there) with a key that opens it would be written to. The pin is made once by root, with the
//! tool of this crate, and is never changed by the class.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;

use sysdeck_backup_repo::{Password, RepoId, RepoPath, Repository, RusticRepository};

use crate::{
    owner::{Owner, give},
    paths::{Paths, Unready, key, open_repository, repository_folder},
};

/// Why the tool did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolError {
    /// A file of the configuration is missing, or not what it must be.
    Unready(Unready),
    /// A repository is already there, or the pin already exists: nothing is overwritten.
    Exists,
    Failed,
}

/// Writes the pin, which must not be there: nothing is overwritten.
pub fn write_pin(paths: &Paths, id: &RepoId) -> Result<(), ToolError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&paths.pin)
        .map_err(|_| ToolError::Exists)?;
    file.write_all(format!("{}\n", id.as_str()).as_bytes())
        .map_err(|_| ToolError::Failed)
}

/// The pin that the file holds.
pub fn read_pin(paths: &Paths) -> Result<RepoId, Unready> {
    crate::paths::small_file(&paths.pin)
        .and_then(|text| RepoId::new(&text).ok())
        .ok_or(Unready::Pin)
}

fn password(paths: &Paths) -> Result<Password, ToolError> {
    key(paths).ok_or(ToolError::Unready(Unready::Key))
}

/// Makes the repository in the folder of the file, with the key of the file, and pins it. A
/// folder that has something in it, or a pin that exists, is `Exists`.
pub fn make_repository(paths: &Paths, owner: Option<Owner>) -> Result<RepoId, ToolError> {
    // The folder is asked for first, so that a missing file of the repository is told as that.
    repository_folder(paths).ok_or(ToolError::Unready(Unready::Repository))?;
    make_repository_with(paths, &password(paths)?, owner)
}

/// The same with the key in memory, which is how a key that was never a file is used.
pub fn make_repository_with(
    paths: &Paths,
    key: &Password,
    owner: Option<Owner>,
) -> Result<RepoId, ToolError> {
    if paths.pin.exists() {
        return Err(ToolError::Exists);
    }
    let folder: RepoPath =
        repository_folder(paths).ok_or(ToolError::Unready(Unready::Repository))?;
    let made = RusticRepository::init(&folder, key).map_err(|e| match e {
        sysdeck_backup_repo::RepoError::AlreadyExists => ToolError::Exists,
        _ => ToolError::Failed,
    })?;
    let id = made.pin().id;
    if let Some(owner) = owner {
        give(&folder.to_path_buf(), owner).map_err(|_| ToolError::Failed)?;
    }
    write_pin(paths, &id)?;
    Ok(id)
}

/// Pins a repository that is already there (made by restic, or by this tool before its pin was
/// lost). The marker that retention needs is written if it is not there.
pub fn pin_repository(paths: &Paths) -> Result<RepoId, ToolError> {
    if paths.pin.exists() {
        return Err(ToolError::Exists);
    }
    let found = open_repository_unpinned(paths)?;
    let _ = found.adopt();
    let id = found.pin().id;
    write_pin(paths, &id)?;
    Ok(id)
}

fn open_repository_unpinned(paths: &Paths) -> Result<RusticRepository, ToolError> {
    open_repository(paths).map_err(ToolError::Unready)
}
