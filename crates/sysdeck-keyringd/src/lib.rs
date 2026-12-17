//! The keyring of the session: the service that holds the key of the vault while it is
//! unlocked, on the session bus as `org.sysdeck.Keyring1`. See `docs/design/keyring.md`.
//!
//! It is the only program that ever has the key. Secrets come in and go out in pipes, never in
//! a message, and nothing here writes one to the journal.

pub mod config;
pub mod harden;
pub mod pipe;
pub mod service;
pub mod shared;
pub mod state;
pub mod triggers;
