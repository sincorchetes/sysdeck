//! Putting the key of the system backups in custody (`docs/design/backups.md`, "Custody of
//! secrets"). Run by root, once, at a terminal.
//!
//! **`setup`** makes the key (random bytes of the system, never typed, never shown), seals it with
//! `systemd-creds` **before anything depends on it** and opens the seal again to check it, makes the
//! repository with it, pins it, adds the recovery key as a second key, shows that **once** and asks
//! for two of its groups back. **`seal`** does the same for a repository that already exists with
//! its key in a file, and removes that file only at the very end, when the sealed copy has been
//! opened and has opened the repository and the recovery key has been confirmed.
//!
//! Both can be interrupted at any point and run again: what is done is not done twice, and the
//! recovery key, which is shown once, is made again if it was not confirmed (an interrupted run
//! leaves at most one more key that nobody knows, which opens nothing for anybody).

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

pub mod cli;
mod console;
mod error;
mod layout;
mod recovery;
mod seal;
mod setup;
mod status;

pub use console::Console;
pub use error::Error;
pub use layout::Layout;
pub use seal::migrate;
pub use setup::{Done, setup};
pub use status::{Confirmed, Status, status};
