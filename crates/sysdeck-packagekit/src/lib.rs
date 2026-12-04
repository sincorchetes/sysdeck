//! A client of PackageKit, shared by the Updates and Packages panels.
//!
//! PackageKit is the package manager's own D-Bus service (`org.freedesktop.PackageKit`, system
//! bus). It asks polkit itself, so there is no service of ours in between; this crate only speaks
//! its protocol: it makes a transaction, listens to its signals, reads what comes and bounds it.
//! It holds no screen and no panel logic.

mod byhand;
mod client;
mod collected;
mod error;
mod model;
mod plan;
mod repo;
mod transaction;

pub use byhand::{
    EDIT_REPOS_COMMAND, UPGRADE_COMMAND, file_command, install_command, is_optimized,
};
pub use client::{Change, LastOffline, Offline, PackageKit, Search, wants_untrusted};
pub use collected::Collected;
pub use error::Error;
pub use model::{
    Daemon, Details, Exit, Info, Package, PackageId, Progress, Restart, Status, UpdateDetail, clean,
};
pub use plan::{Finished, Plan};
pub use repo::{MAX_REPO_ID, MAX_REPOS, Repo};
pub use transaction::{Event, Limits, Options};
