//! What the user chose for the session, read again only when one of its files changed: reading
//! and parsing `config.toml` every few seconds would wake the disk for nothing.

use std::{fs, os::unix::fs::MetadataExt, path::Path, time::SystemTime};

use sysdeck_core::{config::Store, session_power::SessionPower};

/// What a file looks like from outside: a change of contents, a new file put in its place or a
/// link pointed elsewhere changes it. `None` when there is no file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    length: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn of(path: &Path) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        Some(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            length: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

pub struct Choices {
    store: Option<Store>,
    lock_minutes: Option<u16>,
    /// The stamps of the user's file and the default under it when they were last read.
    seen: Option<[Option<Stamp>; 2]>,
    power: SessionPower,
}

impl Choices {
    /// The user's `config.toml`; with no home, the defaults.
    pub fn of_user(lock_minutes: Option<u16>) -> Self {
        Self::over(Store::of_user(), lock_minutes)
    }

    pub fn over(store: Option<Store>, lock_minutes: Option<u16>) -> Self {
        Self {
            store,
            lock_minutes,
            seen: None,
            power: SessionPower::default().locking_after(lock_minutes),
        }
    }

    /// The choices now, and whether they differ from those given last time. The first answer
    /// is always news.
    pub fn now(&mut self) -> (SessionPower, bool) {
        // Looked at before reading: a file written in between is read again next time.
        let stamps = self.stamps();
        let first = self.seen.is_none();
        if self.seen == Some(stamps) {
            return (self.power.clone(), false);
        }
        self.seen = Some(stamps);
        let power = self
            .store
            .as_ref()
            .map_or_else(SessionPower::default, |store| {
                store.load().config.session_power
            })
            .locking_after(self.lock_minutes);
        let changed = first || power != self.power;
        self.power = power;
        (self.power.clone(), changed)
    }

    fn stamps(&self) -> [Option<Stamp>; 2] {
        let Some(store) = &self.store else {
            return [None, None];
        };
        [Some(store.path()), store.base()].map(|path| path.and_then(Stamp::of))
    }
}

#[cfg(test)]
mod tests;
