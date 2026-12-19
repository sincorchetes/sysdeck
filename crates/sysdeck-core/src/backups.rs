//! The contract of the system backups (`docs/design/backups.md`): the bus name, the object, the
//! user of the service and the polkit actions it asks. The ids must match `data/polkit`; the tests
//! of `sysdeck-backupd` keep them, the units and the packaging in step.

/// The service that starts runs of the system backups and says how they stand. No privilege of
/// its own: a run is a program that systemd starts on a socket, and what needs a capability is
/// done by two classes behind two more.
pub const BACKUPS_NAME: &str = "org.sysdeck.Backups1";
pub const BACKUPS_PATH: &str = "/org/sysdeck/Backups1";
pub const BACKUPS_USER: &str = "sysdeck-backup";

/// Reading which volumes may be backed up and how the runs stand.
pub const ACTION_BACKUPS_READ: &str = "org.sysdeck.backups.read";
/// Starting a run, or cleaning up what one left.
pub const ACTION_BACKUPS_RUN: &str = "org.sysdeck.backups.run";
