use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, interface};

use super::*;

const PATH: &str = "/org/freedesktop/login1/session/_33";

struct Manager;

#[interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn get_session(&self, id: String) -> zbus::fdo::Result<OwnedObjectPath> {
        match id.as_str() {
            "3" => Ok(OwnedObjectPath::try_from(PATH).unwrap()),
            _ => Err(zbus::fdo::Error::Failed("no such session".to_owned())),
        }
    }
}

/// A session whose locker answers, or not.
struct Seat {
    locker_there: bool,
    locked: Arc<AtomicBool>,
}

#[interface(name = "org.freedesktop.login1.Session")]
impl Seat {
    fn lock(&self) {
        self.locked.store(self.locker_there, Ordering::SeqCst);
    }

    #[zbus(property)]
    fn locked_hint(&self) -> bool {
        self.locked.load(Ordering::SeqCst)
    }
}

async fn logind(locker_there: bool) -> (Connection, Arc<AtomicBool>, Connection, PrivateBus) {
    let bus = PrivateBus::start();
    let locked = Arc::new(AtomicBool::new(false));
    let server = bus.connect().await;
    let seat = Seat {
        locker_there,
        locked: locked.clone(),
    };
    let objects = server.object_server();
    objects
        .at("/org/freedesktop/login1", Manager)
        .await
        .unwrap();
    objects.at(PATH, seat).await.unwrap();
    server.request_name(LOGIN).await.unwrap();
    (bus.connect().await, locked, server, bus)
}

fn of_session(id: &str) -> Locker {
    Locker::chosen(Some("logind"), Some(id.to_owned()))
}

#[tokio::test(flavor = "multi_thread")]
async fn logind_is_asked_and_the_screen_is_waited_for() {
    let (system, locked, _server, _bus) = logind(true).await;

    of_session("3").lock(&system, &system).await.unwrap();

    assert!(locked.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_nobody_locks_is_a_failure() {
    let (system, _, _server, _bus) = logind(false).await;

    let result = of_session("3").lock(&system, &system).await;

    assert!(result.unwrap_err().to_string().contains("too long"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_logind_does_not_know_is_a_failure() {
    let (system, locked, _server, _bus) = logind(true).await;

    assert!(of_session("9").lock(&system, &system).await.is_err());

    assert!(!locked.load(Ordering::SeqCst));
}

#[test]
fn logind_is_used_only_when_asked_for_and_with_a_session() {
    let id = || Some("3".to_owned());
    assert_eq!(Locker::chosen(None, id()), Locker::Unit);
    assert_eq!(Locker::chosen(Some("unit"), id()), Locker::Unit);
    assert_eq!(Locker::chosen(Some("logind"), None), Locker::Unit);
    assert_eq!(
        of_session("3"),
        Locker::Logind {
            session: "3".to_owned()
        }
    );
}
