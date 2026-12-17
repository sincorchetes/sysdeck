//! `AddMany`, over the bus: all or none, in one write.

use std::collections::{BTreeMap, HashMap};

use sysdeck_core::keyring::batch::{self, Item};
use zeroize::Zeroizing;

use super::tests::{Fixture, create, error_name, fixture};
use super::*;
use crate::pipe;

fn item(kind: &str, name: &str, secret: &str) -> Item {
    Item {
        kind: kind.into(),
        name: name.into(),
        attributes: BTreeMap::from([("username".to_owned(), "ana".to_owned())]),
        secret: Zeroizing::new(secret.into()),
        notes: Zeroizing::new("a note".into()),
        replaces: None,
    }
}

fn sent(items: &[Item]) -> OwnedFd {
    pipe::stream(batch::encode(items).unwrap()).unwrap().into()
}

async fn add_many(fixture: &Fixture, items: &[Item]) -> zbus::Result<(u32, u32)> {
    fixture.client.call("AddMany", &(sent(items),)).await
}

fn names(fixture: &Fixture) -> Vec<String> {
    fixture.shared.with(|state, _| {
        let mut names: Vec<String> = state
            .list()
            .unwrap()
            .into_iter()
            .map(|row| row.name)
            .collect();
        names.sort();
        names
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn many_entries_are_added_in_one_go() {
    let fixture = fixture("many").await;
    create(&fixture).await;
    let items = [
        item("password", "a", "one"),
        item("totp", "b (code)", "JBSWY3DPEHPK3PXP"),
        item("secret", "c", "three"),
    ];
    assert_eq!(add_many(&fixture, &items).await.unwrap(), (3, 0));
    assert_eq!(names(&fixture), ["a", "b (code)", "c"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_entry_that_is_asked_to_be_replaced_keeps_its_kind_and_gets_what_is_new() {
    let fixture = fixture("replace").await;
    create(&fixture).await;
    let id: String = fixture
        .client
        .call(
            "Add",
            &(
                "password",
                "old",
                HashMap::<String, String>::new(),
                super::tests::fd("before"),
                super::tests::fd(""),
            ),
        )
        .await
        .unwrap();
    let mut replacing = item("secret", "new name", "after");
    replacing.replaces = Some(id.clone());
    assert_eq!(add_many(&fixture, &[replacing]).await.unwrap(), (0, 1));
    assert_eq!(names(&fixture), ["new name"]);
    let secret: OwnedFd = fixture.client.call("GetSecret", &(id,)).await.unwrap();
    assert_eq!(pipe::take(secret.into()).unwrap().as_str(), "after");
    let kind = fixture
        .shared
        .with(|state, _| state.list().unwrap()[0].kind);
    assert_eq!(kind, sysdeck_vault::Kind::Password, "its kind stays");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_is_refused_stops_all_of_them() {
    let fixture = fixture("none").await;
    create(&fixture).await;
    let mut missing = item("password", "c", "x");
    missing.replaces = Some("f".repeat(32));
    let refused = [
        vec![item("password", "a", "x"), item("nonsense", "b", "x")],
        vec![item("password", "a", "x"), item("network", "b", "x")],
        vec![item("password", "a", "x"), item("password", "", "x")],
        vec![item("password", "a", "x"), item("totp", "t", "not a code")],
        vec![item("password", "a", "x"), missing],
    ];
    for items in refused {
        let error = add_many(&fixture, &items).await.unwrap_err();
        assert!(
            error_name(&error).ends_with("Invalid") || error_name(&error).ends_with("Missing"),
            "{error:?}"
        );
        assert!(names(&fixture).is_empty(), "nothing of {items:?} was kept");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_batch_is_refused_and_a_locked_keyring_does_not_take_one() {
    let fixture = fixture("bad").await;
    let junk: OwnedFd = pipe::stream(Zeroizing::new(b"not json".to_vec()))
        .unwrap()
        .into();
    create(&fixture).await;
    let error = fixture
        .client
        .call::<_, _, (u32, u32)>("AddMany", &(junk,))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Invalid"), "{error:?}");
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let error = add_many(&fixture, &[item("password", "a", "x")])
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Locked"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_batch_that_fills_the_vault_is_taken_and_one_more_is_not() {
    let fixture = fixture("full").await;
    create(&fixture).await;
    let items: Vec<Item> = (0..4096)
        .map(|n| item("password", &format!("e{n}"), "p"))
        .collect();
    assert_eq!(add_many(&fixture, &items).await.unwrap(), (4096, 0));
    let error = add_many(&fixture, &[item("password", "one more", "p")])
        .await
        .unwrap_err();
    assert!(!error_name(&error).is_empty());
    assert_eq!(names(&fixture).len(), 4096);
}
