//! What the class answers to a restore: the counts, or one word that says why not.

use crate::{
    error::WireError,
    fields::{self, Line},
};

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

/// Why a request did not end well. A word, and nothing of what the repository holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreFailure {
    /// The request is not one that this class serves: a person that is not one, a repository that is not the pinned one.
    Refused,
    /// What was confirmed is not what the snapshot holds now.
    Changed,
    /// The snapshot or the path is not there.
    Missing,
    /// More entries or levels than a restore may have.
    Limit,
    /// There is no room for it.
    NoSpace,
    /// Another run holds the repository.
    Busy,
    Failed,
}

const WORDS: [(&str, RestoreFailure); 7] = [
    ("refused", RestoreFailure::Refused),
    ("changed", RestoreFailure::Changed),
    ("missing", RestoreFailure::Missing),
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

/// `ERR <word>` and its line break.
pub fn encode_failure(why: RestoreFailure) -> String {
    let word = WORDS
        .iter()
        .find_map(|(word, known)| (*known == why).then_some(*word));
    format!("ERR {}\n", word.unwrap_or("failed"))
}

/// A line that is `ERR <word>`: the word, or an error if it is not one of the list; `None` for a line
/// that is not an `ERR` at all.
pub fn decode_failure(text: &str) -> Option<Result<RestoreFailure, WireError>> {
    let word = text.strip_prefix("ERR ")?;
    Some(
        WORDS
            .iter()
            .find(|(known, _)| *known == word)
            .map(|(_, failure)| *failure)
            .ok_or(WireError::Malformed("a reason of the list")),
    )
}

/// The reply of the class to a restore: the counts, or why not.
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
        Err(why) => encode_failure(*why),
    }
}

/// `text` has no end of line.
pub fn decode_reply(text: &str) -> Result<Result<RestoreCounts, RestoreFailure>, WireError> {
    if let Some(failure) = decode_failure(text) {
        return failure.map(Err);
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
