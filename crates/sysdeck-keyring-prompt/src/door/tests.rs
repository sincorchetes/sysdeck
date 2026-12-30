//! Coming in at the door with the real handshake, this test program standing in for the installed
//! prompter: with no keyring it does not knock, it is asked on the connection it came in with, and
//! a door that another process listens on is not the keyring's.

use std::{
    collections::HashMap,
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sysdeck_core::keyring::prompt::PrompterProxy;
use sysdeck_owners::{
    door::{Probes, listen},
    testing::probe_of_this_program,
};
use sysdeck_testutil::{PrivateBus, TempDir};
use zeroize::Zeroizing;

use super::*;
use crate::serve::prompter;

/// The variable that makes this program the other process, listening at the door it names.
const OTHER: &str = "SYSDECK_PROMPT_TEST_OTHER_DOOR";

/// A prompter that answers every question with "typed".
fn typing() -> Prompter {
    prompter(|question| {
        let _ = question
            .reply
            .send(Some(Zeroizing::new("typed".to_owned())));
        true
    })
}

/// Makes the folder of the door under `runtime` and binds its socket.
fn bound(runtime: &Path) -> UnixListener {
    let socket = place::path_in(runtime);
    let folder = socket.parent().unwrap();
    fs::create_dir_all(folder).unwrap();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    UnixListener::bind(socket).unwrap()
}

/// What runs as the keyring: who comes in at its door is asked one question, and the answer is
/// sent back.
fn the_keyring_at(
    listener: UnixListener,
    probe: Arc<sysdeck_owners::Probe>,
) -> tokio::sync::oneshot::Receiver<(bool, String)> {
    let probes = Probes {
        owner: None,
        prompter: Some(probe),
    };
    let mut entered = listen(listener, probes, "a test");
    let (tell, told) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let came = entered.recv().await.unwrap();
        let connection = Builder::unix_stream(came.stream)
            .server(zbus::Guid::generate())
            .p2p()
            .build()
            .await
            .unwrap();
        let asking = PrompterProxy::new(&connection).await.unwrap();
        let (answered, fd) = asking.ask("unlock", HashMap::new()).await.unwrap();
        let text = keyring::pipe::take(fd.into()).unwrap();
        let _ = tell.send((answered, text.as_str().to_owned()));
    });
    told
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_keyring_it_does_not_knock_and_does_not_go_private() {
    let bus = PrivateBus::start();
    let runtime = TempDir::for_sockets("prompt-no-keyring");
    let gone = Arc::new(AtomicBool::new(false));
    let went = gone.clone();
    let came = come_in(&bus.connect().await, runtime.path(), typing(), move || {
        went.store(true, Ordering::SeqCst);
    })
    .await;
    assert_eq!(came.err(), Some(NotIn::NoKeyring));
    assert!(!gone.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_comes_in_at_the_door_of_the_keyring_and_is_asked_there() {
    let Some(probe) = probe_of_this_program() else {
        return;
    };
    let bus = PrivateBus::start();
    let keyring = bus.connect().await;
    keyring.request_name(keyring::NAME).await.unwrap();
    let runtime = TempDir::for_sockets("prompt-in");
    let answered = the_keyring_at(bound(runtime.path()), probe);
    let gone = Arc::new(AtomicBool::new(false));
    let went = gone.clone();
    let _inside = come_in(&bus.connect().await, runtime.path(), typing(), move || {
        went.store(true, Ordering::SeqCst);
    })
    .await
    .unwrap();
    assert!(gone.load(Ordering::SeqCst), "private between the looks");
    let answer = tokio::time::timeout(Duration::from_secs(10), answered).await;
    assert_eq!(answer.unwrap().unwrap(), (true, "typed".to_owned()));
}

/// This program again, listening at the door under `runtime` as another process would.
struct OtherProcess(Child);

impl Drop for OtherProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn other_process_at(runtime: &Path) -> OtherProcess {
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "door::tests::a_door_of_another_process",
            "--nocapture",
        ])
        .env(OTHER, runtime)
        .spawn()
        .unwrap();
    let socket = place::path_in(runtime);
    for _ in 0..200 {
        if socket.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    OtherProcess(child)
}

#[test]
fn a_door_of_another_process() {
    let Some(runtime) = std::env::var_os(OTHER).map(PathBuf::from) else {
        return;
    };
    let probes = Probes {
        owner: None,
        prompter: probe_of_this_program(),
    };
    let mut entered = listen(bound(&runtime), probes, "another process");
    // Lets in and holds whoever comes, until it is killed.
    let mut inside = Vec::new();
    while let Some(came) = entered.blocking_recv() {
        inside.push(came);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_door_that_another_process_listens_on_is_not_the_keyrings() {
    if probe_of_this_program().is_none() {
        return;
    }
    let bus = PrivateBus::start();
    let keyring = bus.connect().await;
    keyring.request_name(keyring::NAME).await.unwrap();
    let runtime = TempDir::for_sockets("prompt-other");
    let _other = other_process_at(runtime.path());
    let came = come_in(&bus.connect().await, runtime.path(), typing(), || {}).await;
    assert_eq!(came.err(), Some(NotIn::NotTheKeyring));
}

#[test]
fn each_reason_not_to_come_in_is_said_in_words_of_its_own() {
    let said = [
        NotIn::NoKeyring.to_string(),
        NotIn::Refused("the probe said no".into()).to_string(),
        NotIn::NotTheKeyring.to_string(),
    ];
    assert!(said[0].contains("not running"), "{}", said[0]);
    assert!(said[1].contains("the probe said no"), "{}", said[1]);
    assert!(said[2].contains("not the keyring"), "{}", said[2]);
}
