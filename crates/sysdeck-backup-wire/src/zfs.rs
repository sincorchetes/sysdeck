//! The wire of the classes of ZFS: the calls of `ZfsRunner` as lines, as the ones of LVM are
//! (`docs/design/backups.md`, "ZFS"). One request, one reply, one connection; a request is one line of
//! `verb key=value …`, strict and bounded, with names, numbers and nothing else; a reply is `ERR kind`
//! or `OK` and its fields. **Nothing that is free text crosses, no flag and no option crosses either**:
//! the class makes the command from the verb and the values, and the mount options are its own.
//!
//! The verbs are eight, in two classes that are two units: `zfs-snapshot` reads, makes, holds and
//! removes snapshots, and `zfs-mount` mounts one and unmounts it.

mod client;
mod reply;
mod request;
mod server;

pub use client::SocketZfs;
pub use reply::{MAX_OURS, MAX_ZFS_REPLY};
pub use request::ZfsRequest;
pub use server::serve_zfs;
