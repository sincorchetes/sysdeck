//! The bounds on everything that comes from cupsd, a printer or a user. They are checked before
//! anything is allocated (`docs/design/printing.md`, "Security rules").

use std::time::Duration;

/// The whole IPP message of a response.
pub const MAX_MESSAGE_BYTES: usize = 1 << 20;
/// A document sent with `Print-Job`.
pub const MAX_DOCUMENT_BYTES: usize = 8 << 20;
/// One group per printer or job of a list, so this is above `MAX_JOBS`; the record says 256, which
/// could not hold the 500 printers it also allows.
pub const MAX_GROUPS: usize = 2100;
pub const MAX_ATTRIBUTES_PER_GROUP: usize = 512;
pub const MAX_VALUES_PER_ATTRIBUTE: usize = 64;
/// An attribute name, and the value of `name`, `keyword` and the like.
pub const MAX_NAME_BYTES: usize = 255;
pub const MAX_TEXT_BYTES: usize = 1024;
pub const MAX_URI_BYTES: usize = 4096;
pub const MAX_OCTETS_BYTES: usize = 1024;
/// How deep collections may nest.
pub const MAX_NESTING: usize = 4;
pub const MAX_PRINTERS: usize = 500;
pub const MAX_JOBS: usize = 2000;
/// Entries of `CUPS-Get-PPDs`. The record says 5,000, but one group is read per entry and
/// `MAX_GROUPS` is 2,100, so the list is narrowed by make or device id instead.
pub const MAX_PPDS: usize = 2000;
/// The status line, the headers and the trailers of an HTTP message, together.
pub const MAX_HEADER_BYTES: usize = 16 << 10;
pub const MAX_HEADER_LINES: usize = 64;
/// The whole exchange: connect, send and read the answer.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// How many columns a text that goes to a screen may take.
pub const TEXT_WIDTH: usize = 255;
