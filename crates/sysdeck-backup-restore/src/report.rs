//! What a restore says of itself: counts, and never a name from the repository.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Report {
    pub folders: u64,
    pub files: u64,
    /// Bytes of the files, all of them verified.
    pub bytes: u64,
    pub links: u64,
    /// Links that were not made: the target is absolute, leaves the restore, is empty, or is not text.
    pub links_skipped: u64,
    /// Devices, FIFOs and sockets: never made.
    pub specials_skipped: u64,
    /// Entries whose record had setuid, setgid or sticky, which were not given.
    pub special_bits_cleared: u64,
    /// Entries whose record let everybody write, which was not given.
    pub world_write_cleared: u64,
    /// Extended attributes and ACLs of the records, none of which is written.
    pub xattrs_dropped: u64,
    /// Entries left out because of their name: not plain, empty, too long, or with a `/`, a `\` or a NUL.
    pub names_refused: u64,
}
