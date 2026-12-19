//! The guards of the fake and its `forget`, in their own file so that `fake.rs` stays under its size.

use super::FakeRepository;
use crate::{
    error::RepoError,
    id::SnapshotId,
    retention::{Forgotten, RepoPin, Skip},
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
