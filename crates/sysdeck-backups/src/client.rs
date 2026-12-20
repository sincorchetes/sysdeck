//! What the panel asks of the backups, as a trait: the real one is the bus (`dbus`), and the tests
//! have a fake. Every call is made as the person, with the right to ask them for a password.

use futures_util::future::BoxFuture;

use crate::model::{Delivered, Entry, Failure, Listing, Pin, Snapshot};

pub type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub trait BackupsClient: Send + Sync {
    fn snapshots(&self) -> Answer<'_, Listing<Snapshot>>;
    fn tree(&self, snapshot: &str, path: &str) -> Answer<'_, Listing<Entry>>;
    fn restore(&self, pin: &Pin) -> Answer<'_, Delivered>;
}
