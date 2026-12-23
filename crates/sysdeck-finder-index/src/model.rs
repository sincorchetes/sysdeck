//! What an index holds, in memory.

/// What a path is, as the walk saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Directory,
    /// A link, a socket, a device: anything that is neither of the other two.
    Other,
}

impl Kind {
    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::File => 0,
            Self::Directory => 1,
            Self::Other => 2,
        }
    }

    pub(crate) fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::File),
            1 => Some(Self::Directory),
            2 => Some(Self::Other),
            _ => None,
        }
    }
}

/// One thing the walk found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    /// Relative to the home: no `/` at the start or the end, no empty part, no `.` or `..`, no NUL
    /// (`crate::paths::is_valid_path`), and text, so that it can be shown.
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Index {
    /// When the pass was made, in seconds of the clock since 1970.
    pub scanned_at: u64,
    /// The pass reached a bound and stopped: what is here is not everything.
    pub partial: bool,
    /// How many directories and names the pass could not read or could not take (not text).
    pub skipped: u32,
    pub entries: Vec<Entry>,
}
