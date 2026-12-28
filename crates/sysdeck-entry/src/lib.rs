//! What the login manager of sysdeck (`sysdeck-entryd`) and its greeter share: the binary
//! protocol they speak over a Unix socket, and the catalog of sessions that the manager trusts.
//!
//! The design and the threat model are in `docs/design/login.md`; the evidence for it, in
//! `docs/design/login-audit.md`.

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

pub mod catalog;
pub mod protocol;

#[cfg(test)]
mod testing;
