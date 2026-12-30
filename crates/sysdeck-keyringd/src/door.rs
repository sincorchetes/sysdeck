//! The door of the keyring (N-01; `docs/design/keyring.md`, "The door"): the owners come in
//! through a socket of the service and not through the bus. The socket is made **before** the
//! service confines itself (Landlock lets it write in its folder of the vault only), in the folder
//! that systemd makes for it in the runtime folder of the user (`RuntimeDirectory=`, mode 0700),
//! or in the same place made here where there is no unit. On each connection that came in, the
//! interfaces of the owners are served peer to peer, for that connection only.

use std::{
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
use sysdeck_owners::door::{Entered, Probes, listen};
use tokio::sync::mpsc;

use crate::service::{Service, unsaved::Unsaved};

/// The folder of the door: the one systemd made for the service, or the one of every session.
fn folder() -> Option<PathBuf> {
    let made = std::env::var_os("RUNTIME_DIRECTORY")
        .and_then(|folders| std::env::split_paths(&folders).next())
        .filter(|folder| folder.is_absolute());
    made.or_else(|| place::runtime().map(|runtime| runtime.join(place::FOLDER)))
}

/// The socket of the door, made now. A folder that is not this user's alone is not one to listen
/// in: anybody who could write there could put another socket in its place.
pub fn open() -> io::Result<UnixListener> {
    let folder = folder().ok_or_else(|| io::Error::other("no runtime folder"))?;
    DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&folder)?;
    let meta = fs::metadata(&folder)?;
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

/// Serves the owners that come in at the door on `listener`, with what `serving` makes for each
/// connection: the service of the owners, and what was kept apart of a refused save.
pub async fn serve(
    listener: UnixListener,
    owners: Arc<sysdeck_owners::Probe>,
    serving: impl Fn() -> (Service, Unsaved) + Send + Sync + 'static,
) {
    let probes = Probes {
        owner: Some(owners),
        prompter: None,
    };
    let entered = listen(listener, probes, "sysdeck-keyringd");
    welcome(entered, Arc::new(serving)).await;
}

async fn welcome(
    mut entered: mpsc::Receiver<Entered>,
    serving: Arc<dyn Fn() -> (Service, Unsaved) + Send + Sync>,
) {
    while let Some(inside) = entered.recv().await {
        let (service, unsaved) = serving();
        tokio::spawn(async move {
            let built = zbus::connection::Builder::unix_stream(inside.stream)
                .server(zbus::Guid::generate())
                .p2p()
                .serve_at(PATH, service)
                .serve_at(PATH, unsaved)
                .build()
                .await;
            let connection = match built {
                Ok(connection) => connection,
                Err(error) => {
                    eprintln!(
                        "sysdeck-keyringd: an owner came in and could not be served: {error}"
                    );
                    return;
                }
            };
            // Served until the owner hangs up, with its turn among those inside held.
            let _turn = inside.turn;
            let mut messages = zbus::MessageStream::from(&connection);
            while messages.next().await.is_some() {}
        });
    }
}

#[cfg(test)]
mod tests;

/// The door for the tests of the owners of the keyring.
#[cfg(feature = "testing")]
pub mod testing;
