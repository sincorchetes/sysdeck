//! What the login manager of sysdeck (`sysdeck-entryd`) and its greeter share: the binary
//! protocol they speak over a Unix socket, and the catalog of sessions that the manager trusts.
//!
//! The design and the threat model are in `docs/design/login.md`; the evidence for it, in
//! `docs/design/login-audit.md`.

pub mod catalog;
pub mod protocol;

#[cfg(test)]
mod testing;
