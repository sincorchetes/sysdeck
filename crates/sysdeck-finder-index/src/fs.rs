//! What the walk needs of a file system, so that it is tried with one that is in memory
//! ([`crate::MemoryFilesystem`]) and run with the real one ([`crate::RealFilesystem`]).

use std::ffi::OsString;
use std::io;
use std::path::Path;

use crate::model::Kind;

/// One name in a directory, as the file system says it: what it is, and without following a link
/// (a link to a directory is [`Kind::Other`], and is not entered).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: OsString,
    pub kind: Kind,
}

/// What reading a directory gave.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    /// Up to the limit that was asked.
    pub found: Vec<Found>,
    /// There were more than the limit.
    pub cut: bool,
    /// Names that the file system could not give (an error in the middle of the directory).
    pub unreadable: usize,
}

pub trait Filesystem {
    /// The names in `directory`, at most `limit` of them: a directory with more is [`Listing::cut`],
    /// and is not read to its end, so that what is held is bounded.
    fn entries(&self, directory: &Path, limit: usize) -> io::Result<Listing>;

    /// The number of the file system that `path` is on, without following a link: two paths with
    /// different numbers are on different file systems.
    fn device(&self, path: &Path) -> io::Result<u64>;
}
