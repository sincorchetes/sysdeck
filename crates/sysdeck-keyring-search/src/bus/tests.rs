//! The box against the real keyring on a private bus: what it lists, and what it would copy.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use sysdeck_keyringd::{
    owners::Everyone,
    service::{NAME, PATH, Service},
    shared::Shared,
    state::{Fields, State},
};
use sysdeck_testutil::PrivateBus;
use sysdeck_vault::{Kind, crypto::Params};
use zbus::Connection;
use zeroize::Zeroizing;

use super::*;

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const PASSWORD: &str = "correct horse";

struct Rig {
    bus: PrivateBus,
    _server: Connection,
    folder: PathBuf,
    shared: Arc<Shared>,
}

impl Rig {
    /// The runtime folder of the bus of the test, where the door of the keyring is.
    fn runtime(&self) -> &std::path::Path {
        sysdeck_keyringd::door::testing::runtime_of(self.bus.address()).unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn rig(label: &str, vault: bool) -> Rig {
    let bus = PrivateBus::start();
    let folder =
        std::env::temp_dir().join(format!("sysdeck-search-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    if vault {
        shared
            .with(|state, now| state.create(PASSWORD.as_bytes(), now))
            .unwrap();
    }
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Service::new(shared.clone(), Arc::new(Everyone)))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    let runtime = sysdeck_keyringd::door::testing::runtime_of(bus.address()).unwrap();
    sysdeck_keyringd::door::testing::open(runtime, shared.clone(), Arc::new(Everyone)).unwrap();
    Rig {
        bus,
        _server: server,
        folder,
        shared,
    }
}

fn put(rig: &Rig, kind: Kind, name: &str, secret: &str, user: &str) -> String {
    let attributes = BTreeMap::from([("user".to_owned(), user.to_owned())]);
    let fields = Fields {
        name: name.into(),
        attributes,
        secret: Zeroizing::new(secret.into()),
        notes: Zeroizing::default(),
    };
    rig.shared
        .with(|state, now| state.add(kind, fields, 1, now))
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn it_lists_what_a_person_looks_up_and_not_the_passwords_of_networks() {
    let rig = rig("list", true).await;
    put(&rig, Kind::Password, "Bank", "s3cret", "ana");
    put(&rig, Kind::Network, "wifi", "psk", "");
    let session = rig.bus.connect().await;
    let (_, entries) = open(&session, rig.runtime(), || {}).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (entries[0].name.as_str(), entries[0].user.as_str()),
        ("Bank", "ana")
    );
    assert!(!entries[0].one_time);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_vault_it_says_so_and_a_closed_one_that_nobody_opens_is_not_opened() {
    let none = rig("none", false).await;
    let session = none.bus.connect().await;
    assert_eq!(
        open(&session, none.runtime(), || {}).await.err(),
        Some(Fail::NoVault)
    );

    let closed = rig("closed", true).await;
    closed.shared.lock();
    let session = closed.bus.connect().await;
    // There is no window of the keyring to ask in, and the answer is no.
    assert_eq!(
        open(&session, closed.runtime(), || {}).await.err(),
        Some(Fail::Locked)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_secret_comes_by_its_pipe_and_a_one_time_entry_gives_its_code() {
    let rig = rig("secret", true).await;
    let id = put(&rig, Kind::Password, "Bank", "s3cret", "ana");
    let code = put(&rig, Kind::Totp, "Mail", "JBSWY3DPEHPK3PXP", "");
    let session = rig.bus.connect().await;
    let (keyring, _) = open(&session, rig.runtime(), || {}).await.unwrap();
    assert_eq!(*secret(&keyring, &id, false).await.unwrap(), "s3cret");
    let now = secret(&keyring, &code, true).await.unwrap();
    assert!(
        now.len() == 6 && now.chars().all(|c| c.is_ascii_digit()),
        "{now:?}"
    );
    assert_eq!(
        secret(&keyring, "missing", false).await.err(),
        Some(Fail::Bus)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_chosen_ends_with_nothing_copied() {
    let rig = rig("quit", true).await;
    let session = rig.bus.connect().await;
    let (keyring, _) = open(&session, rig.runtime(), || {}).await.unwrap();
    let (acts, mut wanted) = tokio::sync::mpsc::unbounded_channel();
    acts.send(Act::Quit).unwrap();
    assert_eq!(act(&keyring, &mut wanted).await, Ok(()));
    drop(acts);
    assert_eq!(act(&keyring, &mut wanted).await, Ok(()));
}

#[test]
fn what_was_copied_stays_thirty_seconds() {
    assert_eq!(HOLD, Duration::from_secs(30));
}
