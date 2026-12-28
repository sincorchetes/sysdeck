//! sysdeckd: the sysdeck system service (management, information, debugging).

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

mod backend;
pub mod decode;
pub mod netlink;
pub mod process_service;
pub mod processes;
mod reader;
pub mod service;
pub mod source;
