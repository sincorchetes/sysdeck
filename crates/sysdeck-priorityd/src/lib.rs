//! sysdeck-priorityd: the service that changes the niceness of the processes of other
//! users, and lowers it.
//!
//! It is a service of its own, with a user of its own, so that `CAP_SYS_NICE`, which it
//! needs and nothing else does, is held by no other part of sysdeck. Every request goes
//! through polkit (`org.sysdeck.processes.set-priority`, which always asks for the
//! password) and is written to the journal with who asked.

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

pub mod reprioritizer;
pub mod service;
