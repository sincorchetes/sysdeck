//! Who may call a D-Bus method: the server side of authorization with polkit.
//!
//! Every privileged service of sysdeck (`sysdeckd`, `sysdeck-signalsd`) asks this
//! before it acts, through the [`Authorizer`] trait, so polkit can be faked in tests.
//! The agent that asks the user for a password is `sysdeck-auth`, in the TUI.

mod authorizer;
mod details;
mod polkit;
#[cfg(feature = "testing")]
pub mod testing;

pub use authorizer::{AuthError, Authorizer, require, require_for};
pub use details::Details;
pub use polkit::PolkitAuthorizer;
