//! The schedule of the system backups (`docs/design/backups.md`, "Schedule, offline target, power").
//!
//! One timer per hour asks "is a copy due?", like anacron, so no unit is ever generated for a
//! volume and a laptop that slept catches up when it wakes. What it asks is answered here, from two
//! things: **the state** of the volume, which every run writes when it ends (a manual one as well as
//! a scheduled one, so that a copy started by hand is not made again an hour later), and **the profile**
//! of the calendar, a small file of root's. The decisions are pure functions of the time that they are
//! given: a test owns the clock.
//!
//! A clock that is wrong must not stop the backups: a time in the future is not a reason to wait for
//! it, so it counts as if it had not been written.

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

mod due;
mod error;
mod maintained;
mod outcome;
mod profile;
mod profile_file;
mod stale;
mod standing;
mod state;
mod store;

pub use due::{Due, Late, due, late};
pub use error::StateError;
pub use maintained::{
    How, MAINTAINED_FILE, Maintained, Verdict, read_maintained, write_maintained,
};
pub use outcome::Outcome;
pub use profile::Profile;
pub use profile_file::{PROFILE_FILE, load_profile};
pub use stale::{REPOSITORY_PIN_FILE, STALE_AFTER, reference, stale};
pub use standing::{Standing, standing};
pub use state::VolumeState;
pub use store::{read, read_of, record, record_of, write, write_of};
