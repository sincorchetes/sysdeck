//! The collection, `org.freedesktop.Secret.Collection`: the whole vault, as `main`, or `default`
//! by its alias. Searching and making items is here; what a program may do is `access`'s.

use std::{collections::HashMap, sync::Arc};

use sysdeck_core::keyring::prompt::Action;
use sysdeck_vault::Kind;
use zbus::{
    OwnedObjectPath, OwnedVariant as OwnedValue, interface, message::Header,
    object_server::ObjectServer,
};
use zeroize::Zeroizing;

use super::{
    Context, NONE,
    entries::{self, View},
    error::Failure,
    item_path, object,
    transfer::{Secret, receive},
};
use crate::{
    shared::unix_now,
    state::{Error, Fields},
};

const LABEL: &str = "org.freedesktop.Secret.Item.Label";
const ATTRIBUTES: &str = "org.freedesktop.Secret.Item.Attributes";

pub struct Collection {
    pub ctx: Arc<Context>,
}

/// The items that match, as objects. A program that is let in sees them; a keyring that stays
/// locked is a search that found nothing.
pub async fn search(
    ctx: &Arc<Context>,
    server: &ObjectServer,
    sender: &str,
    query: &HashMap<String, String>,
) -> Result<Vec<OwnedObjectPath>, Failure> {
    match ctx.allow(sender, Action::Read).await {
        Err(Failure::IsLocked(_)) => return Ok(Vec::new()),
        other => other?,
    }
    let details = match ctx.shared.with(|state, _| state.shared_entries()) {
        Ok(details) => details,
        Err(Error::Locked) => return Ok(Vec::new()),
        Err(other) => return Err(other.into()),
    };
    let mut found = Vec::new();
    for view in details
        .into_iter()
        .map(View::of)
        .filter(|v| v.matches(query))
    {
        found.push(ctx.present(server, &view.id).await);
    }
    Ok(found)
}

fn sender<'a>(header: &'a Header<'_>) -> &'a str {
    header.sender().map_or("", |sender| sender.as_str())
}

/// What a program says it wants the item to be, read from the properties it sent.
fn label_and_attributes(
    mut properties: HashMap<String, OwnedValue>,
) -> Result<(String, HashMap<String, String>), Failure> {
    let wrong = |what: &str| Failure::InvalidArgs(format!("not allowed: {what}"));
    let label = properties
        .remove(LABEL)
        .ok_or_else(|| wrong("no label"))
        .and_then(|value| String::try_from(value).map_err(|_| wrong("label")))?;
    let attributes = match properties.remove(ATTRIBUTES) {
        Some(value) => {
            HashMap::<String, String>::try_from(value).map_err(|_| wrong("attributes"))?
        }
        None => HashMap::new(),
    };
    Ok((label, attributes))
}

impl Collection {
    /// Makes the item, or puts the secret in the one that has these attributes if `replace`.
    fn keep(
        &self,
        label: String,
        attributes: &HashMap<String, String>,
        incoming: super::transfer::Incoming,
        replace: bool,
    ) -> Result<String, Failure> {
        let vault_attributes = entries::encode(attributes, &incoming.content_type)?;
        Ok(self.ctx.shared.with(|state, now| {
            let same = if replace {
                state
                    .shared_entries()?
                    .into_iter()
                    .map(View::of)
                    .find(|view| view.is_exactly(attributes))
            } else {
                None
            };
            let notes = match &same {
                Some(view) => state.notes(&view.id, now)?,
                None => Zeroizing::default(),
            };
            let fields = Fields {
                name: label,
                attributes: vault_attributes,
                secret: incoming.value,
                notes,
            };
            match same {
                Some(view) => state
                    .change(&view.id, fields, unix_now(), now)
                    .map(|()| view.id),
                None => state.add(Kind::Password, fields, unix_now(), now),
            }
        })?)
    }
}

#[interface(name = "org.freedesktop.Secret.Collection")]
impl Collection {
    /// The items that a program has asked for and that are still there, to a caller that may
    /// already read: none to any other (IMP-05).
    #[zbus(property)]
    async fn items(&self, #[zbus(header)] header: Option<Header<'_>>) -> Vec<OwnedObjectPath> {
        if !self.ctx.sees(header.as_ref()).await {
            return Vec::new();
        }
        let known: Vec<String> = self
            .ctx
            .known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .cloned()
            .collect();
        let there = self.ctx.shared.with(|state, _| {
            known
                .into_iter()
                .filter(|id| state.shared_entry(id).is_ok())
                .collect::<Vec<_>>()
        });
        there.iter().map(|id| object(&item_path(id))).collect()
    }

    #[zbus(property)]
    fn label(&self) -> String {
        "Sysdeck keyring".to_owned()
    }

    #[zbus(property)]
    fn locked(&self) -> bool {
        !self.ctx.is_open()
    }

    #[zbus(property)]
    fn created(&self) -> u64 {
        0
    }

    #[zbus(property)]
    fn modified(&self) -> u64 {
        0
    }

    /// There is one vault and one collection: it is not deleted from here.
    async fn delete(&self) -> Result<OwnedObjectPath, Failure> {
        Err(Failure::NotSupported(
            "the collection cannot be deleted".into(),
        ))
    }

    async fn search_items(
        &self,
        attributes: HashMap<String, String>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<Vec<OwnedObjectPath>, Failure> {
        search(&self.ctx, server, sender(&header), &attributes).await
    }

    async fn create_item(
        &self,
        properties: HashMap<String, OwnedValue>,
        secret: Secret,
        replace: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(OwnedObjectPath, OwnedObjectPath), Failure> {
        let sender = sender(&header);
        self.ctx.allow(sender, Action::Write).await?;
        let incoming = receive(secret)?;
        self.ctx.sessions.check(incoming.session.as_str(), sender)?;
        let (label, attributes) = label_and_attributes(properties)?;
        let id = self.keep(label, &attributes, incoming, replace)?;
        eprintln!("sysdeck-keyringd: {sender} keeps a secret");
        Ok((self.ctx.present(server, &id).await, object(NONE)))
    }
}
