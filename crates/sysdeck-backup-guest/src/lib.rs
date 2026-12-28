//! What to freeze before a snapshot of a volume (`docs/design/backups.md`, "Libvirt guest freeze").
//!
//! A host snapshot of the volume that holds the disks of a running machine is only crash-consistent
//! for the file systems *inside* the guest; asking the guest agent to freeze them first makes it
//! consistent. This crate is the **decision**, with no IO: from what the profile wants ([`Wanted`]) and
//! what the runner saw ([`Seen`], with each disk already placed on a volume of the run or not), it
//! gives a [`Plan`] with one [`Item`] for each machine. Nothing here talks to libvirt, reads a file or
//! decides a path: **what is not known is never taken for good news**.
//!
//! It also holds the text of the three files of the unit that does the freezing, as pure codecs (the
//! unit opens and writes the files): the profile ([`parse_profile`]), the journal of what may be
//! frozen ([`parse_frozen`]) and the record of the last pass ([`Record`]).

#![forbid(unsafe_code)]
// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

mod codec;
mod error;
mod frozen;
mod line;
mod pin;
mod plan;
mod profile;
mod record;
mod seen;
mod wanted;

pub use codec::CodecError;
pub use error::PlanError;
pub use frozen::{MAX_FROZEN_BYTES, parse_frozen, render_frozen};
pub use line::{Bad, Command, MAX_ABORTS, MAX_LINE, MAX_REPLY, Refusal, Reply, parse_command};
pub use pin::DiskPin;
pub use plan::{Action, Cause, Item, Plan, Skipped, plan};
pub use profile::{MAX_PROFILE_BYTES, parse_profile, render_profile};
pub use record::{MAX_RECORD_BYTES, Outcome, Record, Why};
pub use seen::{Disk, MAX_DISKS, Placement, Seen};
pub use wanted::{MAX_DOMAINS, OnAgentFailure, Wanted};
