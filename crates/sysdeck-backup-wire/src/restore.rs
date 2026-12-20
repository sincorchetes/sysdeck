//! The fifth socket of the backups: the one of the class that puts what a snapshot holds into a
//! folder that is handed to a person. Like the capture it is **long** (a restore of a large tree takes
//! as long as it takes) and the connection is the leash.
//!
//! `restore run=<id> snapshot=<64 hex> id=<64 hex> uid=<n> gid=<n> path=<plain path>` is answered by
//! `OK <counts>` or `ERR <word>`. **Who the files are given to is a number that the service took from
//! the bus and from polkit**, never from the person's own words, and the class checks it again; what is
//! restored is **what was confirmed**: the snapshot, the path inside it and the id of what was seen
//! there. The reply has counts and no name from the repository.

/// Where the class listens: the unit of the socket says the same (`packaging/systemd`).
pub const RESTORE_SOCKET: &str = "/run/sysdeck-backup-restore.sock";

use crate::{
    error::WireError,
    fields::{self, Line},
};
use sysdeck_backup_snap::RunId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreRequest {
    pub run: RunId,
    /// The id of the snapshot, 64 lowercase hex digits.
    pub snapshot: String,
    /// The id of what the person saw at `path` (the content of a file, the tree of a folder).
    pub id: String,
    pub uid: u32,
    pub gid: u32,
    /// Inside the snapshot, as `/a/b`; `/` is the top. Plain characters only.
    pub path: String,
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

impl RestoreRequest {
    pub fn encode(&self) -> String {
        format!(
            "restore run={} snapshot={} id={} uid={} gid={} path={}\n",
            self.run, self.snapshot, self.id, self.uid, self.gid, self.path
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
        let path = line.take("path")?;
        line.end()?;
        let path = if path == "/" {
            path.to_owned()
        } else {
            fields::plain_path(path)?
                .to_str()
                .ok_or(WireError::Malformed("a plain absolute path"))?
                .to_owned()
        };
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

/// What a restore did, in counts: never a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RestoreCounts {
    pub folders: u64,
    pub files: u64,
    pub bytes: u64,
    pub links: u64,
    pub links_skipped: u64,
    pub specials_skipped: u64,
    pub special_bits_cleared: u64,
    pub world_write_cleared: u64,
    pub xattrs_dropped: u64,
    pub names_refused: u64,
}

/// Why a restore did not end well. A word, and nothing of what the repository holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreFailure {
    /// The request is not one that this class serves: a person that is not one, a repository that is not the pinned one.
    Refused,
    /// What was confirmed is not what the snapshot holds now.
    Changed,
    /// More entries or levels than a restore may have.
    Limit,
    /// There is no room for it.
    NoSpace,
    /// Another run holds the repository.
    Busy,
    Failed,
}

const WORDS: [(&str, RestoreFailure); 6] = [
    ("refused", RestoreFailure::Refused),
    ("changed", RestoreFailure::Changed),
    ("limit", RestoreFailure::Limit),
    ("nospace", RestoreFailure::NoSpace),
    ("busy", RestoreFailure::Busy),
    ("failed", RestoreFailure::Failed),
];

/// The order of the fields of a reply, which is the one of [`RestoreCounts`].
const KEYS: [&str; 10] = [
    "folders",
    "files",
    "bytes",
    "links",
    "links_skipped",
    "specials_skipped",
    "bits_cleared",
    "wwrite_cleared",
    "xattrs_dropped",
    "names_refused",
];

impl RestoreCounts {
    fn values(&self) -> [u64; 10] {
        [
            self.folders,
            self.files,
            self.bytes,
            self.links,
            self.links_skipped,
            self.specials_skipped,
            self.special_bits_cleared,
            self.world_write_cleared,
            self.xattrs_dropped,
            self.names_refused,
        ]
    }
}

/// The reply of the class: the counts, or why not.
pub fn encode_reply(reply: &Result<RestoreCounts, RestoreFailure>) -> String {
    match reply {
        Ok(counts) => {
            let fields: Vec<String> = KEYS
                .iter()
                .zip(counts.values())
                .map(|(key, value)| format!("{key}={value}"))
                .collect();
            format!("OK {}\n", fields.join(" "))
        }
        Err(why) => {
            let word = WORDS
                .iter()
                .find_map(|(word, known)| (known == why).then_some(*word));
            format!("ERR {}\n", word.unwrap_or("failed"))
        }
    }
}

/// `text` has no end of line.
pub fn decode_reply(text: &str) -> Result<Result<RestoreCounts, RestoreFailure>, WireError> {
    if let Some(word) = text.strip_prefix("ERR ") {
        let failure = WORDS
            .iter()
            .find(|(known, _)| *known == word)
            .map(|(_, failure)| *failure)
            .ok_or(WireError::Malformed("a reason of the list"))?;
        return Ok(Err(failure));
    }
    let mut line = Line::parse(text)?;
    if line.verb != "OK" {
        return Err(WireError::Malformed("a reply is OK or ERR"));
    }
    let mut values = [0u64; 10];
    for (slot, key) in values.iter_mut().zip(KEYS) {
        *slot = fields::number(line.take(key)?)?;
    }
    line.end()?;
    let [
        folders,
        files,
        bytes,
        links,
        links_skipped,
        specials_skipped,
        special_bits_cleared,
        world_write_cleared,
        xattrs_dropped,
        names_refused,
    ] = values;
    Ok(Ok(RestoreCounts {
        folders,
        files,
        bytes,
        links,
        links_skipped,
        specials_skipped,
        special_bits_cleared,
        world_write_cleared,
        xattrs_dropped,
        names_refused,
    }))
}
