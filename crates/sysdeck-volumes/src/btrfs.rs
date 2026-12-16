//! The Btrfs tab: filesystems and their subvolumes, over the Btrfs module of UDisks2.

pub(crate) mod bus;
mod draw;
pub(crate) mod model;
mod panel;
mod parse;
pub(crate) mod storage;

pub use panel::BtrfsPanel;

/// Id that routes messages to this tab.
pub const ID: &str = "btrfs";
