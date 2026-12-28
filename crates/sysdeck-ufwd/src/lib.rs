//! Managing ufw's rules, in two programs. `sysdeck-ufwd` is on D-Bus, holds no privilege and
//! decides who may ask; `sysdeck-ufw-run` runs ufw as root and cannot reach D-Bus or systemd.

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

pub mod runner;
pub mod service;
pub mod worker;
