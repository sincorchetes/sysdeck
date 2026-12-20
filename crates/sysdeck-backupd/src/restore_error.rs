//! What the restore says when it does not end well: the name of the error says which (`org.sysdeck.Backups1.Error.*`,
//! one word of the closed list of the protocol) and the text says it again in a few words. Nothing from the
//! repository is ever in it.

use sysdeck_backup_wire::RestoreFailure;

/// What the caller gets as an error: the name says which, and the text says it again in a few words.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.sysdeck.Backups1.Error")]
pub enum RestoreError {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// What was asked is not something that this serves: not a person, not a request that fits.
    Refused(String),
    /// What the person saw is not what is there now.
    Changed(String),
    /// The snapshot or the path is not there.
    Missing(String),
    /// More entries or levels than a restore may have.
    Limit(String),
    /// There is no room for it.
    NoSpace(String),
    /// The repository is in use, or this person or the service has all the restores it may have.
    Busy(String),
    Failed(String),
    /// The class that restores could not be reached; why is in the journal.
    Unavailable(String),
}

impl RestoreError {
    pub fn word(&self) -> &'static str {
        match self {
            Self::ZBus(_) => "denied",
            Self::Refused(_) => "refused",
            Self::Changed(_) => "changed",
            Self::Missing(_) => "missing",
            Self::Limit(_) => "limit",
            Self::NoSpace(_) => "nospace",
            Self::Busy(_) => "busy",
            Self::Failed(_) => "failed",
            Self::Unavailable(_) => "unavailable",
        }
    }
}

impl From<RestoreFailure> for RestoreError {
    fn from(why: RestoreFailure) -> Self {
        match why {
            RestoreFailure::Refused => Self::Refused("the class refused it".into()),
            RestoreFailure::Changed => Self::Changed("it is not what was confirmed".into()),
            RestoreFailure::Missing => Self::Missing("it is not there".into()),
            RestoreFailure::Limit => Self::Limit("it has more than a restore may".into()),
            RestoreFailure::NoSpace => Self::NoSpace("there is no room for it".into()),
            RestoreFailure::Busy => Self::Busy("the repository is in use".into()),
            RestoreFailure::Failed => Self::Failed("it could not be done".into()),
        }
    }
}

pub(crate) fn unavailable() -> RestoreError {
    RestoreError::Unavailable("the class that restores is not available".into())
}
