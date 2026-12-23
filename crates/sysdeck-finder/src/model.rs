//! What the panel holds of the index, and what it is told about it.

use sysdeck_finder_index::{Index, Kind};

/// One result: the path from the home, and what the index says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    pub kind: Kind,
}

/// What is known of the index that was read, without the names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub entries: usize,
    /// The seconds of the clock since 1970 at which the pass was made.
    pub scanned_at: u64,
    pub partial: bool,
    pub skipped: u32,
}

impl Summary {
    pub fn of(index: &Index) -> Self {
        Self {
            entries: index.entries.len(),
            scanned_at: index.scanned_at,
            partial: index.partial,
            skipped: index.skipped,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexState {
    /// Not read yet.
    Loading,
    /// There is no home to look for the index in (no `HOME` that is a full path).
    NoHome,
    /// No pass has been made.
    Missing,
    /// There is a file and it is not an index (what the reader said).
    Unreadable(String),
    Ready(Summary),
}

/// What looking again at a path, before it is offered, found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// It is there and it is what the index said.
    Present,
    Gone,
    /// There is something with that name, but it is not what the index said (a file where there was a
    /// folder, a link where there was a file).
    Changed,
}

/// What a path that was looked at again is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    /// To be offered to the clipboard.
    Copy,
    /// To be shown in its folder, by the panel that shows files.
    Reveal,
}
