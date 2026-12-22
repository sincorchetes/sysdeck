//! Every bound of the reader, in one place (docs/design/machines.md, "Source of truth").

/// The whole document, checked before anything is parsed.
pub const MAX_XML_BYTES: usize = 1 << 20;
pub const MAX_DEPTH: usize = 32;
pub const MAX_ELEMENTS: usize = 10_000;
/// Attributes of one element.
pub const MAX_ATTRIBUTES: usize = 64;
/// Attributes of the whole document.
pub const MAX_TOTAL_ATTRIBUTES: usize = 50_000;
pub const MAX_NAME_BYTES: usize = 128;
pub const MAX_VALUE_BYTES: usize = 8 * 1024;
/// The text of one element.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
/// The disks `guest_disks` gives for one domain; a domain with more is an error, not a short list.
pub const MAX_GUEST_DISKS: usize = 64;
