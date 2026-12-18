//! `org.sysdeck.Keyring1.Unsaved`: what the user tried to save after another program wrote the
//! vault file, which was refused and is kept apart in memory (see `state/unsaved.rs`).
//!
//! It is for the export of the panel and nothing else: the methods of `org.sysdeck.Keyring1` and
//! of Secret Service never give it. The same owners may call it, and every call is noted.

use std::sync::Arc;

use zbus::{OwnedFd, interface, message::Header};

use super::{
    Failure,
    support::{Row, Service, give},
};
use crate::{owners::Owners, shared::Shared};

pub struct Unsaved(Service);

impl Unsaved {
    pub fn new(shared: Arc<Shared>, owners: Arc<dyn Owners>) -> Self {
        Self(Service::new(shared, owners))
    }
}

#[interface(name = "org.sysdeck.Keyring1.Unsaved")]
impl Unsaved {
    /// Whether a save was refused and its entries are kept apart.
    async fn pending(&self, #[zbus(header)] header: Header<'_>) -> Result<bool, Failure> {
        self.0.gate(&header).await?;
        Ok(self.0.shared.with(|state, _| state.has_unsaved()))
    }

    /// Id, kind, name and attributes of each entry of what was refused.
    async fn list(&self, #[zbus(header)] header: Header<'_>) -> Result<Vec<Row>, Failure> {
        self.0.enter(&header, "lists what was not saved").await?;
        let items = self.0.shared.with(|state, _| state.list_unsaved())?;
        Ok(items
            .into_iter()
            .map(|item| {
                let attributes = item.attributes.into_iter().collect();
                (item.id, item.kind.name().to_owned(), item.name, attributes)
            })
            .collect())
    }

    /// The secret of an entry of what was refused, in a pipe.
    async fn get_secret(
        &self,
        id: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OwnedFd, Failure> {
        self.0
            .enter(
                &header,
                &format!("reads the secret of {id:.32} (not saved)"),
            )
            .await?;
        let secret = self
            .0
            .shared
            .with(|state, now| state.secret_unsaved(id, now))?;
        give(&secret)
    }

    async fn get_notes(
        &self,
        id: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OwnedFd, Failure> {
        self.0
            .enter(&header, &format!("reads the notes of {id:.32} (not saved)"))
            .await?;
        let notes = self
            .0
            .shared
            .with(|state, now| state.notes_unsaved(id, now))?;
        give(&notes)
    }
}

#[cfg(test)]
mod tests;
