//! The class that copies, ready when it is asked and not before: the repository may not be there
//! (and the schedule asks exactly that), so it is opened only when a copy is wanted. What a copy
//! needs, in order: the list of volumes, the repository, its pin, and the recovery key confirmed.

use sysdeck_backup_lvm::load_volumes;
use sysdeck_backup_repo::RusticRepository;
use sysdeck_backup_snap::{CopyFailure, Receipt};
use sysdeck_backup_wire::{CaptureRequest, Copier, Reach};

use crate::{
    copier::{RepoCopier, is_mount_point},
    exclude::load as load_exclusions,
    paths::{Paths, Unready, open_repository},
    pin::read_pin,
    reach::reach,
    ready::check_recovery,
};

pub struct Lazy {
    paths: Paths,
    ready: Option<RepoCopier<RusticRepository>>,
    /// What stopped it from being ready, if a copy was asked and could not start.
    pub unready: Option<Unready>,
}

impl Lazy {
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            ready: None,
            unready: None,
        }
    }

    fn prepare(&self) -> Result<RepoCopier<RusticRepository>, Unready> {
        let volumes = load_volumes(&self.paths.volumes).map_err(|_| Unready::Volumes)?;
        let repo = open_repository(&self.paths)?;
        let exclusions = load_exclusions(&self.paths.exclude).map_err(|_| Unready::Exclude)?;
        let pinned = read_pin(&self.paths)?;
        check_recovery(&self.paths)?;
        Ok(RepoCopier::new(
            repo,
            pinned,
            volumes,
            self.paths.mount_root.clone(),
            is_mount_point,
        )
        .with_exclusions(exclusions))
    }

    /// The id of a snapshot that lost something and could not be forgotten, for the journal.
    pub fn unforgotten(&self) -> Option<String> {
        let copier = self.ready.as_ref()?;
        copier
            .repository()
            .unforgotten_snapshot()
            .map(|id| id.to_string())
    }
}

impl Copier for Lazy {
    fn copy(&mut self, request: &CaptureRequest) -> Result<Receipt, CopyFailure> {
        if self.ready.is_none() {
            match self.prepare() {
                Ok(copier) => self.ready = Some(copier),
                Err(why) => {
                    eprintln!("not ready: {why:?}");
                    self.unready = Some(why);
                    return Err(CopyFailure::Failed);
                }
            }
        }
        self.ready
            .as_mut()
            .map_or(Err(CopyFailure::Failed), |copier| copier.copy(request))
    }

    fn probe(&mut self) -> Result<Reach, CopyFailure> {
        reach(&self.paths).map_err(|why| {
            eprintln!("not ready: {why:?}");
            CopyFailure::Failed
        })
    }
}
