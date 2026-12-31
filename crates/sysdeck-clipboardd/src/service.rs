//! `org.sysdeck.Clipboard1`. **Every method is for owners only** (the menu of the bar, the search
//! box and the panel), who come in at the door of the service (`door`); on the session bus every
//! call is refused. The history is read where the user acts, by nobody else. What is told of an
//! entry is its id and its label, and the content only goes back to the clipboard, never over the
//! bus.

use std::sync::{Arc, PoisonError};

use tokio::sync::Notify;

use zbus::{Connection, interface, message::Header, object_server::SignalEmitter};

use crate::{
    failure::Failure,
    put::Put,
    settings::{Defaults, Settings, limits_of},
    watch::Shared,
};
pub use sysdeck_core::clipboard::{NAME, PATH};
use sysdeck_owners::{Owners, door::caller, reason};

/// The most entries `List` gives, whatever is asked.
pub const MOST_LISTED: u32 = 100;

pub struct Service {
    history: Shared,
    owners: Arc<dyn Owners>,
    put: Arc<dyn Put>,
    settings: Arc<dyn Settings>,
    /// Told when the history is turned off, so the service ends.
    quit: Arc<Notify>,
    /// Where `Changed` is said; `None` is the connection of the call.
    heard_on: Option<Connection>,
}

impl Service {
    pub fn new(history: Shared, owners: Arc<dyn Owners>, put: Arc<dyn Put>) -> Self {
        Self {
            history,
            owners,
            put,
            settings: Arc::new(Defaults),
            quit: Arc::new(Notify::new()),
            heard_on: None,
        }
    }

    /// Where `Reload` reads the choices from, and whom it tells when the history is turned off.
    pub fn with_settings(mut self, settings: Arc<dyn Settings>, quit: Arc<Notify>) -> Self {
        self.settings = settings;
        self.quit = quit;
        self
    }

    /// Says `Changed` on `bus`, whatever connection the call came on: the service that the door
    /// serves, whose connections are each one owner's, while the bar listens on the bus.
    pub fn heard_on(mut self, bus: Connection) -> Self {
        self.heard_on = Some(bus);
        self
    }

    /// Tells whoever listens that the history changed: on the bus it was told to, or on the
    /// connection of the call.
    async fn tell_changed(&self, emitter: &SignalEmitter<'_>) {
        let told = match &self.heard_on {
            Some(bus) => {
                bus.emit_signal(None::<&str>, PATH, NAME, "Changed", &())
                    .await
            }
            None => Self::changed(emitter).await,
        };
        if let Err(error) = told {
            eprintln!("sysdeck-clipboardd: Changed was not told: {error}");
        }
    }

    /// Lets the call through if it came from an owner, and notes who did what. Never a content.
    async fn enter(&self, header: &Header<'_>, what: &str) -> Result<(), Failure> {
        let sender = caller(header);
        self.owners.check(sender).await.map_err(|denied| {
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

    async fn delete(
        &self,
        id: u64,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), Failure> {
        self.enter(&header, "deletes an entry").await?;
        if !self.history().delete(id) {
            return Err(Failure::Missing("there is no such entry".into()));
        }
        self.tell_changed(&emitter).await;
        Ok(())
    }

    async fn clear(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), Failure> {
        self.enter(&header, "clears the history").await?;
        self.history().clear();
        self.tell_changed(&emitter).await;
        Ok(())
    }

    /// Stops keeping what is copied (or starts again); what is kept stays.
    async fn set_paused(
        &self,
        paused: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), Failure> {
        self.enter(&header, "pauses or resumes").await?;
        self.history().set_paused(paused);
        self.tell_changed(&emitter).await;
        Ok(())
    }

    async fn paused(&self, #[zbus(header)] header: Header<'_>) -> Result<bool, Failure> {
        self.enter(&header, "asks whether it is paused").await?;
        Ok(self.history().is_paused())
    }

    /// Reads the settings again (the user changed them) and applies them: the limits, whether
    /// images are kept, and whether it is paused (this overrides what the menu paused). Turned
    /// off, the history is cleared and the service ends.
    async fn reload(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), Failure> {
        self.enter(&header, "reloads the settings").await?;
        let chosen = self.settings.current();
        {
            let mut history = self.history();
            if chosen.enabled() {
                history.set_limits(limits_of(&chosen));
                history.set_paused(chosen.paused());
            } else {
                history.clear();
            }
        }
        if chosen.enabled() {
            self.tell_changed(&emitter).await;
        } else {
            self.quit.notify_one();
        }
        Ok(())
    }

    /// The history was cleared, an entry was deleted, or it was paused or resumed. A new copy is
    /// not told.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod reload_tests;

#[cfg(test)]
mod door_tests;
