//! The door of the keyring with the real handshake: this test program is the owner and the
//! prompter (a probe of the test tells it, as the user's own build standing in for root's), and
//! the interfaces of the owners answer on what came in. On the bus the same calls are refused.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use futures_util::{StreamExt, future::BoxFuture};
use sysdeck_core::keyring::{KeyringProxy, door as place};
use sysdeck_owners::{
    CameIn, OnlyAtTheDoor, door,
    testing::{probe, this_program},
};
use sysdeck_testutil::{PrivateBus, TempDir};
use sysdeck_vault::crypto::Params;

use super::*;
use crate::{shared::Shared, state::State};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

/// A keyring with its door open and served, next to a bus of its own, in a runtime folder of the
/// test that is removed when it ends.
pub(super) struct Rig {
    pub(super) socket: PathBuf,
    pub(super) bus: PrivateBus,
    pub(super) prompter: Arc<Inside>,
    _runtime: TempDir,
}

/// How a rig starts a prompter.
pub(super) type Start = Box<dyn Fn(PathBuf) -> BoxFuture<'static, ()> + Send + Sync>;

/// A rig whose prompter is started by `start` (given the door) and has `wait` to come in, and
/// whose probe of the prompter tells `prompter` (this program if `None`). `None` if this program
/// is not kept as an installed one is, and nothing can come in.
pub(super) async fn rig(
    label: &str,
    start: Start,
    wait: Duration,
    prompter: Option<&'static str>,
) -> Option<Rig> {
    let (name, me) = this_program()?;
    let runtime = TempDir::for_sockets(&format!("kd-door-{label}"));
    let socket = place::path_in(runtime.path());
    let folder = socket.parent().unwrap();
    fs::create_dir_all(folder).unwrap();
    fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let listener = UnixListener::bind(&socket).unwrap();

    let state = State::in_folder(&runtime.path().join("vault"))
        .unwrap()
        .with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let on_the_bus = Service::new(shared.clone(), Arc::new(OnlyAtTheDoor));
    server.object_server().at(PATH, on_the_bus).await.unwrap();
    server
        .request_name(sysdeck_core::keyring::NAME)
        .await
        .unwrap();
    let door = socket.clone();
    let inside = Arc::new(Inside::new(
        move || {
            let started = start(door.clone());
            Box::pin(async move {
                started.await;
                true
            })
        },
        wait,
    ));
    let probes = Probes {
        owner: Some(probe(me, name)),
        prompter: Some(probe(me, prompter.unwrap_or(name))),
    };
    let (asking, heard) = (inside.clone(), server.clone());
    let owners = move || {
        let service = Service::new(shared.clone(), Arc::new(CameIn))
            .with_prompter(asking.clone())
            .heard_on(heard.clone());
        (service, Unsaved::new(shared.clone(), Arc::new(CameIn)))
    };
    let serving = Serving {
        owners: Box::new(owners),
        prompter: inside.clone(),
    };
    tokio::spawn(super::serve(listener, probes, serving));
    // The bus connection of the keyring lives as long as the bus of the rig.
    std::mem::forget(server);
    Some(Rig {
        socket,
        bus,
        prompter: inside,
        _runtime: runtime,
    })
}

pub(super) fn nobody_starts() -> Start {
    Box::new(|_| Box::pin(async {}))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_comes_in_at_the_door_and_the_bus_lets_nobody_in() {
    let Some(rig) = rig("owner", nobody_starts(), Duration::ZERO, None).await else {
        return;
    };
    let owner = door::connection(&rig.socket, door::Role::Owner, || {})
        .await
        .unwrap();
    let keyring = KeyringProxy::new(&owner).await.unwrap();
    assert_eq!(keyring.status().await.unwrap(), (false, false));
    // The bar listens on the bus: a vault opened at the door is said there.
    let listening = zbus::Proxy::new(
        &rig.bus.connect().await,
        sysdeck_core::keyring::NAME,
        PATH,
        sysdeck_core::keyring::NAME,
    )
    .await
    .unwrap();
    let mut unlocked = listening.receive_signal("Unlocked").await.unwrap();
    keyring
        .create(
            sysdeck_core::keyring::pipe::give("correct horse")
                .unwrap()
                .into(),
        )
        .await
        .unwrap();
    assert!(keyring.list().await.unwrap().is_empty());
    let heard = tokio::time::timeout(Duration::from_secs(5), unlocked.next()).await;
    assert!(matches!(heard, Ok(Some(_))), "Unlocked was said on the bus");

    // The same program on the bus is nobody: what is open is still open.
    let stranger = KeyringProxy::new(&rig.bus.connect().await).await.unwrap();
    assert_eq!(stranger.status().await.unwrap(), (true, true));
    let refused = stranger.list().await.unwrap_err().to_string();
    assert!(
        refused.contains("NotOwner") && refused.contains("door"),
        "{refused}"
    );
}

#[path = "prompter_tests.rs"]
mod prompter_tests;
