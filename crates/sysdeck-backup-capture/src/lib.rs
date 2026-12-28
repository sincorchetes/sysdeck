//! The class that copies (`docs/design/backups.md`, "The capture class"). It is the only program
//! of the backups that reads files that somebody else wrote, so it is the one with the least say:
//! the request names a run and a volume and nothing else. The repository, its key, the volumes
//! that may be copied and the path each is recorded under come from files of root's; the mounted
//! snapshot is `<mount root>/<run>`, which must be a mount point, and only then is it read.
//!
//! The library lives in `sysdeck-backup-repo`, the only crate that names it. A copy that the
//! library finished while it lost a file is `Incomplete`, never a receipt.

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
mod copier;
mod exclude;
mod integrity;
mod lazy;
mod lister;
mod maintenance;
mod owner;
mod paths;
mod pin;
mod policy;
mod reach;
mod ready;
mod restorer;
mod restorer_lazy;

pub use copier::{RepoCopier, is_mount_point};
pub use exclude::{
    Applied, BUILT_IN, ExcludeError, Exclusions, load as load_exclusions, parse as parse_exclusions,
};
pub use integrity::{
    Bounds, MAX_FILE_BYTES, MAX_FILES, MAX_TOTAL_BYTES, Tested, restore_test, restore_test_within,
    unpredictable,
};
pub use lazy::Lazy;
pub use maintenance::{Outcome, Report, Step, run as maintain};
pub use owner::{Owner, give, of as owner_of};
pub use paths::{Paths, Unready, key, open_repository, repository_folder};
pub use pin::{
    ToolError, make_repository, make_repository_with, pin_repository, read_pin, write_pin,
};
pub use policy::{Policy, PolicyError, load as load_policy, parse as parse_policy};
pub use reach::{destination_failing, reach};
pub use ready::check_recovery;
pub use restorer::{People, RepoRestorer};
pub use restorer_lazy::LazyRestorer;
