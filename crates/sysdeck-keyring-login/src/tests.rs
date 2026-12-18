//! The helper against the real service on a private bus.

use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use sysdeck_keyringd::{
    service::{NAME, PATH, Service},
    shared::Shared,
    state::State,
};
use sysdeck_testutil::PrivateBus;
use sysdeck_vault::{SlotKind, crypto::Params};
use zbus::Connection;

use super::*;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const LOGIN: &str = "hunter2-of-the-login";

struct Rig {
    bus: PrivateBus,
    _server: Connection,
    folder: PathBuf,
    shared: Arc<Shared>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// A keyring whose vault is made with this slot and the login password, locked.
async fn rig(label: &str, slot: Option<SlotKind>) -> Rig {
    rig_with(label, slot, Arc::new(sysdeck_keyringd::owners::Everyone)).await
}

async fn rig_with(
    label: &str,
    slot: Option<SlotKind>,
    owners: Arc<dyn sysdeck_keyringd::owners::Owners>,
) -> Rig {
    let bus = PrivateBus::start();
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-keyring-login-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    if let Some(slot) = slot {
        shared
            .with(|state, now| state.create_with(slot, LOGIN.as_bytes(), now))
            .unwrap();
        shared.lock();
    }
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Service::new(shared.clone(), owners))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    Rig {
        bus,
        _server: server,
        folder,
        shared,
    }
}

impl Rig {
    fn plan(&self) -> Plan {
        Plan {
            folder: Some(self.folder.clone()),
            address: Some(self.bus.address().to_owned()),
            wait: Duration::from_secs(5),
        }
    }

    fn open(&self) -> bool {
        self.shared.with(|state, _| state.is_unlocked())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_password_of_the_login_opens_a_keyring_made_for_it() {
    let rig = rig("opens", Some(SlotKind::Login)).await;
    assert_eq!(hand_over(LOGIN, &rig.plan()).await, Outcome::Unlocked);
    assert!(rig.open());
}

/// Owners that say when they were asked, and let everybody in.
struct Asked(Arc<std::sync::atomic::AtomicBool>);

impl sysdeck_keyringd::owners::Owners for Asked {
    fn check(
        &self,
        _sender: &str,
    ) -> std::pin::Pin<
        Box<dyn Future<Output = Result<(), sysdeck_keyringd::owners::Denied>> + Send + '_>,
    > {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_password_is_fetched_only_after_the_keyring_has_told_the_program() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let told = Arc::new(AtomicBool::new(false));
    let rig = rig_with(
        "order",
        Some(SlotKind::Login),
        Arc::new(Asked(told.clone())),
    )
    .await;
    let fetched_after_told = AtomicBool::new(false);
    let outcome = hand_over_after(&rig.plan(), || {
        fetched_after_told.store(told.load(Ordering::SeqCst), Ordering::SeqCst);
        Ok(LOGIN)
    })
    .await;
    assert_eq!(outcome, Outcome::Unlocked);
    assert!(fetched_after_told.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_password_is_not_fetched_when_there_is_nothing_to_open() {
    let rig = rig("not-fetched", None).await;
    let outcome = hand_over_after(&rig.plan(), || -> Result<&str, Outcome> {
        panic!("there is no keyring: the password is not needed")
    })
    .await;
    assert_eq!(outcome, Outcome::NoKeyring);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_that_cannot_be_read_is_a_failure_after_the_keyring_was_asked() {
    let rig = rig("unreadable", Some(SlotKind::Login)).await;
    let outcome = hand_over_after(&rig.plan(), || -> Result<&str, Outcome> {
        Err(Outcome::Failed("no password was given".into()))
    })
    .await;
    assert_eq!(outcome, Outcome::Failed("no password was given".into()));
    assert!(!rig.open());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_opens_nothing_and_says_so() {
    let rig = rig("wrong", Some(SlotKind::Login)).await;
    assert_eq!(hand_over("not it", &rig.plan()).await, Outcome::NotOpened);
    assert!(!rig.open());
    // The keyring has a way in for the login: it kept the password to mend it.
    assert!(rig.shared.with(|state, now| state.login_changed(now)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keyring_with_no_way_in_for_the_login_keeps_nothing() {
    let rig = rig("own", Some(SlotKind::Own)).await;
    assert_eq!(hand_over("not it", &rig.plan()).await, Outcome::NotOpened);
    assert!(!rig.shared.with(|state, now| state.login_changed(now)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_with_no_keyring_is_left_alone_and_nothing_is_started() {
    let rig = rig("none", None).await;
    assert_eq!(hand_over(LOGIN, &rig.plan()).await, Outcome::NoKeyring);
    // Nor with no place to look.
    let nowhere = Plan {
        folder: None,
        ..rig.plan()
    };
    assert_eq!(hand_over(LOGIN, &nowhere).await, Outcome::NoKeyring);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_bus_it_waits_a_little_and_gives_up() {
    let rig = rig("nobus", Some(SlotKind::Login)).await;
    let plan = Plan {
        address: Some("unix:path=/nonexistent/bus".into()),
        wait: Duration::from_millis(300),
        ..rig.plan()
    };
    assert_eq!(hand_over(LOGIN, &plan).await, Outcome::NoBus);
    let none = Plan {
        address: None,
        ..rig.plan()
    };
    assert_eq!(hand_over(LOGIN, &none).await, Outcome::NoBus);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bus_that_comes_a_moment_later_is_waited_for() {
    let folder =
        std::env::temp_dir().join(format!("sysdeck-keyring-login-late-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let socket = folder.join("bus");
    let address = format!("unix:path={}", socket.display());
    let late = socket.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        fs::write(late, b"").unwrap();
    });
    assert!(bus::wait_for(&address, Duration::from_secs(5)).await);
    assert!(!bus::wait_for("unix:abstract=x", Duration::from_secs(1)).await);
    assert!(!bus::wait_for("not an address", Duration::from_secs(1)).await);
    let _ = fs::remove_dir_all(&folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_not_there_is_a_failure_that_is_said() {
    let bus = PrivateBus::start();
    let folder =
        std::env::temp_dir().join(format!("sysdeck-keyring-login-gone-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("main.vault"), b"x").unwrap();
    let plan = Plan {
        folder: Some(folder.clone()),
        address: Some(bus.address().to_owned()),
        wait: Duration::from_secs(1),
    };
    let outcome = hand_over(LOGIN, &plan).await;
    assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
    let _ = fs::remove_dir_all(&folder);
}

#[test]
fn the_keyring_is_a_file_and_not_a_folder_or_a_link() {
    let folder =
        std::env::temp_dir().join(format!("sysdeck-keyring-login-file-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    assert!(!has_keyring(&folder));
    fs::create_dir(folder.join("main.vault")).unwrap();
    assert!(!has_keyring(&folder));
    fs::remove_dir(folder.join("main.vault")).unwrap();
    fs::write(folder.join("real"), b"x").unwrap();
    std::os::unix::fs::symlink(folder.join("real"), folder.join("main.vault")).unwrap();
    assert!(!has_keyring(&folder), "a link is not followed");
    fs::remove_file(folder.join("main.vault")).unwrap();
    fs::write(folder.join("main.vault"), b"x").unwrap();
    assert!(has_keyring(&folder));
    let _ = fs::remove_dir_all(&folder);
}

#[test]
fn the_bus_is_in_the_runtime_folder_when_that_is_named_in_full() {
    assert_eq!(
        address_of(Some("/run/user/1000".into())).as_deref(),
        Some("unix:path=/run/user/1000/bus")
    );
    assert_eq!(address_of(Some("relative".into())), None);
    assert_eq!(address_of(None), None);
}

#[test]
fn what_is_said_has_no_password_and_tells_what_is_fine() {
    for outcome in [
        Outcome::Unlocked,
        Outcome::NoKeyring,
        Outcome::NoBus,
        Outcome::NotOpened,
        Outcome::Failed("why".into()),
    ] {
        assert!(!outcome.say().contains(LOGIN));
    }
    assert!(Outcome::Unlocked.is_fine() && Outcome::NoKeyring.is_fine());
    assert!(!Outcome::NoBus.is_fine() && !Outcome::NotOpened.is_fine());
    assert!(!Outcome::Failed(String::new()).is_fine());
}

#[test]
fn each_outcome_says_what_it_is_in_words() {
    assert_eq!(Outcome::Unlocked.say(), "the keyring is open");
    assert_eq!(Outcome::NoKeyring.say(), "there is no keyring");
    assert!(Outcome::NoBus.say().contains("bus"));
    assert!(Outcome::NotOpened.say().contains("did not open"));
    assert!(Outcome::Failed("why".into()).say().contains("why"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_with_no_vault_says_there_is_none_and_a_wrong_password_says_it_did_not_open() {
    let rig = rig("direct", None).await;
    assert_eq!(
        bus::unlock(rig.bus.address(), LOGIN).await,
        Err(Failure::NoKeyring)
    );
    let rig = self::rig("direct-wrong", Some(SlotKind::Login)).await;
    assert_eq!(
        bus::unlock(rig.bus.address(), "not it").await,
        Err(Failure::NotOpened)
    );
    assert_eq!(bus::unlock(rig.bus.address(), LOGIN).await, Ok(()));
}
