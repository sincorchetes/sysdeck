//! The vault of the keyring: the format of its file, the encryption, the slots that hold its key,
//! the entries and the one-time codes. No D-Bus, no graphics, no `unsafe`. See
//! `docs/design/keyring.md`.
//!
//! What is read from a file is untrusted: every size, count and parameter is bounded before
//! anything is allocated, and a file that is not whole or not what it says is an error and never
//! a panic.

pub mod crypto;
pub mod entry;
pub mod limits;
pub mod slot;
pub mod store;
pub mod totp;
pub mod vault;

pub use entry::{Entry, Kind};
pub use vault::{Error, SlotKind, Vault};
