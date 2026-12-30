//! An owner reaches the keyring at its door, with the real handshake: in a process of its own,
//! since a test of the library makes its process private, and a private process cannot be looked
//! at by the probe.

use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use sysdeck_core::keyring::door::{connection, path_in};
use sysdeck_owners::{Probe, door::Probes, testing::probe_of_this_program};
use sysdeck_testutil::{PrivateBus, TempDir};

/// Opens the door at `path` after `late`, in a folder of mode 0700, and speaks D-Bus with whoever
/// comes in, as the service does.
fn door_opened_after(path: PathBuf, late: Duration, probe: Arc<Probe>) {
    tokio::spawn(async move {
        tokio::time::sleep(late).await;
        let folder = path.parent().unwrap();
        fs::create_dir_all(folder).unwrap();
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        let probes = Probes {
            owner: Some(probe),
            prompter: None,
        };
        let mut entered = sysdeck_owners::door::listen(listener, probes, "a test");
        // Who came in is held for the life of the test.
        let mut inside = Vec::new();
        while let Some(came) = entered.recv().await {
            let served = zbus::connection::Builder::unix_stream(came.stream)
                .server(zbus::Guid::generate())
                .p2p()
                .build()
                .await
                .unwrap();
            inside.push(served);
        }
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_waits_for_a_door_that_is_made_late_and_comes_in() {
    let Some(probe) = probe_of_this_program() else {
        return;
    };
    let bus = PrivateBus::start();
    let runtime = TempDir::for_sockets("core-door-late");
    door_opened_after(path_in(runtime.path()), Duration::from_millis(300), probe);
    let began = Instant::now();
    let came = connection(&bus.connect().await, runtime.path(), || {}).await;
    assert!(came.is_ok(), "{:?}", came.err());
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "not a wait to the end"
    );
}
