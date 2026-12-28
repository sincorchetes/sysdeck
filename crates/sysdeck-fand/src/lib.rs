//! sysdeck-fand: the service that holds a fan at a speed, for a while at a time.
//!
//! It is a service of its own, with a user of its own and **no capability**: the `pwmN` and
//! `pwmN_enable` files of the fans belong to a group that a udev rule gives to that user and to
//! nothing else. A fan held by hand and then forgotten can cook the machine, so what it does
//! is narrow (see `sysdeck_core::fan`): a speed is between 25 and 100 percent, a hold is a
//! **lease** that ends by itself after 90 seconds unless it is asked for again, nothing is
//! held while the machine is hot, and when the service stops (or the unit says so, with
//! `--restore`) every fan goes back to the control the chip had before. A fan is named by
//! the chip it belongs to, never by a path. Every request goes through polkit
//! (`org.sysdeck.fans.control`) and is written to the journal with who asked.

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

pub mod cli;
pub mod hardware;
pub mod holds;
pub mod service;
