//! What an item and the collection say of themselves goes only to a program that may already read:
//! nobody is asked for it, and any other program is told empty values (IMP-05).

use super::*;

/// Everything an item and the collection say, as one caller reads it.
#[derive(Debug, Default, PartialEq)]
struct Told {
    label: String,
    attributes: HashMap<String, String>,
    schema: String,
    created: u64,
    modified: u64,
    items: Vec<OwnedObjectPath>,
}

async fn told(rig: &Rig, client: &Connection, item: &OwnedObjectPath) -> Told {
    let proxy = rig.proxy(client, item.as_str(), ITEM).await;
    let collection = rig.proxy(client, COLLECTION_PATH, COLLECTION).await;
    Told {
        label: proxy.get_property("Label").await.unwrap(),
        attributes: proxy.get_property("Attributes").await.unwrap(),
        schema: proxy.get_property("Type").await.unwrap(),
        created: proxy.get_property("Created").await.unwrap(),
        modified: proxy.get_property("Modified").await.unwrap(),
        items: collection.get_property("Items").await.unwrap(),
    }
}

/// `GetAll` of the item, which goes through the same getters.
async fn label_in_all(rig: &Rig, client: &Connection, item: &OwnedObjectPath) -> String {
    let properties = rig
        .proxy(client, item.as_str(), "org.freedesktop.DBus.Properties")
        .await;
    let all: HashMap<String, OwnedValue> = properties.call("GetAll", &(ITEM,)).await.unwrap();
    String::try_from(all["Label"].try_clone().unwrap()).unwrap()
}

/// One item kept by `secret-tool`, which may write and read always.
async fn kept(label: &str) -> (Rig, OwnedObjectPath) {
    let rig = rig(label, true, vec![Some(Verdict::Always); 2]).await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(
            &rig.client,
            &session,
            "Mail",
            &[("user", "ana")],
            b"1",
            false,
        )
        .await
        .unwrap();
    rig.search(&rig.client, &[]).await.unwrap();
    (rig, item)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_may_read_is_told_what_an_item_is() {
    let (rig, item) = kept("meta-reader").await;
    let told = told(&rig, &rig.client, &item).await;
    assert_eq!(told.label, "Mail");
    assert_eq!(told.attributes["user"], "ana");
    assert!(told.created > 0 && told.modified >= told.created);
    assert_eq!(told.items, std::slice::from_ref(&item));
    assert_eq!(label_in_all(&rig, &rig.client, &item).await, "Mail");
}

#[tokio::test(flavor = "multi_thread")]
async fn another_program_is_told_nothing_and_nobody_is_asked() {
    let (rig, item) = kept("meta-other").await;
    let other = rig.bus.connect().await;
    rig.programs.set(&other, "/usr/bin/other", "dd");
    assert_eq!(told(&rig, &other, &item).await, Told::default());
    assert_eq!(label_in_all(&rig, &other, &item).await, "");
    // One that cannot be told is told nothing either.
    let stranger = rig.bus.connect().await;
    assert_eq!(told(&rig, &stranger, &item).await, Told::default());
    // Whether the keyring is open is still said: a client needs it to know to unlock.
    let proxy = rig.proxy(&other, item.as_str(), ITEM).await;
    assert!(!proxy.get_property::<bool>("Locked").await.unwrap());
    assert_eq!(
        rig.user.asked.lock().unwrap().len(),
        2,
        "a property never asks"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn this_time_to_read_on_one_connection_shows_nothing_to_another() {
    let rig = rig(
        "meta-once",
        true,
        vec![Some(Verdict::Always), Some(Verdict::Once)],
    )
    .await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    rig.search(&rig.client, &[]).await.unwrap();
    let second = rig.bus.connect().await;
    rig.programs.set(&second, "/usr/bin/secret-tool", "aa");
    assert_eq!(told(&rig, &second, &item).await, Told::default());
    assert_eq!(told(&rig, &rig.client, &item).await.label, "A");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_let_only_write_is_told_nothing_of_what_it_kept() {
    let rig = rig("meta-write", true, vec![Some(Verdict::Always)]).await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    assert_eq!(told(&rig, &rig.client, &item).await, Told::default());
    assert_eq!(rig.user.asked.lock().unwrap().len(), 1);
}
