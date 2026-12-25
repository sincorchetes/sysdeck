//! A small IPP client for the unix socket of cupsd (`docs/design/printing.md`).
//!
//! Everything that comes back is untrusted: sizes, counts and lengths are bounded before
//! anything is allocated, malformed input is an error and never a panic, and every text goes
//! through [`sanitize`] before it can be drawn. No D-Bus, no graphics, no `unsafe`, no process
//! is spawned and no library of CUPS is linked.

#![forbid(unsafe_code)]

mod client;
pub mod codes;
mod error;
mod http;
pub mod limits;
mod model;
mod operations;
mod owner;
mod ppd;
mod sanitize;
mod subscriptions;
mod types;
pub mod wire;

pub use client::{CUPS_SOCKET, Client};
pub use error::{Error, HttpError, WireError};
pub use model::{Job, JobState, Printer, PrinterState};
pub use operations::{JobsQuery, WhichJobs};
pub use ppd::{Ppd, PpdName, PpdQuery};
pub use sanitize::{SafeText, sanitize};
pub use subscriptions::{Event, LEAST_LEASE, MOST_LEASE, SubscriptionId};
pub use types::{Invalid, JobId, MimeType, PrinterName, Uri};
