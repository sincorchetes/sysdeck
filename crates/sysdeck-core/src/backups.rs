//! The contract of the system backups (`docs/design/backups.md`): the bus name, the object, the
//! users and the group of the units and the polkit actions the service asks. The ids must match `data/polkit`; the tests
//! of `sysdeck-backupd` keep them, the units and the packaging in step.

/// The service that starts runs of the system backups and says how they stand. No privilege of
/// its own: a run is a program that systemd starts on a socket, and what needs a capability is
/// done by two classes behind two more.
pub const BACKUPS_NAME: &str = "org.sysdeck.Backups1";
pub const BACKUPS_PATH: &str = "/org/sysdeck/Backups1";
/// The user of the service on the bus, and of nothing else: it is in the group of the user of the
/// runs, so it asks on their socket and reads what they keep, and reaches no class that holds a
/// capability but the one that restores.
pub const BACKUPS_USER: &str = "sysdeck-backupd";
/// The user of the driver of a run and of the calendar, whose group has the socket of the runs.
pub const BACKUPS_RUNS_USER: &str = "sysdeck-backup";
/// The group of the sockets of the classes that the runs ask: only the user of the runs is in it.
pub const BACKUPS_CLASS_GROUP: &str = "sysdeck-backup-class";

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
