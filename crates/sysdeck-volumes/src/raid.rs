//! The RAID tab: arrays of disks of the system (`mdraid`).

pub(crate) mod bus;
mod draw;
pub(crate) mod model;
mod panel;
mod parse;
pub(crate) mod storage;

pub use panel::RaidPanel;

/// Id that routes messages to this tab.
pub const ID: &str = "raid";
