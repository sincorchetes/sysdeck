//! The class that restores, ready when it is asked and not before, as the one that copies is: what a
//! restore needs, in order, is the repository, its pin and the recovery key confirmed for it.

use sysdeck_backup_repo::RusticRepository;
use sysdeck_backup_wire::{RestoreCounts, RestoreFailure, RestoreRequest, Restorer};

use crate::{
    paths::{Paths, Unready, open_repository},
    pin::read_pin,
    ready::check_recovery,
    restorer::{People, RepoRestorer},
};

pub struct LazyRestorer {
    paths: Paths,
    people: People,
    ready: Option<RepoRestorer<RusticRepository>>,
    /// What stopped it from being ready, if a restore was asked and could not start.
    pub unready: Option<Unready>,
}

impl LazyRestorer {
    pub fn new(paths: Paths, people: People) -> Self {
        Self {
            paths,
            people,
            ready: None,
            unready: None,
        }
    }

    fn prepare(&self) -> Result<RepoRestorer<RusticRepository>, Unready> {
        let repo = open_repository(&self.paths)?;
        let pinned = read_pin(&self.paths)?;
        check_recovery(&self.paths)?;
        Ok(RepoRestorer::new(
            repo,
            pinned,
            &self.paths.restore_root,
            self.people.clone(),
        ))
    }
}

impl Restorer for LazyRestorer {
    fn restore(&mut self, request: &RestoreRequest) -> Result<RestoreCounts, RestoreFailure> {
        if self.ready.is_none() {
            match self.prepare() {
                Ok(restorer) => self.ready = Some(restorer),
                Err(why) => {
                    eprintln!("not ready: {why:?}");
                    self.unready = Some(why);
                    return Err(RestoreFailure::Failed);
                }
            }
        }
        match self.ready.as_mut() {
            Some(restorer) => restorer.restore(request),
            None => Err(RestoreFailure::Failed),
        }
    }
}
