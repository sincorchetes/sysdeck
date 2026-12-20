//! The panel of the system backups (`docs/design/backups.md`, "The panel"): the snapshots of the
//! repository, the folders inside one, and a restore of a file or a folder into a new folder of the
//! person. It asks `org.sysdeck.Backups1.Restore` as the person and shows what the service says;
//! polkit decides, and the agent of the terminal asks for the password.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use std::sync::Arc;

use sysdeck_panel::PanelView;

mod client;
mod dbus;
mod draw;
#[cfg(test)]
mod fake;
mod jobs;
mod model;
mod panel;
mod state;
mod text;

pub use client::{Answer, BackupsClient};
pub use dbus::{DbusClient, failure_of};
pub use model::{Delivered, Entry, Failure, JobState, Kind, Listing, Pin, Snapshot, Status};

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "backups";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::BackupsPanel::new(Arc::new(DbusClient::system())))
}

#[cfg(test)]
mod tests;
