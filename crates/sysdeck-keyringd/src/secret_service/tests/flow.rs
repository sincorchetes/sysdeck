//! What a program does once it is let in: store, look up, read, replace, change and delete.

use std::collections::HashMap;

use sysdeck_core::keyring::prompt::Verdict;
use sysdeck_vault::Kind;
use zbus::OwnedObjectPath;
use zeroize::Zeroizing;

use super::*;
use crate::state::Fields;

const SCHEMA: &str = "org.example.Mail";

async fn open(label: &str) -> Rig {
    rig(label, true, vec![Some(Verdict::Always); 2]).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_is_stored_looked_up_and_read_back() {
    let rig = open("roundtrip").await;
    let session = rig.open_session(&rig.client).await;
    let attributes = [("xdg:schema", SCHEMA), ("server", "imap.example.org")];
    let item = rig
        .store(
            &rig.client,
            &session,
            "Mail",
            &attributes,
            b"hunter2",
            false,
        )
        .await
        .unwrap();
    assert!(item.as_str().starts_with(&format!("{COLLECTION_PATH}/")));
    let found = rig
        .search(&rig.client, &[("server", "imap.example.org")])
        .await;
    assert_eq!(found.unwrap(), std::slice::from_ref(&item));
    let (value, content_type) = rig.secret(&rig.client, &item, &session).await.unwrap();
    assert_eq!(value, b"hunter2");
    assert_eq!(content_type, "text/plain");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_secret_is_in_the_vault_as_a_password_with_its_label() {
    let rig = open("vault").await;
    let session = rig.open_session(&rig.client).await;
    rig.store(
        &rig.client,
        &session,
        "Mail",
        &[("a:b", "c")],
        b"s3cret",
        false,
    )
    .await
    .unwrap();
    let held = rig.shared.with(|state, now| {
        let detail = state.shared_entries().unwrap().remove(0);
        (
            detail.item.kind,
            detail.item.name,
            state.secret(&detail.item.id, now).unwrap(),
        )
    });
    assert_eq!(held.0, Kind::Password);
    assert_eq!(held.1, "Mail");
    assert_eq!(held.2.as_str(), "s3cret");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_finds_what_matches_and_an_empty_one_finds_all() {
    let rig = open("search").await;
    let session = rig.open_session(&rig.client).await;
    let a = rig
        .store(&rig.client, &session, "A", &[("user", "ana")], b"1", false)
        .await
        .unwrap();
    let b = rig
        .store(&rig.client, &session, "B", &[("user", "bob")], b"2", false)
        .await
        .unwrap();
    assert_eq!(
        rig.search(&rig.client, &[("user", "bob")]).await.unwrap(),
        std::slice::from_ref(&b)
    );
    assert!(
        rig.search(&rig.client, &[("user", "eve")])
            .await
            .unwrap()
            .is_empty()
    );
    let mut all = rig.search(&rig.client, &[]).await.unwrap();
    all.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut both = vec![a, b];
    both.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    assert_eq!(all, both);
}

#[tokio::test(flavor = "multi_thread")]
async fn replace_puts_the_secret_in_the_item_with_the_same_attributes() {
    let rig = open("replace").await;
    let session = rig.open_session(&rig.client).await;
    let attributes = [("user", "ana")];
    let first = rig
        .store(&rig.client, &session, "A", &attributes, b"one", false)
        .await
        .unwrap();
    let second = rig
        .store(&rig.client, &session, "A", &attributes, b"two", false)
        .await
        .unwrap();
    assert_ne!(first, second, "without replace there are two");
    let third = rig
        .store(&rig.client, &session, "A2", &attributes, b"three", true)
        .await
        .unwrap();
    assert!(third == first || third == second);
    let (value, _) = rig.secret(&rig.client, &third, &session).await.unwrap();
    assert_eq!(value, b"three");
    let items = rig.search(&rig.client, &attributes).await.unwrap();
    assert_eq!(items.len(), 2);
    let other = rig
        .store(&rig.client, &session, "B", &[("user", "bob")], b"x", true)
        .await
        .unwrap();
    assert!(
        ![&first, &second].contains(&&other),
        "other attributes are another item"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_says_what_it_is_and_set_secret_changes_only_the_secret() {
    let rig = open("props").await;
    let session = rig.open_session(&rig.client).await;
    let attributes = [("xdg:schema", SCHEMA), ("user", "ana")];
    let item = rig
        .store(&rig.client, &session, "Mail", &attributes, b"old", false)
        .await
        .unwrap();
    // What an item says goes to a program that may read (IMP-05): it is let read first.
    rig.search(&rig.client, &[]).await.unwrap();
    let proxy = rig.proxy(&rig.client, item.as_str(), ITEM).await;
    assert_eq!(proxy.get_property::<String>("Label").await.unwrap(), "Mail");
    assert_eq!(proxy.get_property::<String>("Type").await.unwrap(), SCHEMA);
    assert!(!proxy.get_property::<bool>("Locked").await.unwrap());
    let said: HashMap<String, String> = proxy.get_property("Attributes").await.unwrap();
    assert_eq!(said["user"], "ana");
    assert_eq!(said["xdg:schema"], SCHEMA);
    let wire = (
        session.clone(),
        Vec::<u8>::new(),
        b"new".to_vec(),
        "text/plain",
    );
    proxy.call::<_, _, ()>("SetSecret", &(wire,)).await.unwrap();
    let (value, _) = rig.secret(&rig.client, &item, &session).await.unwrap();
    assert_eq!(value, b"new");
    assert_eq!(proxy.get_property::<String>("Label").await.unwrap(), "Mail");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_that_is_deleted_is_gone_from_the_vault_and_the_bus() {
    let rig = open("delete").await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    let proxy = rig.proxy(&rig.client, item.as_str(), ITEM).await;
    let prompt: OwnedObjectPath = proxy.call("Delete", &()).await.unwrap();
    assert_eq!(prompt.as_str(), "/");
    assert!(rig.search(&rig.client, &[]).await.unwrap().is_empty());
    assert!(
        rig.shared
            .with(|state, _| state.shared_entries().unwrap().is_empty())
    );
    let again = proxy.call::<_, _, OwnedObjectPath>("Delete", &()).await;
    assert!(again.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn get_secrets_gives_each_item_it_is_asked_for_and_leaves_out_what_is_not_there() {
    let rig = open("many").await;
    let session = rig.open_session(&rig.client).await;
    let a = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"one", false)
        .await
        .unwrap();
    let b = rig
        .store(&rig.client, &session, "B", &[("u", "b")], b"two", false)
        .await
        .unwrap();
    let nothing = format!("{COLLECTION_PATH}/{}", "0".repeat(32));
    let asked = vec![a.clone(), b.clone(), object(&nothing), object("/x")];
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    type Wire = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);
    let got: HashMap<OwnedObjectPath, Wire> = service
        .call("GetSecrets", &(asked, session.clone()))
        .await
        .unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[&a].2, b"one");
    assert_eq!(got[&b].2, b"two");
    assert_eq!(got[&a].0, session);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_panel_keeps_is_found_and_what_is_not_for_programs_is_not() {
    let rig = open("panel").await;
    let ids = rig.shared.with(|state, now| {
        let fields = |name: &str, secret: &str| Fields {
            name: name.to_owned(),
            attributes: [("user".to_owned(), "ana".to_owned())].into(),
            secret: Zeroizing::new(secret.to_owned()),
            notes: Zeroizing::default(),
        };
        let password = state.add(Kind::Password, fields("Site", "from-the-panel"), 1, now);
        let network = state.add(Kind::Network, fields("Wi-Fi", "{}"), 1, now);
        let code = fields("Code", "JBSWY3DPEHPK3PXP");
        state.add(Kind::Totp, code, 1, now).unwrap();
        (password.unwrap(), network.unwrap())
    });
    let session = rig.open_session(&rig.client).await;
    let found = rig.search(&rig.client, &[("user", "ana")]).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].as_str(), format!("{COLLECTION_PATH}/{}", ids.0));
    let (value, _) = rig.secret(&rig.client, &found[0], &session).await.unwrap();
    assert_eq!(value, b"from-the-panel");
    let network = object(&format!("{COLLECTION_PATH}/{}", ids.1));
    assert!(rig.secret(&rig.client, &network, &session).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_collection_lists_the_items_that_were_asked_for() {
    let rig = open("items").await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    rig.search(&rig.client, &[]).await.unwrap();
    let collection = rig.proxy(&rig.client, COLLECTION_PATH, COLLECTION).await;
    let items: Vec<OwnedObjectPath> = collection.get_property("Items").await.unwrap();
    assert_eq!(items, std::slice::from_ref(&item));
    assert!(!collection.get_property::<bool>("Locked").await.unwrap());
    let alias = rig.proxy(&rig.client, ALIAS_PATH, COLLECTION).await;
    let by_alias: Vec<OwnedObjectPath> = alias.get_property("Items").await.unwrap();
    assert_eq!(by_alias, std::slice::from_ref(&item));
    let found: Vec<OwnedObjectPath> = collection
        .call("SearchItems", &(HashMap::<String, String>::new(),))
        .await
        .unwrap();
    assert_eq!(found, [item]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_text_or_not_allowed_is_refused_and_nothing_is_kept() {
    let rig = open("refused").await;
    let session = rig.open_session(&rig.client).await;
    let name = |result: zbus::Result<OwnedObjectPath>| error_name(&result.unwrap_err());
    let bad = rig
        .store(
            &rig.client,
            &session,
            "A",
            &[("u", "a")],
            &[0xff, 0xfe],
            false,
        )
        .await;
    assert_eq!(name(bad), "org.freedesktop.DBus.Error.InvalidArgs");
    let big = vec![b'a'; sysdeck_core::keyring::pipe::MAX_SECRET + 1];
    let long = rig
        .store(&rig.client, &session, "A", &[("u", "a")], &big, false)
        .await;
    assert_eq!(name(long), "org.freedesktop.DBus.Error.InvalidArgs");
    let control = rig
        .store(&rig.client, &session, "A\n", &[("u", "a")], b"x", false)
        .await;
    assert_eq!(name(control), "org.freedesktop.DBus.Error.InvalidArgs");
    let wide = "v".repeat(1000);
    let attributes = [
        ("a", wide.as_str()),
        ("b", wide.as_str()),
        ("c", wide.as_str()),
    ];
    let wide = rig
        .store(&rig.client, &session, "A", &attributes, b"x", false)
        .await;
    assert_eq!(name(wide), "org.freedesktop.DBus.Error.InvalidArgs");
    assert!(
        rig.shared
            .with(|state, _| state.shared_entries().unwrap().is_empty())
    );
}
