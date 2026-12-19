//! A backup that the library finished while it lost something is not kept: its snapshot is
//! forgotten again (alone, under the guards of retention), and if that cannot be done the id is
//! noted on the repository value so that whoever runs maintenance knows which snapshot to remove.

use super::{RusticRepository, backup, heard, noted, repo_id, retention};
use crate::{
    error::RepoError, info::SnapshotInfo, repository::Repository, retention::Forgotten,
    spec::BackupSpec,
};

pub(super) fn backup(
    this: &mut RusticRepository,
    spec: &BackupSpec,
) -> Result<SnapshotInfo, RepoError> {
    let (saved, problems) = {
        let _held = this.shared()?;
        heard::listen()?;
        let repo = this.open_now()?;
        if repo_id(&repo)? != this.id {
            return Err(RepoError::NotARepository);
        }
        let saved = backup::run(repo, spec)?;
        (saved, heard::problems())
    };
    if problems == 0 {
        return Ok(saved);
    }
    // The shared hold is gone, so that the forget may take the repository alone.
    let forgotten = matches!(
        retention::forget(this, &saved.id, &this.pin()),
        Ok(Forgotten::Done)
    );
    if !forgotten {
        // Best effort: the run fails either way, and the id is also kept on the value.
        let _ = noted::note(&this.path, &saved.id);
        this.left = Some(saved.id);
    }
    Err(RepoError::Incomplete { forgotten })
}
