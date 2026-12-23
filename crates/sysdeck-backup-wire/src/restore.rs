//! The fifth socket of the backups: the one of the class that puts what a snapshot holds into a folder
//! that is handed to a person, and that says what the repository holds so that a person can choose.
//! Like the capture it is **long** (a restore of a large tree takes as long as it takes) and the
//! connection is the leash; the lists are short and nobody needs to cancel them.
//!
//! - `restore run=<id> snapshot=<64 hex> id=<64 hex> uid=<n> gid=<n> path=<path>` is answered by
//!   `OK <counts>` or `ERR <word>`. **Who the files are given to is a number that the service took from
//!   the bus and from polkit**, never from the person's own words, and the class checks it again; what
//!   is restored is **what was confirmed**: the snapshot, the path inside it and the id of what was seen
//!   there, which the class reads again right before it writes.
//! - `snapshots` and `tree snapshot=<64 hex> path=<path>`: the lists (`listing.rs`).
//!
//! A path is written `pct` (`pct.rs`): its names come from the volume and may hold anything. The replies
//! have counts and rows and no free text of a program.

use crate::{
    error::WireError,
    fields::{self, Line},
    listing::MAX_NAME,
    pct,
};
use sysdeck_backup_snap::RunId;

pub use answer::{
    RestoreCounts, RestoreFailure, decode_failure, decode_reply, encode_failure, encode_reply,
};

mod answer;

/// Where the class listens: the unit of the socket says the same (`packaging/systemd`).
pub const RESTORE_SOCKET: &str = "/run/sysdeck-backup-restore.sock";

/// The numbers of the people of a machine: users from `1000` up to the dynamic users of systemd, groups
/// from `100` (`users`), which is where the groups of the system end. A restore is given only to them.
pub const PEOPLE_UIDS: std::ops::Range<u32> = 1000..60_000;
pub const PEOPLE_GIDS: std::ops::Range<u32> = 100..60_000;

/// The verb that asks for the snapshots.
pub const SNAPSHOTS: &str = "snapshots";

/// Bytes of a path inside a snapshot, once decoded (the limit of the repository layer).
const MAX_PATH: usize = 4_096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreRequest {
    pub run: RunId,
    /// The id of the snapshot, 64 lowercase hex digits.
    pub snapshot: String,
    /// The id of what the person saw at `path` (the content of a file, the tree of a folder).
    pub id: String,
    pub uid: u32,
    pub gid: u32,
    /// Inside the snapshot, as `/a/b`; `/` is the top.
    pub path: String,
}

/// Which folder of which snapshot to list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRequest {
    pub snapshot: String,
    pub path: String,
}

/// What a line of the socket asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Restore(RestoreRequest),
    Snapshots,
    Tree(TreeRequest),
}

fn hex64(value: &str) -> Result<String, WireError> {
    let plain = value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    plain
        .then(|| value.to_owned())
        .ok_or(WireError::Malformed("an id of 64 lowercase hex digits"))
}

fn id(value: &str) -> Result<u32, WireError> {
    u32::try_from(fields::number(value)?).map_err(|_| WireError::Malformed("a user or group id"))
}

/// A path inside a snapshot: `/`, or `/` and names, none empty, `.` or `..`, none with a control
/// character, at most 4096 bytes in all.
fn path(field: &str) -> Result<String, WireError> {
    let text = pct::decode(field, true, MAX_PATH)?;
    let bad = WireError::Malformed("a path inside a snapshot");
    let names = text.strip_prefix('/').ok_or(bad)?;
    let fine = names.is_empty()
        || names.split('/').all(|n| {
            !n.is_empty()
                && n != "."
                && n != ".."
                && n.len() <= MAX_NAME
                && !n.contains(char::is_control)
        });
    fine.then_some(text).ok_or(bad)
}

impl RestoreRequest {
    pub fn encode(&self) -> String {
        format!(
            "restore run={} snapshot={} id={} uid={} gid={} path={}\n",
            self.run,
            self.snapshot,
            self.id,
            self.uid,
            self.gid,
            pct::encode(&self.path, true)
        )
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        let mut line = Line::parse(text)?;
        if line.verb != "restore" {
            return Err(WireError::Malformed("a verb of the protocol"));
        }
        let run = RunId::parse(line.take("run")?).map_err(|_| WireError::Malformed("a run id"))?;
        let snapshot = hex64(line.take("snapshot")?)?;
        let confirmed = hex64(line.take("id")?)?;
        let (uid, gid) = (id(line.take("uid")?)?, id(line.take("gid")?)?);
        let path = path(line.take("path")?)?;
        line.end()?;
        Ok(Self {
            run,
            snapshot,
            id: confirmed,
            uid,
            gid,
            path,
        })
    }
}

impl TreeRequest {
    pub fn encode(&self) -> String {
        format!(
            "tree snapshot={} path={}\n",
            self.snapshot,
            pct::encode(&self.path, true)
        )
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        let mut line = Line::parse(text)?;
        if line.verb != "tree" {
            return Err(WireError::Malformed("a verb of the protocol"));
        }
        let snapshot = hex64(line.take("snapshot")?)?;
        let path = path(line.take("path")?)?;
        line.end()?;
        Ok(Self { snapshot, path })
    }
}

impl Asked {
    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        if text == SNAPSHOTS {
            return Ok(Self::Snapshots);
        }
        match text.split(' ').next() {
            Some("restore") => RestoreRequest::decode(text).map(Self::Restore),
            Some("tree") => TreeRequest::decode(text).map(Self::Tree),
            _ => Err(WireError::NotForThisClass),
        }
    }
}
