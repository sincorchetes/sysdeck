//! Giving a service of sysdeck the files of the system that it writes, when root says so and not
//! when the package is installed (`docs/design/security-audit.md`, M13; `docs/design/packaging.md`).
//!
//! The package installs one file of tmpfiles rules for each service that writes files of the
//! system (`/usr/share/sysdeck/grants/<name>.conf`), in a folder that `systemd-tmpfiles` does not
//! read. The names are a closed list ([`Grant`]); the tool never takes a path.
//!
//! **`enable`** writes down the owner, the group and the mode of every path that the rules give
//! away and that is not given yet (`/var/lib/sysdeck/grants/<name>.before`), copies the rules to
//! `/etc/tmpfiles.d/sysdeck-<name>.conf`, so that they are applied again at every boot, and has
//! `systemd-tmpfiles --create` apply that one file. **`disable`** removes the file and puts every
//! path back as it was written down; a path that was not written down and is held by the group of
//! the grant (a file the service made since, or a grant that an older package applied at install)
//! goes back to root's group and loses the group's right to write. Both can be run again.
//!
//! The grants of devices (`powerd`, `fand`, `gpud`) have no rules of their own: udev gives their
//! files of `/sys` as the devices appear, through scripts that give them only while the copy in
//! `/etc/tmpfiles.d` is there and take them back otherwise, and the tool has `udevadm trigger`
//! run those rules again once it has given or taken one away.
//!
//! Nothing is reached through a symbolic link (`openat2` with `RESOLVE_NO_SYMLINKS`), and what is
//! changed is the file that was opened and looked at, by its descriptor, never a path after a
//! check.

#![forbid(unsafe_code)]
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
mod disable;
mod enable;
mod error;
mod files;
mod groups;
mod layout;
mod load;
mod name;
mod paths;
mod record;
pub mod rules;
mod run;
mod state;
mod tmpfiles;
mod udev;

pub use disable::{Disabled, disable};
pub use enable::{Enabled, enable};
pub use error::Error;
pub use layout::Layout;
pub use name::Grant;
pub use record::{Before, MOST_PATHS, Record};
pub use run::{FAILED, run};
pub use state::{State, state};
pub use tmpfiles::{SystemdTmpfiles, Tmpfiles};
pub use udev::{Udev, Udevadm};
