//! The programs that open the repository start only if it is the pinned one **and its recovery key
//! was confirmed**: a key sealed to this machine is lost with it, and a system that depends on one
//! with no copy that somebody has checked is not to be trusted with backups.

use std::fs::File;
use std::io::Read;

use sysdeck_backup_key::Confirmation;

use crate::{
    paths::{Paths, Unready},
    pin::read_pin,
};

/// A record is one short line.
const MAX_RECORD: u64 = 512;

/// `Ok` when the record names the repository that is pinned.
pub fn check_recovery(paths: &Paths) -> Result<(), Unready> {
    let pinned = read_pin(paths)?;
    let mut text = String::new();
    File::open(&paths.recovery)
        .and_then(|file| file.take(MAX_RECORD + 1).read_to_string(&mut text))
        .map_err(|_| Unready::Recovery)?;
    let record = (text.len() as u64 <= MAX_RECORD)
        .then(|| Confirmation::decode(&text).ok())
        .flatten()
        .ok_or(Unready::Recovery)?;
    record
        .is_for(&pinned)
        .then_some(())
        .ok_or(Unready::Recovery)
}
