//! The service of the session that follows the system backups for the user (`docs/design/backups.md`,
//! "State and alarms"): it asks the service of the system for how they stand as a whole, **which is
//! numbers and no name**, tells the programs of sysdeck where the user acts and nobody else, and tells
//! the user when a backup fails or is late, once a day at most for each. It holds nothing but that
//! summary, in memory, and a small file with when each kind of notice was told.

#![forbid(unsafe_code)]

pub mod ask;
pub mod follow;
pub mod notices;
pub mod owners;
pub mod say;
pub mod service;
pub mod settings;
pub mod told;
pub mod words;

rust_i18n::i18n!("locales", fallback = "en-US");
