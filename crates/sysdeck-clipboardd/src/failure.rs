//! What the service answers when it cannot do what it was asked, by the name of the error.

use zbus::DBusError;

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.sysdeck.Clipboard1.Error")]
pub enum Failure {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// The program that asked is not one of sysdeck's, or could not be told.
    NotOwner(String),
    /// There is no such entry.
    Missing(String),
    /// The entry could not be put on the clipboard.
    Failed(String),
}
