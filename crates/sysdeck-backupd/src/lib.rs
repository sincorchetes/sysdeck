//! `org.sysdeck.Backups1`, the front of the system backups (`docs/design/backups.md`, "The
//! service and the unit of the run"). It decides nothing about **what** is copied: that is a file
//! of root's, which the privileged class enforces again. It only turns a request on the bus into a
//! line on a socket, after polkit and after the same file.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod calendar;
pub mod jobs;
pub mod places;
pub mod restore_error;
pub mod restore_jobs;
pub mod restore_parts;
pub mod restore_service;
pub mod restore_work;
pub mod restores;
pub mod runs;
pub mod service;
pub mod summary;
