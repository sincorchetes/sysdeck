//! What is bounded before anything read from a disk is kept.

/// Bytes of a `mimeapps.list`.
pub const MAX_FILE: usize = 1_048_576;
/// Bytes of one line of a `mimeapps.list`.
pub const MAX_LINE: usize = 65_536;
/// Lines of a `mimeapps.list`.
pub const MAX_LINES: usize = 50_000;
/// `key=value` lines of a `mimeapps.list`.
pub const MAX_ENTRIES: usize = 10_000;
/// Desktop file ids in one key.
pub const MAX_IDS: usize = 256;
/// Folders searched for data and configuration (each of the two lists).
pub const MAX_DIRS: usize = 16;
/// Bytes of a desktop file, a list of types or an XML description.
pub const MAX_SMALL_FILE: usize = 65_536;
/// Bytes of the files that list every type (`types`, `globs2`).
pub const MAX_LIST_FILE: usize = 4_194_304;
/// Desktop files kept.
pub const MAX_APPS: usize = 20_000;
/// MIME types kept.
pub const MAX_TYPES: usize = 20_000;
/// Types one desktop file says it opens.
pub const MAX_TYPES_PER_APP: usize = 1024;
/// Glob patterns kept for one type.
pub const MAX_GLOBS: usize = 64;
/// Levels of folders below `applications/`.
pub const MAX_DEPTH: usize = 4;
/// Bytes of a MIME type or of a desktop file id.
pub const MAX_NAME: usize = 255;
/// Characters of a description or of the name of an application.
pub const MAX_TEXT: usize = 256;
