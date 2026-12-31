//! The door of the keyring (N-01; `docs/design/keyring.md`, "The door"): the owners come in
//! through a socket of the service and not through the bus. The socket is made **before** the
//! service confines itself (Landlock lets it write in its folder of the vault only), in the folder
//! that systemd makes for it in the runtime folder of the user (`RuntimeDirectory=`, mode 0700),
//! or in the same place made here where there is no unit. On each connection that came in, the
//! interfaces of the owners are served peer to peer, for that connection only.

use std::{io, os::unix::net::UnixListener, sync::Arc};

use sysdeck_core::keyring::{PATH, door as place};
pub use sysdeck_owners::door::place::path_of;
use sysdeck_owners::door::{
    Entered, Probes, Role,
    host::{built_or_said, peer, until_it_hangs_up},
    listen,
};
use tokio::sync::mpsc;

use crate::{
    prompt::Inside,
    service::{Service, unsaved::Unsaved},
};

/// The service, for the journal.
const NAME: &str = "sysdeck-keyringd";

/// The socket of the door, made now, where this service's environment says.
pub fn open() -> io::Result<UnixListener> {
    place::PLACE.open()
}

/// What the door hands each connection that came in: the service of the owners (with what was
/// kept apart of a refused save) for an owner, and the seat of the prompter for the prompter.
pub struct Serving {
    pub owners: Box<dyn Fn() -> (Service, Unsaved) + Send + Sync>,
    pub prompter: Arc<Inside>,
}

/// Serves those who come in at the door on `listener`: the owners as `owners` tells, and the
/// prompter as `programs` does.
pub async fn serve(listener: UnixListener, probes: Probes, serving: Serving) {
    let entered = listen(listener, probes, NAME);
    welcome(entered, Arc::new(serving)).await;
}

async fn welcome(mut entered: mpsc::Receiver<Entered>, serving: Arc<Serving>) {
    while let Some(inside) = entered.recv().await {
        let serving = serving.clone();
        tokio::spawn(async move {
            match inside.role {
                Role::Owner => serve_owner(inside, &serving).await,
                Role::Prompter => seat_prompter(inside, &serving.prompter).await,
            }
        });
    }
}

async fn serve_owner(inside: Entered, serving: &Serving) {
    let (service, unsaved) = (serving.owners)();
    let builder = peer(inside.stream)
        .serve_at(PATH, service)
        .serve_at(PATH, unsaved);
    let Some(connection) = built_or_said(builder, NAME, "an owner").await else {
        return;
    };
    // Served until the owner hangs up, with its turn among those inside held.
    let _turn = inside.turn;
    until_it_hangs_up(&connection).await;
}

/// The prompter is asked on its connection, and asks nothing: nothing is served on it.
async fn seat_prompter(inside: Entered, seats: &Inside) {
    let Some(connection) = built_or_said(peer(inside.stream), NAME, "the prompter").await else {
        return;
    };
    let Some(seat) = seats.came_in(connection.clone()) else {
        eprintln!(
            "sysdeck-keyringd: a prompter came in that was not awaited, or while another one is \
             inside: it is sent away"
        );
        return;
    };
    let _turn = inside.turn;
    until_it_hangs_up(&connection).await;
    seats.went(seat);
}

#[cfg(test)]
mod tests;

/// The door for the tests of the owners of the keyring.
#[cfg(feature = "testing")]
pub mod testing;
