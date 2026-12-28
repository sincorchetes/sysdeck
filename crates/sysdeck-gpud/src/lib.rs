//! sysdeck-gpud: the service that limits the power a graphics card may draw.
//!
//! It is a service of its own, with a user of its own and **no capability**: the `power1_cap`
//! file of each card belongs to a group that a udev rule gives to that user and to nothing
//! else. What it may do is narrow (see `sysdeck_core::gpu_power`): a limit is a whole number of
//! watts inside the least and the most the chip itself says, or the chip's own default. A card
//! is named by its place on the PCI bus, never by a path. Setting a limit goes through polkit
//! (`org.sysdeck.gpu.power-cap`); giving the default back asks for nothing. Every request is
//! written to the journal with who asked.

// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

pub mod hardware;
pub mod service;
