//! What sysdeck may ask of ZFS. The panel, `sysdeck-zfsd` and the program that runs `zpool`
//! and `zfs` all check against this, so nothing a caller sends reaches ZFS as it is.

pub mod class;
pub mod kind;
pub mod listing;
pub mod mountpoint;
pub mod names;
pub mod prop;
pub mod protocol;
pub mod request;
pub mod secret;

pub use class::Class;
pub use kind::Kind;
pub use prop::Property;
pub use request::{Command, Invalid, Program, Request};
pub use secret::Passphrase;

/// Most pools, datasets with their snapshots, and devices of a pool that are read or taken.
pub const MAX_POOLS: usize = 32;
pub const MAX_ENTRIES: usize = 1024;
pub const MAX_DEVICES: usize = 32;
