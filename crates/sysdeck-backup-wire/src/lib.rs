//! How the driver of a backup run (`sysdeck-backup-cycle`, no capability) talks to the two classes
//! that hold `CAP_SYS_ADMIN` (`docs/design/backups.md`, "The wire of the classes").
//!
//! One request, one reply, one connection: the privileged process lives for a moment, not for the
//! length of a run. A request is one line of `verb key=value ...`, strict (order, presence, number
//! of fields, one spelling for each value) and bounded; a reply is `ERR kind` or `OK` and its
//! fields. No text of a program and no free text of the driver crosses: names, numbers and a few
//! words of a closed list. [`SocketRunner`] is a `SnapshotRunner` and an `Inventory`, so the run
//! and the sweep of `sysdeck-backup-snap` do not know they are talking to a socket; [`serve`] is
//! what a class does with a connection.
//!
//! No privileges, no commands, no `unsafe`, and one dependency: the model.

#![forbid(unsafe_code)]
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

mod btrfs;
mod capture;
mod capture_client;
mod capture_server;
mod client;
mod cycle;
mod duplex;
mod error;
mod fields;
mod listing;
mod pct;
mod probe;
mod progress;
pub mod reply;
mod request;
mod restore;
mod restore_server;
pub mod run_line;
mod server;
mod source;
mod sweep;
mod zfs;

pub use btrfs::{
    BtrfsRequest, MAX_BTRFS_OURS, MAX_BTRFS_REPLY, MAX_MOUNTED, SocketBtrfs, serve_btrfs,
};
pub use capture::{CaptureReply, CaptureRequest};
pub use capture_client::{Dial, SocketCapture, UnixDial, probe};
pub use capture_server::{Copier, serve_capture};
pub use client::SocketRunner;
pub use cycle::{Beginning, CycleRequest, Refusal, end_line, read_line};
pub use duplex::{Connect, Duplex, UnixConnect};
pub use error::WireError;
pub use fields::{MAX_LINE, plain_path};
pub use listing::{
    Head, Kind, MAX_ENTRIES, MAX_ENTRY_ROW, MAX_NAME, MAX_SNAPSHOT_ROW, MAX_SNAPSHOTS,
    MAX_SNAPSHOTS_REPLY, MAX_TREE_REPLY, SnapshotRow, Snapshots, Tree, TreeRow, decode_entry,
    decode_snapshot, decode_snapshots, decode_tree, encode_entry, encode_snapshot,
    encode_snapshots, encode_tree,
};
pub use pct::{decode as decode_text, encode as encode_text};
pub use probe::Reach;
pub use progress::{Progress, decode_progress, encode_progress};
pub use reply::{MAX_REPLY, MAX_ROW};
pub use request::Request;
pub use restore::{
    Asked, PEOPLE_GIDS, PEOPLE_UIDS, RESTORE_SOCKET, RestoreCounts, RestoreFailure, RestoreRequest,
    SNAPSHOTS, TreeRequest, decode_failure, decode_reply, encode_failure, encode_reply,
};
pub use restore_server::{PROGRESS_EVERY, Restorer, serve_restore, serve_restore_telling};
pub use server::{Class, Served, serve};
pub use sweep::{Counts, CycleAsk, Swept};
pub use zfs::{MAX_OURS, MAX_ZFS_REPLY, SocketZfs, ZfsRequest, serve_zfs};
