//! Where the custody stands, for whoever asks.

use sysdeck_backup_capture::read_pin;
use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::RepoId;

use crate::{layout::Layout, seal::exists};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    No,
    /// There is a record, but of another repository than the pinned one.
    OfAnother,
    /// Unix seconds.
    Yes(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub sealed: bool,
    /// How: `tpm2 pcrs=7`, `host+tpm2 pcrs=7`, `host`.
    pub sealing: Option<String>,
    pub pin: Option<RepoId>,
    pub confirmed: Confirmed,
    /// A key in a plain file, which should not be there.
    pub plain_key: bool,
}

impl Status {
    /// Sealed, pinned, confirmed, and no key in a file.
    pub fn is_well(&self) -> bool {
        self.sealed
            && self.pin.is_some()
            && matches!(self.confirmed, Confirmed::Yes(_))
            && !self.plain_key
    }
}

pub fn status(layout: &Layout) -> Status {
    let pin = read_pin(&layout.paths).ok();
    let record = std::fs::read_to_string(&layout.paths.recovery)
        .ok()
        .and_then(|text| Confirmation::decode(&text).ok());
    let confirmed = match (&record, &pin) {
        (None, _) => Confirmed::No,
        (Some(record), Some(pin)) if record.is_for(pin) => Confirmed::Yes(record.at),
        _ => Confirmed::OfAnother,
    };
    Status {
        sealed: exists(&layout.credential),
        sealing: std::fs::read_to_string(&layout.sealing)
            .ok()
            .map(|text| text.trim().to_owned()),
        pin,
        confirmed,
        plain_key: exists(&layout.legacy_key),
    }
}
