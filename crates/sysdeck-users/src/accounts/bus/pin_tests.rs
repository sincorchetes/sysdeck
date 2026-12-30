//! Deleting an account only if it is still the one the user confirmed.

use super::{
    tests::{fake, fake_with_polkit},
    *,
};

#[tokio::test]
async fn an_account_is_not_deleted_when_polkit_says_no() {
    let fake = fake_with_polkit(false, (false, true)).await;
    let result = fake
        .bus
        .act(Action::Delete {
            uid: 1001,
            name: "bob".into(),
            home: "/home/bob".into(),
            remove_files: true,
        })
        .await;
    assert!(result.is_err());
    assert!(fake.calls.lock().unwrap().is_empty(), "nothing deleted");
}

#[tokio::test]
async fn an_account_that_is_not_the_one_confirmed_any_more_is_not_deleted() {
    let fake = fake(false).await;
    // The number now belongs to another name, or to the same name with another home, or to no
    // account at all.
    for (uid, name, home) in [
        (1001, "carol", "/home/bob"),
        (1001, "bob", "/home/carol"),
        (4242, "bob", "/home/bob"),
    ] {
        let result = fake
            .bus
            .act(Action::Delete {
                uid,
                name: name.into(),
                home: home.into(),
                remove_files: true,
            })
            .await;
        assert!(
            matches!(&result, Err(Trouble::Other(why)) if why.contains("nothing was deleted")),
            "{uid} {name} {home}: {result:?}"
        );
    }
    assert!(
        fake.calls.lock().unwrap().is_empty(),
        "nothing reached the service"
    );
}
