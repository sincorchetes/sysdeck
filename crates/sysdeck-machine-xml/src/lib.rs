//! libvirt domain XML for the Machines panel (`docs/design/machines.md`).
//!
//! The **writer** takes an `Applicable` profile and nothing else, writes with a real XML writer
//! (every value escaped, no string concatenation) and checks its own output. The **reader**
//! takes the XML of an existing domain from libvirt, which is untrusted, bounds it, maps what
//! the schema can say, lists every element it cannot, and says when the machine is locked.
//! No D-Bus, no RPC, no filesystem, no TOML text.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod error;
mod guest_disks;
pub mod limits;
mod metadata;
mod reader;
mod tree;
mod verify;
mod writer;

pub use error::XmlError;
pub use guest_disks::{GuestDisk, GuestDiskSource, guest_disks};
pub use metadata::METADATA_NAMESPACE;
pub use reader::{LockReason, ReadDomain, read_domain};
pub use verify::verify;
pub use writer::to_xml;
