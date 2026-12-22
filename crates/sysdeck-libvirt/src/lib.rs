//! The `Hypervisor` trait of the Machines panel (`docs/design/machines.md`, step 4).
//!
//! The panel is written against [`Hypervisor`]; `sysdeck-libvirt-dbus` (the session connection)
//! and `sysdeck-libvirt-rpc` (the system connection) implement it. Everything libvirt says is
//! untrusted: the types here are built only by checks that bound sizes and counts before
//! allocating, and a malformed reply is an `Err`, never a panic. The [`wire`] module is the one
//! place where a raw reply becomes a checked value, shared by every transport so that they
//! cannot drift; the [`contract`] module is the suite that every transport passes, the in-memory
//! [`FakeHypervisor`] included. No D-Bus, no sockets, no graphics here.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod action;
mod console;
// Test support that other crates run against their transport: it may panic, like any test.
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod contract;
pub mod counters;
mod error;
mod fake;
mod hypervisor;
mod info;
pub mod limits;
mod pin;
mod state;
mod text;
mod uuid;
pub mod wire;
mod world;
mod xml;

pub use action::Action;
pub use console::Console;
pub use error::{GuestFault, HvError, Stale, Unavailable};
pub use fake::FakeHypervisor;
pub use hypervisor::{Call, Capabilities, Hypervisor};
pub use info::{DomainInfo, DomainStats, Flags};
pub use pin::{Pin, Verified, act, verify};
pub use state::DomainState;
pub use text::{SafeText, sanitize};
pub use uuid::DomainUuid;
pub use world::{World, WorldDomain, sample_uuid};
pub use xml::{DomainXml, XmlHash, XmlKind};
