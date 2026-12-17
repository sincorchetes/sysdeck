//! What is and is not served: the one algorithm, the one collection, and the name.

use zbus::OwnedObjectPath;

use super::*;

const NOT_SUPPORTED: &str = "org.freedesktop.DBus.Error.NotSupported";

#[tokio::test(flavor = "multi_thread")]
async fn only_the_plain_session_is_built_and_the_other_one_is_not_supported() {
    let rig = rig("algorithms", true, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    for algorithm in [
        "dh-ietf1024-sha256-aes128-cbc-pkcs7",
        "dh-ietf2048-sha256-aes256-cbc-pkcs7",
        "",
        "PLAIN",
    ] {
        let asked = service
            .call::<_, _, (OwnedValue, OwnedObjectPath)>(
                "OpenSession",
                &(algorithm, Value::from("")),
            )
            .await;
        assert_eq!(
            error_name(&asked.unwrap_err()),
            NOT_SUPPORTED,
            "{algorithm:?}"
        );
    }
    let (output, session): (OwnedValue, OwnedObjectPath) = service
        .call("OpenSession", &("plain", Value::from("")))
        .await
        .unwrap();
    assert_eq!(String::try_from(output).unwrap(), "");
    assert!(
        session
            .as_str()
            .starts_with("/org/freedesktop/secrets/session/s")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn there_is_one_collection_with_the_alias_default_and_it_cannot_be_changed() {
    let rig = rig("collections", true, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let default: OwnedObjectPath = service.call("ReadAlias", &("default",)).await.unwrap();
    assert_eq!(default.as_str(), COLLECTION_PATH);
    let other: OwnedObjectPath = service.call("ReadAlias", &("session",)).await.unwrap();
    assert_eq!(other.as_str(), "/");
    let collections: Vec<OwnedObjectPath> = service.get_property("Collections").await.unwrap();
    assert_eq!(collections, [object(COLLECTION_PATH)]);
    let made = service
        .call::<_, _, (OwnedObjectPath, OwnedObjectPath)>(
            "CreateCollection",
            &(HashMap::<String, OwnedValue>::new(), "default"),
        )
        .await;
    assert_eq!(error_name(&made.unwrap_err()), NOT_SUPPORTED);
    let set = service
        .call::<_, _, ()>("SetAlias", &("default", object(COLLECTION_PATH)))
        .await;
    assert_eq!(error_name(&set.unwrap_err()), NOT_SUPPORTED);
    let collection = rig.proxy(&rig.client, COLLECTION_PATH, COLLECTION).await;
    let deleted = collection
        .call::<_, _, OwnedObjectPath>("Delete", &())
        .await;
    assert_eq!(error_name(&deleted.unwrap_err()), NOT_SUPPORTED);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_keyring_that_has_the_name_keeps_it_and_nothing_is_served() {
    let rig = rig("taken", true, vec![]).await;
    let late = rig.bus.connect().await;
    let user = rig.user.clone();
    let claimed = serve(&late, rig.shared.clone(), user, rig.programs.clone()).await;
    assert_eq!(claimed.unwrap(), Claim::Taken);
    // The first one still answers, and the late connection serves nothing.
    rig.open_session(&rig.client).await;
    let owner = Proxy::new(
        &rig.client,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .await
    .unwrap();
    let holder: String = owner.call("GetNameOwner", &(NAME,)).await.unwrap();
    assert_eq!(holder, rig.server.unique_name().unwrap().to_string());
    assert!(
        late.object_server()
            .interface::<_, service::Service>(SERVICE_PATH)
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_free_is_taken_without_asking_to_replace() {
    let rig = rig("free", true, vec![]).await;
    let owner = Proxy::new(
        &rig.client,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .await
    .unwrap();
    let holder: String = owner.call("GetNameOwner", &(NAME,)).await.unwrap();
    assert_eq!(holder, rig.server.unique_name().unwrap().to_string());
}
