//! The service that changes netplan's configuration. It holds no capability: it edits the YAML,
//! has systemd and `networkd` apply it, and puts it back unless the change is confirmed.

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

pub mod apply;
pub mod files;
pub mod ip;
pub mod service;
pub mod trial;
pub mod yaml;
