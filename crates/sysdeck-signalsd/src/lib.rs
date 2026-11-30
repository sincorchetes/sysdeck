//! sysdeck-signalsd: the service that signals the processes of other users.
//!
//! It is a service of its own, with a user of its own, so that `CAP_KILL`, which it
//! needs and nothing else does, is held by no other part of sysdeck. Every request goes
//! through polkit (`org.sysdeck.processes.signal`, which always asks for the password)
//! and is written to the journal with who asked.

pub mod journal;
pub mod service;
pub mod signaller;
