//! For the tests: a prompter inside without the handshake, over a pair of sockets, D-Bus peer to
//! peer as at the door. Who it is was the door's to tell, and is tried in `door::prompter_tests`.

use std::{os::unix::net::UnixStream, time::Duration};

use sysdeck_core::keyring::prompt::PATH;
use zbus::{Connection, connection::Builder, object_server::Interface};

use super::Inside;

/// A keyring that never gets a prompter it did not seat: nothing starts and it waits `wait`.
pub(crate) fn nobody_starts(wait: Duration) -> Inside {
    Inside::new(|| Box::pin(async { true }), wait)
}

/// Seats `user`, which serves the prompter, in `inside`. The connection of the prompter is given
/// back: the prompter is inside while it lives.
pub(crate) async fn seat(inside: &Inside, user: impl Interface) -> Connection {
    let (keyring, prompter) = UnixStream::pair().unwrap();
    let keyring = Builder::unix_stream(keyring)
        .server(zbus::Guid::generate())
        .p2p()
        .build();
    let prompter = Builder::unix_stream(prompter)
        .p2p()
        .serve_at(PATH, user)
        .build();
    let (keyring, prompter) = tokio::join!(keyring, prompter);
    inside.seat(keyring.unwrap());
    prompter.unwrap()
}
