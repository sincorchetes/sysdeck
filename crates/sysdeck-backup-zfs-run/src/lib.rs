//! The real command layer of the ZFS backups and the list of datasets that its snapshot class is
//! held to. It is what the two units with `/dev/zfs` run (`docs/design/backups.md`, "ZFS, B3b");
//! the model above it, `sysdeck-backup-zfs`, starts no process.

#![forbid(unsafe_code)]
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

mod allowed;
mod exec;
mod rooted;

pub use allowed::{Allowed, load_datasets};
pub use exec::{Deadlines, RealExec};
pub use rooted::Rooted;
