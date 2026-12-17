//! The LVM tab: volume groups and their logical volumes, over the LVM2 module of UDisks2.

pub(crate) mod bus;
mod draw;
pub(crate) mod model;
mod panel;
mod parse;
pub(crate) mod storage;

pub use panel::LvmPanel;

/// Id that routes messages to this tab.
pub const ID: &str = "lvm";
