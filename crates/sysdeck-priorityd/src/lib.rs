//! sysdeck-priorityd: the service that changes the niceness of the processes of other
//! users, and lowers it.
//!
//! It is a service of its own, with a user of its own, so that `CAP_SYS_NICE`, which it
//! needs and nothing else does, is held by no other part of sysdeck. Every request goes
//! through polkit (`org.sysdeck.processes.set-priority`, which always asks for the
//! password) and is written to the journal with who asked.

pub mod reprioritizer;
pub mod service;
