//! What the service answers when it cannot do what it was asked, by the name of the error.

use zbus::DBusError;

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.sysdeck.Printing1.Error")]
pub enum Failure {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// The program that asked is not one of sysdeck's, or could not be told.
    NotOwner(String),
    /// There is no such job any more.
    Missing(String),
    /// The job is not the one the user saw: another uuid, printer or owner, or a state the action
    /// does not fit. Nothing was done.
    Changed(String),
    /// CUPS refused, or does not answer.
    Failed(String),
}
