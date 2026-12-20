//! What the class does with one request.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use sysdeck_backup_repo::{BackupSpec, RepoError, RepoId, Repository, SourceRoot};
use sysdeck_backup_snap::{CopyFailure, Receipt, VolumeList};
use sysdeck_backup_wire::{CaptureRequest, Copier, Reach};

use crate::exclude::Exclusions;

pub struct RepoCopier<R> {
    repo: R,
    /// The only repository that may be written to.
    pinned: RepoId,
    volumes: VolumeList,
    mount_root: PathBuf,
    mounted: fn(&Path) -> bool,
    exclusions: Exclusions,
}

impl<R: Repository> RepoCopier<R> {
    /// `mounted` says whether a folder is a mount point; the system's is [`is_mount_point`].
    pub fn new(
        repo: R,
        pinned: RepoId,
        volumes: VolumeList,
        mount_root: PathBuf,
        mounted: fn(&Path) -> bool,
    ) -> Self {
        Self {
            repo,
            pinned,
            volumes,
            mount_root,
            mounted,
            exclusions: Exclusions::default(),
        }
    }

    /// What a copy leaves out besides the fixed list, which is always left out.
    pub fn with_exclusions(mut self, exclusions: Exclusions) -> Self {
        self.exclusions = exclusions;
        self
    }

    pub fn repository(&self) -> &R {
        &self.repo
    }
}

/// A folder on another device than its parent: something is mounted there. A folder that was
/// only made, which is what a run that has not mounted yet leaves, is not read.
pub fn is_mount_point(path: &Path) -> bool {
    let device = |p: &Path| fs::metadata(p).ok().map(|m| (m.is_dir(), m.dev()));
    match (device(path), path.parent().and_then(device)) {
        (Some((true, inside)), Some((true, outside))) => inside != outside,
        _ => false,
    }
}

pub(crate) fn failure(error: RepoError) -> CopyFailure {
    match error {
        RepoError::Incomplete { .. } => CopyFailure::Incomplete,
        RepoError::Denied => CopyFailure::Unreadable,
        RepoError::Busy => CopyFailure::Busy,
        RepoError::InvalidInput(_) | RepoError::NotFound => CopyFailure::Refused,
        _ => CopyFailure::Failed,
    }
}

impl<R: Repository> Copier for RepoCopier<R> {
    /// The repository is open, so what is asked is whether it is the pinned one.
    fn probe(&mut self) -> Result<Reach, CopyFailure> {
        Ok(if self.repo.pin().id == self.pinned {
            Reach::Reachable
        } else {
            Reach::Wrong
        })
    }

    fn copy(&mut self, request: &CaptureRequest) -> Result<Receipt, CopyFailure> {
        if self.repo.pin().id != self.pinned {
            return Err(CopyFailure::Refused);
        }
        let recorded = self
            .volumes
            .recorded(&request.vg, &request.lv)
            .ok_or(CopyFailure::Refused)?;
        let at = self.mount_root.join(request.run.to_string());
        if !(self.mounted)(&at) {
            return Err(CopyFailure::Refused);
        }
        let root = SourceRoot::new(at.to_str().ok_or(CopyFailure::Refused)?)
            .map_err(|_| CopyFailure::Refused)?;
        let stored = SourceRoot::new(recorded).map_err(|_| CopyFailure::Refused)?;
        let left_out = self.exclusions.for_volume(&request.vg, &request.lv);
        let spec = left_out
            .patterns
            .iter()
            .try_fold(BackupSpec::new(root).stored_as(stored), |spec, pattern| {
                spec.exclude(pattern.clone())
            })
            .map_err(|_| CopyFailure::Refused)?;
        eprintln!(
            "excluded: {} built-in, {} listed",
            left_out.built_in, left_out.listed
        );
        let saved = self.repo.backup(&spec).map_err(failure)?;
        Receipt::new(saved.id.as_str()).map_err(|_| CopyFailure::Failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_of_the_repository_is_a_failure_of_the_copy_that_says_why() {
        for (error, wanted) in [
            (
                RepoError::Incomplete { forgotten: true },
                CopyFailure::Incomplete,
            ),
            (
                RepoError::Incomplete { forgotten: false },
                CopyFailure::Incomplete,
            ),
            (RepoError::Denied, CopyFailure::Unreadable),
            (RepoError::Busy, CopyFailure::Busy),
            (RepoError::InvalidInput("x"), CopyFailure::Refused),
            (RepoError::NotFound, CopyFailure::Refused),
            (RepoError::Io, CopyFailure::Failed),
            (RepoError::Corrupt, CopyFailure::Failed),
            (RepoError::Unavailable, CopyFailure::Failed),
            (RepoError::Internal, CopyFailure::Failed),
            (RepoError::WrongPassword, CopyFailure::Failed),
        ] {
            assert_eq!(failure(error), wanted, "{error:?}");
        }
    }
}
