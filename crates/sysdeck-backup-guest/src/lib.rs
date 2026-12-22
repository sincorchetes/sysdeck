//! What to freeze before a snapshot of a volume (`docs/design/backups.md`, "Libvirt guest freeze").
//!
//! A host snapshot of the volume that holds the disks of a running machine is only crash-consistent
//! for the file systems *inside* the guest; asking the guest agent to freeze them first makes it
//! consistent. This crate is the **decision**, with no IO: from what the profile wants ([`Wanted`]) and
//! what the runner saw ([`Seen`], with each disk already placed on a volume of the run or not), it
//! gives a [`Plan`] with one [`Item`] for each machine. Nothing here talks to libvirt, reads a file or
//! decides a path: **what is not known is never taken for good news**.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod error;
mod plan;
mod seen;
mod wanted;

pub use error::PlanError;
pub use plan::{Action, Cause, Item, Plan, Skipped, plan};
pub use seen::{Disk, MAX_DISKS, Placement, Seen};
pub use wanted::{MAX_DOMAINS, OnAgentFailure, Wanted};
