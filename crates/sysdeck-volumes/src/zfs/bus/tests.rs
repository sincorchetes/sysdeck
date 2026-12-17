use std::sync::{Arc, Mutex};

use sysdeck_core::{
    wire::{ZFS_NAME, ZFS_PATH},
    zfs::Request,
};
use sysdeck_testutil::PrivateBus;
use zbus::{fdo, interface};

use super::*;

/// The words of every call to `Run`, and whether it was interactive.
type Calls = Arc<Mutex<Vec<(Vec<String>, bool)>>>;

struct FakeZfs {
    calls: Calls,
    fail: bool,
}

#[interface(name = "org.sysdeck.Zfs1")]
impl FakeZfs {
    async fn run(&self, fields: Vec<String>, interactive: bool) -> fdo::Result<Vec<String>> {
        self.calls.lock().unwrap().push((fields, interactive));
        if self.fail {
            return Err(fdo::Error::Failed("no way".into()));
        }
        Ok(vec![
            "pool\ttank\tONLINE\t100\t10\t7\tnone requested".into(),
            "dataset\ttank\t1\t9\tnone\t8\toff\t-\tno".into(),
        ])
    }

    /// What a request with a passphrase asks: the passphrase is read from the pipe, and is
    /// noted after the words, as the service would put it together.
    async fn run_with_secret(
        &self,
        mut fields: Vec<String>,
        secret: zbus::OwnedFd,
        interactive: bool,
    ) -> fdo::Result<Vec<String>> {
        let secret = sysdeck_core::zfs::Passphrase::from_pipe(secret.into())
            .ok_or_else(|| fdo::Error::InvalidArgs("no passphrase in the pipe".into()))?;
        fields.push(format!("<in the pipe: {}>", secret.expose()));
        self.run(fields, interactive).await
    }
}

struct Rig {
    _bus: PrivateBus,
    _service: zbus::Connection,
    bus: Bus,
    calls: Calls,
}

async fn rig(fail: bool) -> Rig {
    let private = PrivateBus::start();
    let calls = Calls::default();
    let service = private
        .builder()
        .name(ZFS_NAME)
        .serve_at(
            ZFS_PATH,
            FakeZfs {
                calls: calls.clone(),
                fail,
            },
        )
        .build()
        .await
        .unwrap();
    let bus = Bus::over(private.connect().await);
    Rig {
        _bus: private,
        _service: service,
        bus,
        calls,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_reading_may_ask_for_the_password_and_the_ones_after_it_may_not() {
    let rig = rig(false).await;
    let first = rig.bus.read().await.unwrap();
    rig.bus.read().await.unwrap();
    assert_eq!(first.listing.pools[0].name, "tank");
    assert_eq!(first.listing.datasets.len(), 1);
    assert!(first.blocks.0.is_empty(), "there is no UDisks2 on this bus");
    let calls = rig.calls.lock().unwrap();
    assert_eq!(
        *calls,
        [
            (vec!["list".to_owned()], true),
            (vec!["list".to_owned()], false)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_asked_is_sent_as_it_is_and_interactively() {
    let rig = rig(false).await;
    let request = Request::from_fields(&["destroy-snapshot", "tank/a@b", "5"]).unwrap();
    rig.bus.act(Action::Run(request)).await.unwrap();
    rig.bus.act(Action::Refresh).await.unwrap();
    let calls = rig.calls.lock().unwrap();
    assert_eq!(
        calls[0],
        (
            vec!["destroy-snapshot".to_owned(), "tank/a@b".into(), "5".into()],
            true
        )
    );
    assert_eq!(calls[1], (vec!["list".to_owned()], true));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_service_refuses_is_said() {
    let rig = rig(true).await;
    assert!(matches!(rig.bus.read().await, Err(Trouble::Other(text)) if text.contains("no way")));
    let request = Request::from_fields(&["list"]).unwrap();
    assert!(rig.bus.act(Action::Run(request)).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_service_the_trouble_is_that_it_is_not_there() {
    let private = PrivateBus::start();
    let bus = Bus::over(private.connect().await);
    assert_eq!(bus.read().await.unwrap_err(), Trouble::NoService);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scrub_going_on_is_working() {
    let rig = rig(false).await;
    let mut snapshot = rig.bus.read().await.unwrap();
    assert!(!rig.bus.working(&snapshot));
    snapshot.listing.pools[0].scan = "scrub in progress since today".into();
    assert!(rig.bus.working(&snapshot));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passphrase_goes_in_a_pipe_and_in_none_of_the_words() {
    let rig = rig(false).await;
    let secret = "a passphrase for the tab";
    let request = Request::from_fields(&["create-encrypted", "tank/vault", secret]).unwrap();
    rig.bus.act(Action::Run(request)).await.unwrap();
    let calls = rig.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let (words, interactive) = &calls[0];
    assert_eq!(words.len(), 3, "the words and the pipe, nothing more");
    assert_eq!(words[..2], ["create-encrypted", "tank/vault"]);
    // The fake puts together what the pipe held: it was there, and not in the message.
    assert_eq!(words[2], format!("<in the pipe: {secret}>"));
    assert!(*interactive);
}

/// The manager of systemd, as far as a restart goes: the names it was asked to restart.
struct FakeSystemd(Arc<Mutex<Vec<(String, String)>>>);

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeSystemd {
    fn restart_unit(&self, name: String, mode: String) -> zbus::OwnedObjectPath {
        self.0.lock().unwrap().push((name, mode));
        zbus::OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn mounting_everything_restarts_the_mount_unit_of_the_system() {
    let private = PrivateBus::start();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let _systemd = private
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at("/org/freedesktop/systemd1", FakeSystemd(asked.clone()))
        .build()
        .await
        .unwrap();
    let bus = Bus::over(private.connect().await);
    bus.act(Action::MountAll).await.unwrap();
    assert_eq!(
        *asked.lock().unwrap(),
        [("zfs-mount.service".to_owned(), "replace".to_owned())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn mounting_everything_without_systemd_says_so() {
    let private = PrivateBus::start();
    let bus = Bus::over(private.connect().await);
    assert!(bus.act(Action::MountAll).await.is_err());
}
