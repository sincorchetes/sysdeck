//! The guards of the fake and its `forget`, in their own file so that `fake.rs` stays under its size.

use super::FakeRepository;
use crate::{
    error::RepoError,
    id::SnapshotId,
    incomplete::{Pruned, Settled},
    retention::{Forgotten, PruneSummary, RepoPin, Skip},
};

impl FakeRepository {
    pub(super) fn guards(&self, pin: &RepoPin) -> Option<Skip> {
        if self.offline {
            Some(Skip::Unreachable)
        } else if pin.id != self.id {
            Some(Skip::WrongRepository)
        } else if !self.marker {
            Some(Skip::MarkerMissing)
        } else if pin.device != self.device {
            Some(Skip::WrongDevice)
        } else if self.locked {
            Some(Skip::Locked)
        } else if self.damaged {
            Some(Skip::CheckFailed)
        } else {
            None
        }
    }

    /// The same guards as the real one: the check of the structure is not one of them, so that
    /// a damaged repository can still lose an incomplete snapshot.
    pub(super) fn forget_one(
        &mut self,
        id: &SnapshotId,
        pin: &RepoPin,
    ) -> Result<Forgotten, RepoError> {
        if let Some(skip) = self.guards(pin).filter(|skip| *skip != Skip::CheckFailed) {
            return Ok(Forgotten::Skipped(skip));
        }
        let before = self.snapshots.len();
        self.snapshots.retain(|s| &s.info.id != id);
        if self.snapshots.len() == before {
            return Err(RepoError::NotFound);
        }
        Ok(Forgotten::Done)
    }
}

impl FakeRepository {
    /// A test puts a snapshot on the list of incomplete ones, as a backup that could not forget
    /// its own would.
    pub fn note_incomplete(&mut self, id: SnapshotId) {
        if !self.noted.contains(&id) {
            self.noted.push(id);
        }
    }

    /// A test says that this much data is used by no snapshot, for `prune` to take.
    pub fn leave_unused(&mut self, bytes: u64) {
        self.unused = bytes;
    }

    pub(super) fn noted(&self) -> Vec<SnapshotId> {
        self.noted.clone()
    }

    pub(super) fn settle_noted(&mut self, pin: &RepoPin) -> Settled {
        let mut settled = Settled::default();
        for id in self.noted.clone() {
            match self.forget_one(&id, pin) {
                Ok(Forgotten::Done) => settled.forgotten.push(id),
                Err(RepoError::NotFound) => settled.gone.push(id),
                _ => settled.kept.push(id),
            }
        }
        self.noted.retain(|id| settled.kept.contains(id));
        settled
    }

    pub(super) fn prune_unused(&mut self, pin: &RepoPin) -> Pruned {
        if let Some(skip) = self.guards(pin) {
            return Pruned::Skipped(skip);
        }
        let bytes_removed = std::mem::take(&mut self.unused);
        Pruned::Done(PruneSummary {
            packs_removed: u64::from(bytes_removed > 0),
            bytes_removed,
        })
    }
}

impl FakeRepository {
    pub(super) fn snapshot(&self, id: &SnapshotId) -> Result<&super::Stored, RepoError> {
        self.snapshots
            .iter()
            .find(|s| &s.info.id == id)
            .ok_or(RepoError::NotFound)
    }
}
