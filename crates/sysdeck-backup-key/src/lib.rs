//! The custody of the key of the system backups (`docs/design/backups.md`, "Custody of secrets").
//!
//! The key is never typed and never a file in the clear: it is made from random bytes of the
//! system, handed to `systemd-creds` through its standard input to be **sealed** (to the TPM2 of
//! the machine, or, with no TPM, to the key of the host), and the unit gets it back as a
//! credential. A sealed key is lost with the machine, so a **recovery key** is made too: 40
//! characters of base32 in 8 groups, shown once, and the system is not to be enabled until the
//! person has typed two of its groups back.
//!
//! This crate is the pieces and what they refuse; the tool that root runs and the units that
//! ask for the confirmation come with the next PRs. It holds no privilege, makes no D-Bus call
//! and has no `unsafe`; the only program it runs is `systemd-creds`, by its absolute path, with
//! fixed arguments and no shell.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod confirmation;
mod creds;
mod error;
mod fake;
mod mode;
mod random;
mod recovery;
mod sealer;
mod secret;

pub use confirmation::Confirmation;
pub use creds::SystemdCreds;
pub use error::{KeyError, SealError};
pub use fake::{FakeRandom, FakeSealer};
pub use mode::{CredName, Mode, Pcrs, Sealing};
pub use random::{RandomSource, Urandom, system_key};
pub use recovery::{Challenge, GROUPS, RecoveryKey};
pub use sealer::Sealer;
pub use secret::Secret;
