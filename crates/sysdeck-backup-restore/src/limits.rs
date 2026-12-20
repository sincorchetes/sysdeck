//! The bounds of a restore, checked **before** a byte is written.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Entries in all, of every kind.
    pub entries: usize,
    /// Levels of folders below the one that is written into.
    pub depth: usize,
    /// Bytes of one name.
    pub name: usize,
    /// Bytes of the targets of all the links together: what is kept in memory for them.
    pub link_bytes: usize,
}

impl Default for Limits {
    /// 100,000 entries, 64 levels, 255 bytes a name, 16 MiB of links.
    fn default() -> Self {
        Self {
            entries: 100_000,
            depth: 64,
            name: 255,
            link_bytes: 16 << 20,
        }
    }
}
