//! The wire of the classes of Btrfs: the calls of `BtrfsRunner` as lines, as the ones of LVM and of ZFS
//! are (`docs/design/backups.md`, "Btrfs"). One request, one reply, one connection; a request is one
//! line of `verb key=value …`, strict and bounded, with names, numbers and nothing else; a reply is
//! `ERR kind` or `OK` and its fields. **Nothing that is free text crosses, and no flag and no option
//! crosses either**: the class makes the command from the verb and the values, and the options of the
//! mounts are its own.
//!
//! The verbs are eight, in two classes that are two units: `btrfs-snapshot` reads a subvolume and
//! makes, lists and removes snapshots, and `btrfs-mount` mounts the top level of a file system and
//! a snapshot, unmounts them and says which mounts of runs there are.

mod client;
mod reply;
mod request;
mod server;

pub use client::SocketBtrfs;
pub use reply::{MAX_BTRFS_REPLY, MAX_MOUNTED, MAX_OURS as MAX_BTRFS_OURS};
pub use request::BtrfsRequest;
pub use server::serve_btrfs;
