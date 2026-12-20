//! The `Repository` trait of the Backups module (`docs/design/backups.md`, step 3).
//!
//! The panel and the services are written against [`Repository`]; the implementation on
//! `rustic_core` is the only code that names that library. Everything that comes from a
//! repository is untrusted: the types here are built only by checks that bound sizes and
//! counts before anything is allocated, and a failure is a [`RepoError`] of a closed list with
//! no free text, never a panic. The password is a [`Password`] that wipes itself and prints
//! `<hidden>`. There is no restore here (see the trait).
//!
//! [`FakeRepository`] is the in-memory implementation for other crates' tests; [`contract`] is
//! the suite that the fake and every real implementation pass.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

// Test support that implementations run against themselves: it may panic, like any test.
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod contract;
mod error;
mod fake;
mod id;
mod incomplete;
mod info;
pub mod limits;
mod password;
mod path;
mod repository;
mod retention;
#[cfg(feature = "rustic")]
mod rustic;
mod spec;
mod text;

pub use error::RepoError;
pub use fake::{FakeRepository, Record};
pub use id::{NodeId, RepoId, SnapshotId};
pub use incomplete::{Pruned, Settled};
pub use info::{
    CheckReport, CheckScope, EntryKind, Listing, NodeInfo, NodeListing, SnapshotInfo, TreeEntry,
};
pub use password::Password;
pub use path::{RepoPath, SourceRoot, TreePath};
pub use repository::Repository;
pub use retention::{
    Forgotten, KeepPolicy, Planned, PruneSummary, RepoPin, Retention, RetentionPlan, Skip,
};
#[cfg(feature = "rustic")]
pub use rustic::RusticRepository;
pub use spec::{BackupSpec, Pattern};
pub use text::sanitize;
