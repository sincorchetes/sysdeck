//! What a save refused for a changed file leaves behind: only `Unsaved` gives it, to owners, and
//! the methods of `org.sysdeck.Keyring1` go on serving what the file had.

use std::{collections::HashMap, sync::Arc, time::Instant};

use futures_util::future::BoxFuture;
use sysdeck_vault::{Kind, crypto::Params};
use zbus::Proxy;
use zeroize::Zeroizing;

use crate::{
    owners::{Denied, Owners},
    service::tests::{
        Fixture, PASSWORD, add, create, error_name, fd, fixture, fixture_with, read_all,
    },
    service::{NAME, PATH},
    state::{Fields, State},
};

const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};
const UNSAVED: &str = "org.sysdeck.Keyring1.Unsaved";

type Rows = Vec<(String, String, String, HashMap<String, String>)>;

async fn unsaved(fixture: &Fixture) -> Proxy<'static> {
    let connection = fixture.client.connection();
    Proxy::new(connection, NAME, PATH, UNSAVED).await.unwrap()
}

async fn names(proxy: &Proxy<'_>) -> Vec<String> {
    let rows: Rows = proxy.call("List", &()).await.unwrap();
    rows.into_iter().map(|row| row.2).collect()
}

/// Another service of the same user unlocks the vault and saves an entry: the file is not what
/// the service under test read.
fn another_service_saves(fixture: &Fixture) {
    let now = Instant::now();
    let mut other = State::in_folder(&fixture.folder)
        .unwrap()
        .with_params(LIGHT);
    other.unlock(PASSWORD.as_bytes(), now).unwrap();
    let theirs = Fields {
        name: "theirs".into(),
        attributes: Default::default(),
        secret: Zeroizing::new("x".into()),
        notes: Zeroizing::new(String::new()),
    };
    other.add(Kind::Password, theirs, 1, now).unwrap();
}

/// A vault with `base`, a second service that saved after it was read, and a refused `yours`.
async fn refused(label: &str) -> (Fixture, String) {
    let fixture = fixture(label).await;
    create(&fixture).await;
    add(&fixture, "password", "base", "s3cret").await;
    another_service_saves(&fixture);
    let attributes = HashMap::<String, String>::new();
    let call = fixture
        .client
        .call::<_, _, String>(
            "Add",
            &("password", "yours", attributes, fd("mine"), fd("")),
        )
        .await;
    assert!(call.unwrap_err().to_string().contains("Changed"));
    let id = fixture
        .shared
        .with(|state, _| state.list_unsaved())
        .unwrap()
        .into_iter()
        .find(|item| item.name == "yours")
        .unwrap()
        .id;
    (fixture, id)
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_pending_until_a_save_is_refused() {
    let fixture = fixture("unsaved-none").await;
    create(&fixture).await;
    let proxy = unsaved(&fixture).await;
    assert!(!proxy.call::<_, _, bool>("Pending", &()).await.unwrap());
    let listing = proxy.call::<_, _, Rows>("List", &()).await;
    assert_eq!(
        error_name(&listing.unwrap_err()).rsplit('.').next(),
        Some("Missing")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_save_is_pending_and_the_export_can_read_it() {
    let (fixture, id) = refused("unsaved-read").await;
    let proxy = unsaved(&fixture).await;
    assert!(proxy.call::<_, _, bool>("Pending", &()).await.unwrap());
    assert_eq!(names(&proxy).await, ["base", "yours"]);
    let secret: zbus::OwnedFd = proxy.call("GetSecret", &(&id,)).await.unwrap();
    assert_eq!(read_all(secret), "mine");
    let notes: zbus::OwnedFd = proxy.call("GetNotes", &(&id,)).await.unwrap();
    assert_eq!(read_all(notes), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_methods_of_the_keyring_go_on_serving_what_the_file_had() {
    let (fixture, id) = refused("unsaved-served").await;
    let rows: Rows = fixture.client.call("List", &()).await.unwrap();
    let served: Vec<_> = rows.iter().map(|row| row.2.as_str()).collect();
    assert_eq!(served, ["base"]);
    for method in ["GetSecret", "GetNotes"] {
        let read = fixture
            .client
            .call::<_, _, zbus::OwnedFd>(method, &(&id,))
            .await;
        let name = error_name(&read.unwrap_err());
        assert_eq!(name.rsplit('.').next(), Some("Missing"), "{method}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_kept_apart_goes_with_the_lock_and_does_not_come_back() {
    let (fixture, _) = refused("unsaved-lock").await;
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let proxy = unsaved(&fixture).await;
    assert!(!proxy.call::<_, _, bool>("Pending", &()).await.unwrap());
    let listing = proxy.call::<_, _, Rows>("List", &()).await;
    assert_eq!(
        error_name(&listing.unwrap_err()).rsplit('.').next(),
        Some("Locked")
    );
    fixture
        .client
        .call::<_, _, ()>("Unlock", &(fd(PASSWORD),))
        .await
        .unwrap();
    assert!(!proxy.call::<_, _, bool>("Pending", &()).await.unwrap());
    // The file has what the other service saved, and what was refused is gone.
    let rows: Rows = fixture.client.call("List", &()).await.unwrap();
    let served: Vec<_> = rows.iter().map(|row| row.2.as_str()).collect();
    assert_eq!(served, ["base", "theirs"]);
}

struct Nobody;

impl Owners for Nobody {
    fn check(&self, _sender: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Err(Denied::NotOwner("/home/user/python3".into())) })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_no_owner_is_given_nothing_of_it() {
    let fixture = fixture_with("unsaved-owners", Arc::new(Nobody)).await;
    fixture
        .shared
        .with(|state, now| state.create(PASSWORD.as_bytes(), now))
        .unwrap();
    let proxy = unsaved(&fixture).await;
    let pending = proxy.call::<_, _, bool>("Pending", &()).await;
    assert_eq!(
        error_name(&pending.unwrap_err()).rsplit('.').next(),
        Some("NotOwner")
    );
    let listing = proxy.call::<_, _, Rows>("List", &()).await;
    assert_eq!(
        error_name(&listing.unwrap_err()).rsplit('.').next(),
        Some("NotOwner")
    );
    for method in ["GetSecret", "GetNotes"] {
        let read = proxy.call::<_, _, zbus::OwnedFd>(method, &("any",)).await;
        let name = error_name(&read.unwrap_err());
        assert_eq!(name.rsplit('.').next(), Some("NotOwner"), "{method}");
    }
}
