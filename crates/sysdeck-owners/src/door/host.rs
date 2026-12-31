//! The service's side of D-Bus on what came in at its door: each connection is served peer to
//! peer, for that connection only, until it hangs up.

use std::{os::unix::net::UnixListener, sync::Arc};

use futures_util::StreamExt;
use zbus::{Connection, connection::Builder, object_server::Interface};

use super::{Probes, listen};
use crate::Probe;

/// Serves a new `make()` at `path` to each owner that `owner` lets in at the door on `listener`,
/// for as long as it stays. Nobody else comes in: there is no prompter. `name` is the service, for
/// the journal.
pub async fn serve_owners<I: Interface>(
    listener: UnixListener,
    owner: Arc<Probe>,
    name: &'static str,
    path: &'static str,
    make: impl Fn() -> I + Send,
) {
    let probes = Probes {
        owner: Some(owner),
        prompter: None,
    };
    let mut entered = listen(listener, probes, name);
    while let Some(inside) = entered.recv().await {
        let builder = peer(inside.stream).serve_at(path, make());
        tokio::spawn(async move {
            let Some(connection) = built_or_said(builder, name, "an owner").await else {
                return;
            };
            // Served until the owner hangs up, with its turn among those inside held.
            let _turn = inside.turn;
            until_it_hangs_up(&connection).await;
        });
    }
}

/// The side of the service of D-Bus peer to peer on a socket that came in.
pub fn peer(stream: std::os::unix::net::UnixStream) -> Builder<'static> {
    Builder::unix_stream(stream)
        .server(zbus::Guid::generate())
        .p2p()
}

/// The connection, or nothing and a line in the journal of `name` that says why `who` could not
/// be served.
pub async fn built_or_said(builder: Builder<'static>, name: &str, who: &str) -> Option<Connection> {
    builder
        .build()
        .await
        .inspect_err(|error| eprintln!("{name}: {who} came in and could not be served: {error}"))
        .ok()
}

/// Waits until the other end of `connection` hangs up.
pub async fn until_it_hangs_up(connection: &Connection) {
    let mut messages = zbus::MessageStream::from(connection);
    while messages.next().await.is_some() {}
}

#[cfg(test)]
mod tests;
