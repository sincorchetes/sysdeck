//! The ZFS tab: pools, datasets and snapshots, over `sysdeck-zfsd` (see `docs/design/volumes.md`).

pub(crate) mod bus;
mod draw;
pub(crate) mod model;
mod panel;

pub use panel::ZfsPanel;

/// Id that routes messages to this tab.
pub const ID: &str = "zfs";
