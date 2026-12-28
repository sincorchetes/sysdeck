//! The writer of a restore (`docs/design/backups.md`, "Restore"). **Every record of the repository
//! is hostile**: whoever controlled a past backup, or a damaged repository, chose each name, mode,
//! owner, link and attribute. What is written is therefore decided here and never by the record:
//!
//! - **no path is followed**: the folder to write into is one open descriptor, every name is one
//!   component taken relative to a descriptor and opened with `O_NOFOLLOW`;
//! - **nothing is replaced**: a file is written under a temporary name and moved with
//!   `RENAME_NOREPLACE`, a folder or a link that is there is an error;
//! - **no special bit**: setuid, setgid and sticky are never given, nor is write for everybody;
//! - **no owner and no attribute**: what is written belongs to whoever runs, and extended attributes
//!   and ACLs are only counted;
//! - **no special file**: devices, FIFOs and sockets are counted and never made;
//! - **a link is made only if it stays inside** what is restored, resolved by its words alone;
//! - **folders are `0700` until they are whole**, and a file has its name only when it is whole,
//!   verified and has its mode: a restore that is cut, by an error or by a kill, leaves no file that
//!   is usable under its name;
//! - **everything is checked before anything is written**: the count, the depth, the names and the
//!   room.
//!
//! The library of the repository is not named here: the writer reads through the `Repository` trait.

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

mod cleanup;
mod dir;
mod error;
mod limits;
mod link;
mod own;
mod plan;
mod report;
mod room;
mod step;
mod write;

pub use cleanup::{remove_all, sweep};
pub use dir::Dir;
pub use error::RestoreError;
pub use limits::Limits;
pub use own::hand_over;
pub use report::Report;
pub use room::Room;
pub use step::{Observer, Step};
pub use write::{Request, restore};
