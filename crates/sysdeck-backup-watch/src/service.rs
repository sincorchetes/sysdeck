//! `org.sysdeck.BackupWatch1` on the session bus. **Every method is for owners only** (the panel and
//! the bar). What it says is the summary that the service of the system gave, which has no name in
//! it, and whether that service answered the last time it was asked.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sysdeck_core::backup_watch::Status;
pub use sysdeck_core::backup_watch::{NAME, PATH};
use sysdeck_core::backups::summary::Summary;
use sysdeck_owners::{Owners, reason};
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::{Connection, DBusError, interface, message::Header, object_server::SignalEmitter};

/// What is known of the backups: the last summary there was, and whether it is a current one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Published {
    pub reachable: bool,
    pub summary: Summary,
}

pub type Shared = Arc<Mutex<Published>>;

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.sysdeck.BackupWatch1.Error")]
pub enum Failure {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// The program that asked is not one of sysdeck's, or could not be told.
    NotOwner(String),
}

pub struct Service {
    published: Shared,
    owners: Arc<dyn Owners>,
}

impl Service {
    pub fn new(published: Shared, owners: Arc<dyn Owners>) -> Self {
        Self { published, owners }
    }

    /// Lets the call through if its sender is an owner.
    async fn enter(&self, header: &Header<'_>) -> Result<(), Failure> {
        let Some(sender) = header.sender() else {
            return Err(Failure::NotOwner("the call has no sender".into()));
        };
        self.owners.check(sender.as_str()).await.map_err(|denied| {
            let why = reason(&denied);
            eprintln!("sysdeck-backup-watch: {sender} is refused: {why}");
            Failure::NotOwner(why)
        })
    }

    fn published(&self) -> MutexGuard<'_, Published> {
        self.published
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[interface(name = "org.sysdeck.BackupWatch1")]
impl Service {
    /// Whether the service of the system answered the last time, and the summary.
    async fn status(&self, #[zbus(header)] header: Header<'_>) -> Result<Status, Failure> {
        self.enter(&header).await?;
        let published = *self.published();
        Ok((published.reachable, published.summary.to_wire()))
    }

    /// The summary changed, or the service of the system came or went. It carries nothing: whoever
    /// listens asks `Status`.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Tells the bus that something changed, for as long as the changes come.
pub async fn announce(connection: Connection, mut changes: UnboundedReceiver<()>) {
    let Ok(emitter) = SignalEmitter::new(&connection, PATH) else {
        return;
    };
    while changes.recv().await.is_some() {
        let _ = Service::changed(&emitter).await;
    }
}
