//! Who may call a D-Bus method: the server side of authorization with polkit.
//!
//! Every privileged service of sysdeck (`sysdeckd`, `sysdeck-signalsd`) asks this
//! before it acts, through the [`Authorizer`] trait, so polkit can be faked in tests.
//! The agent that asks the user for a password is `sysdeck-auth`, in the TUI.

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

mod authorizer;
mod details;
mod polkit;
// Code of the tests, built only for them: it may panic, as a test does.
#[cfg(feature = "testing")]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]
pub mod testing;

pub use authorizer::{AuthError, Authorizer, require, require_for};
pub use details::Details;
pub use polkit::PolkitAuthorizer;
