use std::{
    fs::File,
    io::Read,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sysdeck_testutil::PrivateBus;
use sysdeck_vault::crypto::Params;
use zbus::{Connection, OwnedObjectPath, interface};

use super::*;
use crate::state::State;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const SESSION_PATH: &str = "/org/freedesktop/login1/session/_31";
/// A session of somebody else.
const OTHER_PATH: &str = "/org/freedesktop/login1/session/_32";
const USER_PATH: &str = "/org/freedesktop/login1/user/_1000";
const UID: u32 = 1000;

/// The read ends of the inhibitors that logind gave: one reads the end of file once the
/// service lets its lock go.
type Given = Arc<Mutex<Vec<File>>>;

struct Manager(Given, Arc<AtomicBool>);

#[interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn inhibit(&self, _what: String, _who: String, _why: String, _mode: String) -> OwnedFd {
        let (read, write) = rustix::pipe::pipe().unwrap();
        self.0.lock().unwrap().push(File::from(read));
        write.into()
    }

    fn get_user(&self, uid: u32) -> zbus::fdo::Result<OwnedObjectPath> {
        if self.1.load(Ordering::SeqCst) || uid != UID {
            return Err(zbus::fdo::Error::Failed("no such user".into()));
        }
        Ok(OwnedObjectPath::try_from(USER_PATH).unwrap())
    }
}

/// The user of the test, with one session.
struct User;

#[interface(name = "org.freedesktop.login1.User")]
impl User {
    #[zbus(property)]
    fn sessions(&self) -> Vec<(String, OwnedObjectPath)> {
        vec![("1".into(), OwnedObjectPath::try_from(SESSION_PATH).unwrap())]
    }
}
struct Session;

#[interface(name = "org.freedesktop.login1.Session")]
impl Session {}

struct Rig {
    _bus: PrivateBus,
    logind: Connection,
    session: Connection,
    given: Given,
    /// Makes logind say it knows no such user.
    broken: Arc<AtomicBool>,
    shared: Arc<Shared>,
    _folder: Folder,
}

struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn rig(label: &str, idle: Option<Duration>) -> Rig {
    let bus = PrivateBus::start();
    let given = Given::default();
    let broken = Arc::new(AtomicBool::new(false));
    let logind = bus.connect().await;
    let objects = logind.object_server();
    objects
        .at(
            "/org/freedesktop/login1",
            Manager(given.clone(), broken.clone()),
        )
        .await
        .unwrap();
    objects.at(SESSION_PATH, Session).await.unwrap();
    objects.at(OTHER_PATH, Session).await.unwrap();
    objects.at(USER_PATH, User).await.unwrap();
    logind.request_name(LOGIND).await.unwrap();
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyringd-trig-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, idle));
    shared
        .with(|state, now| state.create(b"correct horse", now))
        .unwrap();
    Rig {
        session: bus.connect().await,
        _bus: bus,
        logind,
        given,
        broken,
        shared,
        _folder: Folder(folder),
    }
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never happened: {what}");
}

async fn follow(rig: &Rig) {
    let system = rig._bus.connect().await;
    tokio::spawn(follow_logind(
        rig.shared.clone(),
        rig.session.clone(),
        system,
        UID,
    ));
    let given = rig.given.clone();
    // It has subscribed to both signals by the time it asks for the inhibitor.
    until("the inhibitor is asked for", move || {
        !given.lock().unwrap().is_empty()
    })
    .await;
}

async fn emit(
    rig: &Rig,
    path: &str,
    interface: &str,
    signal: &str,
    body: impl serde::Serialize + zbus::zvariant::DynamicType,
) {
    rig.logind
        .emit_signal(None::<&str>, path, interface, signal, &body)
        .await
        .unwrap();
}

fn released(given: &Given, at: usize) -> bool {
    let mut file = given.lock().unwrap()[at].try_clone().unwrap();
    rustix::fs::fcntl_setfl(&file, rustix::fs::OFlags::NONBLOCK).unwrap();
    let mut byte = [0_u8; 1];
    matches!(file.read(&mut byte), Ok(0))
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_the_session_wipes_the_key() {
    let rig = rig("lock", None).await;
    follow(&rig).await;
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
    emit(&rig, SESSION_PATH, SESSION, "Lock", ()).await;
    let shared = rig.shared.clone();
    until("the key is wiped", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn going_to_sleep_wipes_the_key_and_lets_the_machine_go() {
    let rig = rig("sleep", None).await;
    follow(&rig).await;
    assert!(!released(&rig.given, 0));
    emit(&rig, MANAGER_PATH, MANAGER, "PrepareForSleep", (true,)).await;
    let shared = rig.shared.clone();
    until("the key is wiped", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
    let given = rig.given.clone();
    until("the inhibitor is let go", move || released(&given, 0)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn waking_up_asks_to_be_waited_for_again() {
    let rig = rig("wake", None).await;
    follow(&rig).await;
    emit(&rig, MANAGER_PATH, MANAGER, "PrepareForSleep", (true,)).await;
    emit(&rig, MANAGER_PATH, MANAGER, "PrepareForSleep", (false,)).await;
    let given = rig.given.clone();
    until("a second inhibitor", move || {
        given.lock().unwrap().len() == 2
    })
    .await;
    assert!(!released(&rig.given, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn sitting_unused_locks_it_and_asking_postpones_that() {
    let rig = rig("idle", Some(Duration::from_millis(300))).await;
    tokio::spawn(follow_idle(rig.shared.clone(), rig.session.clone()));
    tokio::time::sleep(Duration::from_millis(200)).await;
    rig.shared.with(|state, now| state.touch(now));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        rig.shared.with(|state, _| state.is_unlocked()),
        "asking did not postpone"
    );
    let shared = rig.shared.clone();
    until("it locks by itself", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn after_unlocking_the_wait_starts_again() {
    let rig = rig("again", Some(Duration::from_millis(200))).await;
    tokio::spawn(follow_idle(rig.shared.clone(), rig.session.clone()));
    let shared = rig.shared.clone();
    until("it locks", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
    rig.shared
        .with(|state, now| state.unlock(b"correct horse", now))
        .unwrap();
    rig.shared.woke.notify_one();
    let shared = rig.shared.clone();
    until("it locks again", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_time_it_never_locks_by_itself() {
    let rig = rig("never", None).await;
    tokio::spawn(follow_idle(rig.shared.clone(), rig.session.clone()));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lock_of_a_session_of_somebody_else_leaves_the_key_alone() {
    let rig = rig("other", None).await;
    follow(&rig).await;
    emit(&rig, OTHER_PATH, SESSION, "Lock", ()).await;
    // Then one of the user's, so that the first has been looked at by the time this one is.
    emit(&rig, SESSION_PATH, SESSION, "Lock", ()).await;
    let shared = rig.shared.clone();
    until("the key is wiped by the second", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
    let again = rig
        .shared
        .with(|state, now| state.unlock(b"correct horse", now));
    assert!(again.is_ok());
    emit(&rig, OTHER_PATH, SESSION, "Lock", ()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn when_logind_cannot_say_whose_the_session_is_the_key_is_wiped_all_the_same() {
    let rig = rig("broken", None).await;
    follow(&rig).await;
    rig.broken.store(true, Ordering::SeqCst);
    emit(&rig, OTHER_PATH, SESSION, "Lock", ()).await;
    let shared = rig.shared.clone();
    until("the key is wiped", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_that_logind_does_not_know_wipes_too() {
    let rig = rig("nouser", None).await;
    let system = rig._bus.connect().await;
    tokio::spawn(follow_logind(
        rig.shared.clone(),
        rig.session.clone(),
        system,
        UID + 1,
    ));
    let given = rig.given.clone();
    until("the inhibitor is asked for", move || {
        !given.lock().unwrap().is_empty()
    })
    .await;
    emit(&rig, SESSION_PATH, SESSION, "Lock", ()).await;
    let shared = rig.shared.clone();
    until("the key is wiped", move || {
        !shared.with(|state, _| state.is_unlocked())
    })
    .await;
}
