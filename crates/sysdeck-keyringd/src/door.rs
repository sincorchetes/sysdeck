//! The door of the keyring (N-01; `docs/design/keyring.md`, "The door"): the owners come in
//! through a socket of the service and not through the bus. The socket is made **before** the
//! service confines itself (Landlock lets it write in its folder of the vault only), in the folder
//! that systemd makes for it in the runtime folder of the user (`RuntimeDirectory=`, mode 0700),
//! or in the same place made here where there is no unit. On each connection that came in, the
//! interfaces of the owners are served peer to peer, for that connection only.

use std::{
    ffi::OsString,
    fs::{self, DirBuilder},
    io,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        net::UnixListener,
    },
    path::{Path, PathBuf},
    sync::Arc,
};

use futures_util::StreamExt;
use sysdeck_core::keyring::{PATH, door as place};
use sysdeck_owners::door::{Entered, Probes, Role, listen};
use tokio::sync::mpsc;

use crate::{
    prompt::Inside,
    service::{Service, unsaved::Unsaved},
};

/// The folder of the door: the first of those systemd made for the service (`made`, as
/// `RUNTIME_DIRECTORY` says them), or the one of every session under the runtime folder.
fn folder(made: Option<OsString>, runtime: Option<PathBuf>) -> Option<PathBuf> {
    let made = made
        .and_then(|folders| std::env::split_paths(&folders).next())
        .filter(|folder| folder.is_absolute());
    made.or_else(|| runtime.map(|runtime| runtime.join(place::FOLDER)))
}

/// The socket of the door, made now, where this service's environment says.
pub fn open() -> io::Result<UnixListener> {
    let folder = folder(std::env::var_os("RUNTIME_DIRECTORY"), place::runtime())
        .ok_or_else(|| io::Error::other("no runtime folder"))?;
    open_in(&folder)
}

/// The socket of the door in `folder`. A folder that is not this user's alone is not one to listen
/// in: anybody who could write there could put another socket in its place.
fn open_in(folder: &Path) -> io::Result<UnixListener> {
    DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(folder)?;
    let meta = fs::metadata(folder)?;
    if meta.uid() != rustix::process::getuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other(format!(
            "{} is not this user's alone",
            folder.display()
        )));
    }
    let socket = folder.join(place::SOCKET);
    // One that a service that is gone left behind.
    if fs::symlink_metadata(&socket).is_ok() {
        fs::remove_file(&socket)?;
    }
    UnixListener::bind(&socket)
}

/// Where the door is, for the journal.
pub fn path_of(listener: &UnixListener) -> Option<PathBuf> {
    listener
        .local_addr()
        .ok()?
        .as_pathname()
        .map(Path::to_owned)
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
    let entered = listen(listener, probes, "sysdeck-keyringd");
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
    let Some(connection) = built_or_said(builder, "an owner").await else {
        return;
    };
    // Served until the owner hangs up, with its turn among those inside held.
    let _turn = inside.turn;
    until_it_hangs_up(&connection).await;
}

/// The prompter is asked on its connection, and asks nothing: nothing is served on it.
async fn seat_prompter(inside: Entered, seats: &Inside) {
    let Some(connection) = built_or_said(peer(inside.stream), "the prompter").await else {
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

/// The side of the service of D-Bus peer to peer on a socket that came in.
fn peer(stream: std::os::unix::net::UnixStream) -> zbus::connection::Builder<'static> {
    zbus::connection::Builder::unix_stream(stream)
        .server(zbus::Guid::generate())
        .p2p()
}

async fn built_or_said(
    builder: zbus::connection::Builder<'static>,
    who: &str,
) -> Option<zbus::Connection> {
    builder
        .build()
        .await
        .inspect_err(|error| {
            eprintln!("sysdeck-keyringd: {who} came in and could not be served: {error}")
        })
        .ok()
}

async fn until_it_hangs_up(connection: &zbus::Connection) {
    let mut messages = zbus::MessageStream::from(connection);
    while messages.next().await.is_some() {}
}

#[cfg(test)]
mod tests;

/// The door for the tests of the owners of the keyring.
#[cfg(feature = "testing")]
pub mod testing;
