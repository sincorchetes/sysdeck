//! The index of the names of the files in the home of the user, for the Finder
//! (`docs/design/finder.md`): what it holds, its bytes, and how it is kept on disk. No D-Bus, no
//! graphics, no dependency: `std` only, and no `unsafe`.
//!
//! The index is a file that a program of the user writes and a panel reads, so what is read is not
//! trusted: its size, its number of entries and every path are bounded and checked before they are
//! used, and anything that is not an index is an [`Error`], never a panic.

mod error;
mod format;
mod model;
mod paths;
mod store;

pub use error::Error;
pub use format::{MAX_ENTRIES, MAX_FILE_BYTES, decode, encode};
pub use model::{Entry, Index, Kind};
pub use paths::{MAX_PATH_BYTES, is_valid_path};
pub use store::{FILE_NAME, load, write_atomic};
