//! Every bound, in one place. Each is checked before anything is allocated for what it limits.

/// Bytes of a path, of the repository, of a source or inside a snapshot.
pub const MAX_PATH_BYTES: usize = 4096;
/// Bytes of one name inside a path.
pub const MAX_NAME_BYTES: usize = 255;
/// Bytes of the password of a repository.
pub const MAX_PASSWORD_BYTES: usize = 1024;
/// Exclude patterns of one backup (`docs/design/backups.md`: at most 256).
pub const MAX_EXCLUDES: usize = 256;
/// Bytes of one exclude pattern (at most 512).
pub const MAX_PATTERN_BYTES: usize = 512;
/// Snapshots one listing returns; more is `TooMany`.
pub const MAX_SNAPSHOTS: usize = 10_000;
/// Paths and tags kept from one snapshot record.
pub const MAX_PATHS_PER_SNAPSHOT: usize = 64;
/// Entries of one folder in a listing (at most 5,000); the rest is cut off and flagged.
pub const MAX_ENTRIES_PER_DIR: usize = 5_000;
/// Bytes one `read_file_at` returns.
pub const MAX_READ_BYTES: usize = 1 << 20;
/// Characters kept of a text that came from the repository.
pub const MAX_TEXT_CHARS: usize = 256;
/// Largest number of snapshots a keep rule may name (each count).
pub const MAX_KEEP: u32 = 1_000;
