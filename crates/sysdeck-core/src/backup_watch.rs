//! The contract of the service of the session that follows the system backups for the programs of
//! the user (`sysdeck-backup-watch`, `org.sysdeck.BackupWatch1` on the session bus): its names and
//! what it says, which is the summary of `org.sysdeck.Backups1` and nothing more, so **no name, no
//! path and no text** (`backups::summary`). Every method is for the programs of sysdeck (told by the
//! bus and `/proc`, `sysdeck-owners`); any other program is answered `NotOwner`. See
//! `docs/design/backups.md`, "State and alarms".

pub const NAME: &str = "org.sysdeck.BackupWatch1";
pub const PATH: &str = "/org/sysdeck/BackupWatch1";

/// What `Status` says: whether the service of the system answered the last time it was asked (when it
/// did not, the summary is the last one it did answer, and a program shows it as not known), and the
/// summary.
pub type Status = (bool, crate::backups::summary::Wire);

/// The service of the session, as the bar and the panel ask it.
#[zbus::proxy(
    interface = "org.sysdeck.BackupWatch1",
    default_service = "org.sysdeck.BackupWatch1",
    default_path = "/org/sysdeck/BackupWatch1"
)]
pub trait BackupWatch {
    /// Whether the service of the system answered the last time, and the summary.
    fn status(&self) -> zbus::Result<Status>;

    /// The summary changed, or the service of the system came or went. It carries nothing.
    #[zbus(signal)]
    fn changed(&self) -> zbus::Result<()>;
}
