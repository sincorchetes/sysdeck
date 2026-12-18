//! `org.sysdeck.Clipboard1` on the session bus. **Every method is for owners only** (the menu of
//! the bar, the search box and the panel): the history is read where the user acts, by nobody
//! else. What is told of an entry is its id and its label, and the content only goes back to the
//! clipboard, never over the bus.

use std::sync::{Arc, PoisonError};

use zbus::{interface, message::Header};

use crate::{failure::Failure, put::Put, watch::Shared};
use sysdeck_owners::{Owners, reason};

pub const NAME: &str = "org.sysdeck.Clipboard1";
pub const PATH: &str = "/org/sysdeck/Clipboard1";

/// The most entries `List` gives, whatever is asked.
pub const MOST_LISTED: u32 = 100;

pub struct Service {
    history: Shared,
    owners: Arc<dyn Owners>,
    put: Arc<dyn Put>,
}

impl Service {
    pub fn new(history: Shared, owners: Arc<dyn Owners>, put: Arc<dyn Put>) -> Self {
        Self {
            history,
            owners,
            put,
        }
    }

    /// Lets the call through if its sender is an owner, and notes who did what. Never a content.
    async fn enter(&self, header: &Header<'_>, what: &str) -> Result<(), Failure> {
        let Some(sender) = header.sender() else {
            return Err(Failure::NotOwner("the call has no sender".into()));
        };
        self.owners.check(sender.as_str()).await.map_err(|denied| {
            let why = reason(&denied);
            eprintln!("sysdeck-clipboardd: {sender} is refused: {why}");
            Failure::NotOwner(why)
        })?;
        eprintln!("sysdeck-clipboardd: {sender} {what}");
        Ok(())
    }

    fn history(&self) -> std::sync::MutexGuard<'_, crate::history::History> {
        self.history.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Id, label and whether it is an image.
type Row = (u64, String, bool);

#[interface(name = "org.sysdeck.Clipboard1")]
impl Service {
    /// The newest `most` entries (at most [`MOST_LISTED`]), newest first.
    async fn list(
        &self,
        most: u32,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Vec<Row>, Failure> {
        self.enter(&header, "lists the history").await?;
        let rows = self.history().list(most.min(MOST_LISTED) as usize);
        Ok(rows
            .into_iter()
            .map(|row| (row.id, row.label, row.image))
            .collect())
    }

    /// Puts the entry back on the clipboard.
    async fn select(&self, id: u64, #[zbus(header)] header: Header<'_>) -> Result<(), Failure> {
        self.enter(&header, "puts an entry back").await?;
        let content = self
            .history()
            .get(id)
            .cloned()
            .ok_or_else(|| Failure::Missing("there is no such entry".into()))?;
        self.put.put(&content).map_err(Failure::Failed)
    }

    async fn delete(&self, id: u64, #[zbus(header)] header: Header<'_>) -> Result<(), Failure> {
        self.enter(&header, "deletes an entry").await?;
        if self.history().delete(id) {
            Ok(())
        } else {
            Err(Failure::Missing("there is no such entry".into()))
        }
    }

    async fn clear(&self, #[zbus(header)] header: Header<'_>) -> Result<(), Failure> {
        self.enter(&header, "clears the history").await?;
        self.history().clear();
        Ok(())
    }

    /// Stops keeping what is copied (or starts again); what is kept stays.
    async fn set_paused(
        &self,
        paused: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        self.enter(&header, "pauses or resumes").await?;
        self.history().set_paused(paused);
        Ok(())
    }

    async fn paused(&self, #[zbus(header)] header: Header<'_>) -> Result<bool, Failure> {
        self.enter(&header, "asks whether it is paused").await?;
        Ok(self.history().is_paused())
    }
}

#[cfg(test)]
mod tests;
