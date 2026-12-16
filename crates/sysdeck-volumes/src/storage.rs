//! What a tab asks of the system, as a trait, so that the tab is tried against a fake and the
//! real one is tried against a fake UDisks2.

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

pub use crate::udisks::Trouble;

pub trait Storage: Send + Sync {
    /// What a reading of the system is.
    type Snapshot: Send + 'static;
    /// What the tab can ask to be done.
    type Action: Send + 'static;

    fn read(&self) -> BoxFuture<'_, Result<Self::Snapshot, Trouble>>;
    fn act(&self, action: Self::Action) -> BoxFuture<'_, Result<(), Trouble>>;
    /// Says on `events` whenever something of UDisks2 changes, for as long as it is open.
    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>>;
    /// Whether something is going on that shows progress, so that it is read sooner.
    fn working(&self, _snapshot: &Self::Snapshot) -> bool {
        false
    }
}
