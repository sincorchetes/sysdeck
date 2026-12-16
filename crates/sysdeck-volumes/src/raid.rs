//! The RAID tab: arrays of disks of the system (`mdraid`).

pub(crate) mod bus;
mod draw;
mod job;
pub(crate) mod model;
mod panel;
mod parse;
mod storage;

pub use panel::RaidPanel;

/// Id that routes messages to this tab.
pub const ID: &str = "raid";
