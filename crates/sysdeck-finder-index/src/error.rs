use std::fmt;
use std::io;

/// Why an index could not be written or read. Nothing here is a panic: a file that is not what the
/// scan writes is an error that says which way it is not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file system said no.
    Io(io::ErrorKind),
    /// There is no index.
    Missing,
    /// Not a file (a folder, a pipe, a link), so it is not opened.
    NotAFile,
    /// Longer than [`crate::MAX_FILE_BYTES`].
    TooBig,
    /// It does not start as an index does.
    BadMagic,
    /// An index of a version that this program does not know.
    UnknownVersion(u16),
    /// A flag that is not defined is set.
    BadFlags,
    /// More entries than [`crate::MAX_ENTRIES`].
    TooManyEntries,
    /// It ends before it should.
    Truncated,
    /// A kind of entry that is not defined.
    BadKind { at: usize },
    /// An entry whose path cannot be one (see [`crate::is_valid_path`]); `at` counts entries from 0.
    BadPath { at: usize },
    /// Bytes after the last entry.
    TrailingBytes,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(kind) => write!(f, "the file system said: {kind}"),
            Self::Missing => f.write_str("there is no index"),
            Self::NotAFile => f.write_str("the index is not a file"),
            Self::TooBig => f.write_str("the index is too big"),
            Self::BadMagic => f.write_str("this is not an index"),
            Self::UnknownVersion(version) => write!(f, "an index of version {version}, unknown"),
            Self::BadFlags => f.write_str("the index has a flag that is not defined"),
            Self::TooManyEntries => f.write_str("the index has too many entries"),
            Self::Truncated => f.write_str("the index ends too soon"),
            Self::BadKind { at } => write!(f, "the entry {at} has a kind that is not defined"),
            Self::BadPath { at } => write!(f, "the entry {at} has a path that cannot be one"),
            Self::TrailingBytes => f.write_str("the index has bytes after its last entry"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::Missing,
            kind => Self::Io(kind),
        }
    }
}
