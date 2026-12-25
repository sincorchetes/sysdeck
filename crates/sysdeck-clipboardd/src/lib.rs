//! The clipboard history of the session: what was copied, newest first, **in memory only**, and
//! readable only by the programs of sysdeck where the user acts. See `docs/design/clipboard.md`.

#![forbid(unsafe_code)]

pub mod capture;
pub mod choose;
pub mod failure;
pub mod history;
pub mod label;
pub mod lasting;
pub mod owners;
pub mod put;
pub mod read;
pub mod service;
pub mod settings;
pub mod watch;
