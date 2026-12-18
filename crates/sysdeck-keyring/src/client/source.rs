//! Where the export takes the entries from: the keyring as the service serves it, or, after a
//! save was refused because the file changed, what was refused. The second is the only reason
//! the service keeps it, and only the export asks for it.

use sysdeck_core::keyring::{KeyringProxy, Row, UnsavedProxy};
use zbus::{Connection, OwnedFd};

pub(super) enum Source<'a> {
    Served(&'a KeyringProxy<'a>),
    Unsaved(UnsavedProxy<'a>),
}

impl<'a> Source<'a> {
    /// What was refused if the service has it, what it serves if not. A service that does not
    /// know the question (an older one) has nothing refused.
    pub(super) async fn of(
        connection: &'a Connection,
        served: &'a KeyringProxy<'a>,
    ) -> zbus::Result<Self> {
        let unsaved = UnsavedProxy::new(connection).await?;
        Ok(match unsaved.pending().await {
            Ok(true) => Self::Unsaved(unsaved),
            _ => Self::Served(served),
        })
    }

    pub(super) async fn list(&self) -> zbus::Result<Vec<Row>> {
        match self {
            Self::Served(keyring) => keyring.list().await,
            Self::Unsaved(unsaved) => unsaved.list().await,
        }
    }

    pub(super) async fn secret(&self, id: &str) -> zbus::Result<OwnedFd> {
        match self {
            Self::Served(keyring) => keyring.get_secret(id).await,
            Self::Unsaved(unsaved) => unsaved.get_secret(id).await,
        }
    }

    pub(super) async fn notes(&self, id: &str) -> zbus::Result<OwnedFd> {
        match self {
            Self::Served(keyring) => keyring.get_notes(id).await,
            Self::Unsaved(unsaved) => unsaved.get_notes(id).await,
        }
    }
}
