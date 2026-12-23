//! The `Hypervisor` of `qemu:///session` over libvirt-dbus (`docs/design/machines.md`, step 5).
//!
//! `org.libvirt` on the **session** bus, where there is no polkit and the user bus is the
//! identity. Everything the service says is untrusted: it is read as bounded dictionaries and
//! turned into checked values by `sysdeck_libvirt::wire`, the code that the RPC client shares.
//! libvirt-dbus is not linked: it is a process on the bus.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod client;
mod convert;
mod errors;
mod names;

pub use client::DbusHypervisor;
