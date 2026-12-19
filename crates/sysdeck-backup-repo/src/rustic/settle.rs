//! Maintenance of the snapshots that were noted as incomplete: each is forgotten under the guards
//! of `forget`, and a line leaves the list only for a snapshot that was forgotten or is not there.

use super::{RusticRepository, noted, retention};
use crate::{
    error::RepoError,
    incomplete::Settled,
    retention::{Forgotten, RepoPin},
};

pub(super) fn settle(this: &RusticRepository, pin: &RepoPin) -> Result<Settled, RepoError> {
    let mut settled = Settled::default();
    for id in noted::read(&this.path)? {
        match retention::forget(this, &id, pin) {
            Ok(Forgotten::Done) => settled.forgotten.push(id),
            Err(RepoError::NotFound) => settled.gone.push(id),
            Ok(Forgotten::Skipped(_)) | Err(_) => settled.kept.push(id),
        }
    }
    let done: Vec<_> = settled
        .forgotten
        .iter()
        .chain(&settled.gone)
        .cloned()
        .collect();
    noted::settle(&this.path, &done)?;
    Ok(settled)
}
