//! Putting the Secret Service on the bus: the objects first, then the name, asked for **without**
//! replacing and without queueing, so that another keyring that has it keeps it.

use std::sync::Arc;

use futures_util::StreamExt;
use zbus::{
    Connection,
    fdo::{DBusProxy, RequestNameFlags, RequestNameReply},
};

use super::{
    ALIAS_PATH, COLLECTION_PATH, Context, NAME, SERVICE_PATH, collection::Collection,
    service::Service, session::Session,
};
use crate::{access::Access, peer::Peers, prompt::Prompter, shared::Shared};

/// How it ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Claim {
    /// The name is ours and the service is on the bus.
    Served,
    /// Another program has the name: nothing is served, and nothing was taken from it.
    Taken,
}

/// Serves the Secret Service on `connection`, if the name is free.
pub async fn serve(
    connection: &Connection,
    shared: Arc<Shared>,
    prompter: Arc<dyn Prompter>,
    peers: Arc<dyn Peers>,
) -> zbus::Result<Claim> {
    serve_with_context(connection, shared, prompter, peers)
        .await
        .map(|(claim, _)| claim)
}

/// The same, and what the objects share, for the tests to look into.
pub(super) async fn serve_with_context(
    connection: &Connection,
    shared: Arc<Shared>,
    prompter: Arc<dyn Prompter>,
    peers: Arc<dyn Peers>,
) -> zbus::Result<(Claim, Arc<Context>)> {
    let access = Access::new(shared.clone(), prompter.clone(), peers);
    let ctx = Arc::new(Context::new(shared, access, prompter));
    let server = connection.object_server();
    server
        .at(SERVICE_PATH, Service { ctx: ctx.clone() })
        .await?;
    server
        .at(COLLECTION_PATH, Collection { ctx: ctx.clone() })
        .await?;
    server
        .at(ALIAS_PATH, Collection { ctx: ctx.clone() })
        .await?;
    if !claim(connection).await? {
        let _ = server.remove::<Service, _>(SERVICE_PATH).await;
        let _ = server.remove::<Collection, _>(COLLECTION_PATH).await;
        let _ = server.remove::<Collection, _>(ALIAS_PATH).await;
        return Ok((Claim::Taken, ctx));
    }
    ctx.runtime
        .spawn(watch_connections(connection.clone(), ctx.clone()));
    Ok((Claim::Served, ctx))
}

/// Asks for the name, not replacing and not waiting. True if it is ours now.
async fn claim(connection: &Connection) -> zbus::Result<bool> {
    let flags = RequestNameFlags::DO_NOT_QUEUE;
    match connection.request_name_with_flags(NAME, flags).await {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => Ok(true),
        Ok(RequestNameReply::Exists | RequestNameReply::InQueue) | Err(zbus::Error::NameTaken) => {
            Ok(false)
        }
        Err(other) => Err(other),
    }
}

/// A program that leaves the bus takes its sessions with it.
async fn watch_connections(connection: Connection, ctx: Arc<Context>) {
    let Ok(bus) = DBusProxy::new(&connection).await else {
        return;
    };
    let Ok(mut changes) = bus.receive_name_owner_changed().await else {
        return;
    };
    while let Some(change) = changes.next().await {
        let Ok(args) = change.args() else { continue };
        let name = args.name().as_str();
        if args.new_owner().is_some() || !name.starts_with(':') {
            continue;
        }
        for path in ctx.sessions.drop_owner(name) {
            let _ = connection
                .object_server()
                .remove::<Session, _>(path.as_str())
                .await;
        }
    }
}
