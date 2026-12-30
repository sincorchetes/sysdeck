//! The door of the keyring with the real handshake: this test program is the owner (a probe of the
//! test tells it, as the user's own build standing in for root's), and the interfaces of the
//! owners answer on what came in. On the bus the same calls are refused.

use std::{os::unix::fs::MetadataExt, sync::Arc, thread, time::Duration};

use sysdeck_core::keyring::{KeyringProxy, door as place};
use sysdeck_owners::{CameIn, OnlyAtTheDoor, Probe, channel, door, serve};
use sysdeck_testutil::PrivateBus;
use sysdeck_vault::crypto::Params;

use super::*;
use crate::{shared::Shared, state::State};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

/// The name and the user of this program, and whether it is kept as an installed one is.
fn this_program() -> (&'static str, u32, bool) {
    let exe = std::env::current_exe().unwrap();
    let name: &'static str = exe.file_name().unwrap().to_str().unwrap().to_owned().leak();
    let file = fs::metadata(&exe).unwrap();
    let folder = fs::metadata(exe.parent().unwrap()).unwrap();
    (name, file.uid(), (file.mode() | folder.mode()) & 0o022 == 0)
}

fn probe(trusted: u32, name: &'static str) -> Arc<Probe> {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_secs(20)).unwrap();
    thread::spawn(move || serve::serve(&theirs, Path::new("/proc"), trusted, &[name]));
    Arc::new(Probe::over(ours, None))
}

/// A folder of the test, removed when it ends: the runtime folder of the user.
struct Runtime(PathBuf);

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_comes_in_at_the_door_and_the_bus_lets_nobody_in() {
    let (name, me, kept) = this_program();
    if !kept {
        return;
    }
    let runtime =
        Runtime(std::env::temp_dir().join(format!("sysdeck-kd-door-{}", std::process::id())));
    let _ = fs::remove_dir_all(&runtime.0);
    let socket = place::path_in(&runtime.0);
    fs::create_dir_all(socket.parent().unwrap()).unwrap();
    fs::set_permissions(
        socket.parent().unwrap(),
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .unwrap();
    let listener = UnixListener::bind(&socket).unwrap();

    let vault = runtime.0.join("vault");
    let state = State::in_folder(&vault).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let on_the_bus = Service::new(shared.clone(), Arc::new(OnlyAtTheDoor));
    server.object_server().at(PATH, on_the_bus).await.unwrap();
    server
        .request_name(sysdeck_core::keyring::NAME)
        .await
        .unwrap();
    let door_shared = shared.clone();
    let heard = server.clone();
    tokio::spawn(super::serve(listener, probe(me, name), move || {
        let service = Service::new(door_shared.clone(), Arc::new(CameIn)).heard_on(heard.clone());
        (service, Unsaved::new(door_shared.clone(), Arc::new(CameIn)))
    }));

    let owner = door::connection(&socket, door::Role::Owner, || {})
        .await
        .unwrap();
    let keyring = KeyringProxy::new(&owner).await.unwrap();
    assert_eq!(keyring.status().await.unwrap(), (false, false));
    keyring
        .create(
            sysdeck_core::keyring::pipe::give("correct horse")
                .unwrap()
                .into(),
        )
        .await
        .unwrap();
    assert!(keyring.list().await.unwrap().is_empty());

    // The same program on the bus is nobody: what is open is still open.
    let stranger = KeyringProxy::new(&bus.connect().await).await.unwrap();
    assert_eq!(stranger.status().await.unwrap(), (true, true));
    let refused = stranger.list().await.unwrap_err().to_string();
    assert!(
        refused.contains("NotOwner") && refused.contains("door"),
        "{refused}"
    );
}
