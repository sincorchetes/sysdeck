//! What the user chose for the notices (`[backup_notices]` in `config.toml`, see
//! `sysdeck_core::backup_notices`), read each time there is something to decide, so that a change is
//! seen at once. The file is the user's own and is read, never written.

use sysdeck_core::{backup_notices::BackupNotices, config::Store};

pub trait Settings: Send + Sync {
    fn current(&self) -> BackupNotices;
}

/// The `config.toml` of the user; the defaults if it cannot be read.
pub struct OfUser;

impl Settings for OfUser {
    fn current(&self) -> BackupNotices {
        from_store(Store::of_user())
    }
}

/// What `store` holds of the notices; the defaults if there is no store or it cannot be read.
pub fn from_store(store: Option<Store>) -> BackupNotices {
    store.map_or_else(BackupNotices::default, |store| {
        store.load().config.backup_notices
    })
}

/// A choice that does not change (the tests).
pub struct Fixed(pub BackupNotices);

impl Settings for Fixed {
    fn current(&self) -> BackupNotices {
        self.0.clone()
    }
}
