//! The service object, `org.freedesktop.Secret.Service`, at `/org/freedesktop/secrets`.

use std::{collections::HashMap, sync::Arc};

use sysdeck_core::keyring::prompt::Action;
use zbus::{
    Connection, OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value, interface,
    message::Header, object_server::ObjectServer,
};

use super::{
    ALIAS_PATH, COLLECTION_PATH, Context, NONE, collection::search, error::Failure, item_id,
    object, prompt::ask_to_unlock, session::Session, transfer::Secret,
};

/// The only way of carrying a secret that is built.
pub const PLAIN: &str = "plain";
/// What it is told when a client asks for the one that is not.
pub const DIFFIE_HELLMAN: &str = "dh-ietf1024-sha256-aes128-cbc-pkcs7";
/// Most items of one `GetSecrets`.
pub const MOST_ITEMS: usize = 4096;

pub struct Service {
    pub ctx: Arc<Context>,
}

fn sender<'a>(header: &'a Header<'_>) -> &'a str {
    header.sender().map_or("", |sender| sender.as_str())
}

/// Of the objects a client names, those that are ours (the collection and its items).
fn ours(objects: Vec<OwnedObjectPath>) -> Vec<OwnedObjectPath> {
    objects
        .into_iter()
        .filter(|path| {
            [COLLECTION_PATH, ALIAS_PATH].contains(&path.as_str())
                || item_id(path.as_str()).is_some()
        })
        .collect()
}

#[interface(name = "org.freedesktop.Secret.Service")]
impl Service {
    #[zbus(property)]
    fn collections(&self) -> Vec<OwnedObjectPath> {
        vec![object(COLLECTION_PATH)]
    }

    /// Opens a session. Only `plain` is built: a client that asks for the other one is told it
    /// is not supported, which is what libsecret answers by asking for `plain`.
    async fn open_session(
        &self,
        algorithm: &str,
        input: Value<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(OwnedValue, OwnedObjectPath), Failure> {
        if algorithm == DIFFIE_HELLMAN {
            return Err(Failure::NotSupported(
                "only the plain session is built".into(),
            ));
        }
        if algorithm != PLAIN {
            return Err(Failure::NotSupported("no such algorithm".into()));
        }
        drop(input);
        let owner = sender(&header);
        // A program that cannot be told gets nothing of the keyring, a session neither: and one
        // that can is held to its own share of the sessions (finding A-36).
        let program = self
            .ctx
            .access
            .program_of(owner)
            .await
            .ok_or_else(|| Failure::Failed("the program cannot be told".into()))?;
        let path = self
            .ctx
            .sessions
            .open(owner, &program)
            .ok_or_else(|| Failure::Failed("too many sessions".into()))?;
        let session = Session {
            ctx: self.ctx.clone(),
            path: path.clone(),
        };
        server
            .at(path.as_str(), session)
            .await
            .map_err(|_| Failure::Failed("the session could not be made".into()))?;
        let output = OwnedValue::try_from(Value::from(""))
            .map_err(|_| Failure::Failed("the session could not be made".into()))?;
        Ok((output, object(&path)))
    }

    /// There is one vault, and one collection.
    async fn create_collection(
        &self,
        _properties: HashMap<String, OwnedValue>,
        _alias: &str,
    ) -> Result<(OwnedObjectPath, OwnedObjectPath), Failure> {
        Err(Failure::NotSupported("there is one collection".into()))
    }

    /// The items that have these attributes. There are no locked items in the answer: a locked
    /// keyring is opened by asking, and if it is not opened nothing is found.
    async fn search_items(
        &self,
        attributes: HashMap<String, String>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>), Failure> {
        let found = search(&self.ctx, server, sender(&header), &attributes).await?;
        Ok((found, Vec::new()))
    }

    async fn unlock(
        &self,
        objects: Vec<OwnedObjectPath>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(Vec<OwnedObjectPath>, OwnedObjectPath), Failure> {
        let objects = ours(objects);
        if self.ctx.is_open() {
            return Ok((objects, object(NONE)));
        }
        let prompt = ask_to_unlock(&self.ctx, server, objects).await?;
        Ok((Vec::new(), prompt))
    }

    async fn lock(
        &self,
        objects: Vec<OwnedObjectPath>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(Vec<OwnedObjectPath>, OwnedObjectPath), Failure> {
        let objects = ours(objects);
        if !objects.is_empty() && self.ctx.shared.lock() {
            eprintln!("sysdeck-keyringd: {} locks", sender(&header));
            crate::service::announce(connection, "Locked").await;
        }
        Ok((objects, object(NONE)))
    }

    async fn get_secrets(
        &self,
        items: Vec<OwnedObjectPath>,
        session: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<HashMap<OwnedObjectPath, Secret>, Failure> {
        let sender = sender(&header);
        if items.len() > MOST_ITEMS {
            return Err(Failure::InvalidArgs("not allowed: too many items".into()));
        }
        self.ctx.sessions.check(session.as_str(), sender)?;
        self.ctx.allow(sender, Action::Read).await?;
        let mut secrets = HashMap::new();
        for path in items {
            // What is not an item of ours, or is not there, is left out of the answer.
            let Some(id) = item_id(path.as_str()).map(str::to_owned) else {
                continue;
            };
            if let Ok(secret) = self.ctx.secret_for(sender, &session, &id) {
                secrets.insert(path, secret);
            }
        }
        eprintln!("sysdeck-keyringd: {sender} reads {} secrets", secrets.len());
        Ok(secrets)
    }

    async fn read_alias(&self, name: &str) -> OwnedObjectPath {
        if name == "default" {
            object(COLLECTION_PATH)
        } else {
            object(NONE)
        }
    }

    async fn set_alias(&self, _name: &str, _collection: OwnedObjectPath) -> Result<(), Failure> {
        Err(Failure::NotSupported("the alias is fixed".into()))
    }
}
