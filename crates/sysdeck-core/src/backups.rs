//! The contract of the system backups (`docs/design/backups.md`): the bus name, the object, the
//! user of the service and the polkit actions it asks. The ids must match `data/polkit`; the tests
//! of `sysdeck-backupd` keep them, the units and the packaging in step.

/// The service that starts runs of the system backups and says how they stand. No privilege of
/// its own: a run is a program that systemd starts on a socket, and what needs a capability is
/// done by two classes behind two more.
pub const BACKUPS_NAME: &str = "org.sysdeck.Backups1";
pub const BACKUPS_PATH: &str = "/org/sysdeck/Backups1";
pub const BACKUPS_USER: &str = "sysdeck-backup";

/// How the backups stand as a whole, with no name in it: see `summary`.
pub mod summary;

/// Reading which volumes may be backed up and how the runs stand.
pub const ACTION_BACKUPS_READ: &str = "org.sysdeck.backups.read";
/// Starting a run, or cleaning up what one left.
pub const ACTION_BACKUPS_RUN: &str = "org.sysdeck.backups.run";

/// The interface of the restore, beside the one of the runs on the same object: what is on the
/// system backups is listed and put back by it, for the person who asks.
pub const BACKUPS_RESTORE_INTERFACE: &str = "org.sysdeck.Backups1.Restore";
/// Where the restores are delivered, as `<root>/<uid>/<run>`. The person cannot list the folder of
/// their uid, so the reply of a restore says which one is theirs.
pub const BACKUPS_RESTORE_ROOT: &str = "/var/lib/sysdeck-backup-restore";
/// The names of the errors of the restore, which a client reads and does not parse: each is one word
/// of the closed list of the protocol (`Refused`, `Changed`, `Missing`, `Limit`, `NoSpace`, `Busy`,
/// `Failed`), and `Unavailable` for a class that could not be reached, whatever the cause (it is in
/// the journal).
pub const BACKUPS_ERROR_PREFIX: &str = "org.sysdeck.Backups1.Error";
/// Putting what a snapshot holds into a folder of the person who asks, which reveals what was
/// backed up: an administrator confirms who they are, every time the confirmation has not been kept.
pub const ACTION_BACKUPS_RESTORE: &str = "org.sysdeck.backups.restore";
