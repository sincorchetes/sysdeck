//! One item, `org.freedesktop.Secret.Item`: an entry of the vault. What it says of itself (label,
//! attributes) is read now from the vault; the secret goes only to a program that was let in.

use std::{collections::HashMap, sync::Arc};

use sysdeck_core::keyring::prompt::Action;
use zbus::{OwnedObjectPath, interface, message::Header, object_server::ObjectServer};

use super::{
    Context, NONE,
    entries::{self, View},
    error::Failure,
    object,
    transfer::{Secret, receive},
};
use crate::{
    shared::unix_now,
    state::{Error, Fields},
};

pub struct Item {
    ctx: Arc<Context>,
    id: String,
}

impl Item {
    pub fn new(ctx: Arc<Context>, id: &str) -> Self {
        Self {
            ctx,
            id: id.to_owned(),
        }
    }

    /// What the item is now, or nothing if it is gone or the keyring is locked.
    fn view(&self) -> Option<View> {
        let detail = self
            .ctx
            .shared
            .with(|state, _| state.shared_entry(&self.id))
            .ok()?;
        Some(View::of(detail))
    }

    /// What the item is now, for a caller that may already read; nothing for any other (IMP-05).
    async fn seen(&self, header: Option<Header<'_>>) -> Option<View> {
        if !self.ctx.sees(header.as_ref()).await {
            return None;
        }
        self.view()
    }
}

fn sender<'a>(header: &'a Header<'_>) -> &'a str {
    header.sender().map_or("", |sender| sender.as_str())
}

#[interface(name = "org.freedesktop.Secret.Item")]
impl Item {
    #[zbus(property)]
    fn locked(&self) -> bool {
        !self.ctx.is_open()
    }

    #[zbus(property)]
    async fn attributes(
        &self,
        #[zbus(header)] header: Option<Header<'_>>,
    ) -> HashMap<String, String> {
        self.seen(header)
            .await
            .map(|view| view.attributes.into_iter().collect())
            .unwrap_or_default()
    }

    #[zbus(property)]
    async fn label(&self, #[zbus(header)] header: Option<Header<'_>>) -> String {
        self.seen(header)
            .await
            .map(|view| view.label)
            .unwrap_or_default()
    }

    #[zbus(property, name = "Type")]
    async fn schema(&self, #[zbus(header)] header: Option<Header<'_>>) -> String {
        self.seen(header)
            .await
            .map(|view| view.schema())
            .unwrap_or_default()
    }

    #[zbus(property)]
    async fn created(&self, #[zbus(header)] header: Option<Header<'_>>) -> u64 {
        self.seen(header).await.map_or(0, |view| view.created)
    }

    #[zbus(property)]
    async fn modified(&self, #[zbus(header)] header: Option<Header<'_>>) -> u64 {
        self.seen(header).await.map_or(0, |view| view.modified)
    }

    async fn delete(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<OwnedObjectPath, Failure> {
        self.ctx.allow(sender(&header), Action::Write).await?;
        self.ctx.shared.with(|state, now| {
            state.shared_entry(&self.id)?;
            state.delete(&self.id, now)
        })?;
        self.ctx.forget(server, &self.id).await;
        eprintln!("sysdeck-keyringd: {} deletes an item", sender(&header));
        Ok(object(NONE))
    }

    async fn get_secret(
        &self,
        session: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Secret, Failure> {
        let sender = sender(&header);
        self.ctx.allow(sender, Action::Read).await?;
        let secret = self.ctx.secret_for(sender, &session, &self.id)?;
        eprintln!("sysdeck-keyringd: {sender} reads a secret");
        Ok(secret)
    }

    async fn set_secret(
        &self,
        secret: Secret,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        let sender = sender(&header);
        self.ctx.allow(sender, Action::Write).await?;
        let incoming = receive(secret)?;
        self.ctx.sessions.check(incoming.session.as_str(), sender)?;
        self.ctx.shared.with(|state, now| {
            let held = state.shared_entry(&self.id)?;
            let mut attributes = held.item.attributes;
            entries::set_content_type(&mut attributes, &incoming.content_type)
                .map_err(|_| Error::Invalid(sysdeck_vault::entry::Invalid::Attributes))?;
            let fields = Fields {
                name: held.item.name,
                attributes,
                secret: incoming.value,
                notes: state.notes(&self.id, now)?,
            };
            state.change(&self.id, fields, unix_now(), now)
        })?;
        eprintln!("sysdeck-keyringd: {sender} changes a secret");
        Ok(())
    }
}
