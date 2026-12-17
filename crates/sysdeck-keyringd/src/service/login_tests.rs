//! The ways of opening the vault with the password of the login, over the bus.

use futures_util::StreamExt;

use super::tests::{PASSWORD, create, error_name, fd, fixture};

const LOGIN: &str = "the password of the login";

#[tokio::test(flavor = "multi_thread")]
async fn a_vault_made_for_the_login_has_that_way_in_and_opens_with_it() {
    let fixture = fixture("login-made").await;
    fixture
        .client
        .call::<_, _, ()>("CreateWithSlot", &("login", fd(LOGIN)))
        .await
        .unwrap();
    let slots: Vec<String> = fixture.client.call("Slots", &()).await.unwrap();
    assert_eq!(slots, ["login"]);
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let mut unlocked = fixture.client.receive_signal("Unlocked").await.unwrap();
    fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(fd(LOGIN),))
        .await
        .unwrap();
    assert!(unlocked.next().await.is_some());
    let status: (bool, bool) = fixture.client.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slot_of_a_kind_that_is_not_one_is_refused() {
    let fixture = fixture("login-bad").await;
    let error = fixture
        .client
        .call::<_, _, ()>("CreateWithSlot", &("root", fd(LOGIN)))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Invalid"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_vault_or_a_wrong_password_it_says_so_and_stays_locked() {
    let fixture = fixture("login-none").await;
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(fd(LOGIN),))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("NoVault"), "{error:?}");
    create(&fixture).await;
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(fd("not it"),))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Password"), "{error:?}");
    let status: (bool, bool) = fixture.client.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_vault_says_nothing_new_when_the_login_asks_again() {
    let fixture = fixture("login-open").await;
    create(&fixture).await;
    let mut unlocked = fixture.client.receive_signal("Unlocked").await.unwrap();
    fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(fd("whatever"),))
        .await
        .unwrap();
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    fixture
        .client
        .call::<_, _, ()>("Unlock", &(fd(PASSWORD),))
        .await
        .unwrap();
    // The one signal is that of the unlock, not of the call that found it open.
    assert!(unlocked.next().await.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_login_way_in_is_added_changed_and_taken_away_and_not_the_last_one() {
    let fixture = fixture("login-slot").await;
    create(&fixture).await;
    fixture
        .client
        .call::<_, _, ()>("SetLoginSlot", &(fd(LOGIN),))
        .await
        .unwrap();
    let slots: Vec<String> = fixture.client.call("Slots", &()).await.unwrap();
    assert_eq!(slots, ["own", "login"]);
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(fd(LOGIN),))
        .await
        .unwrap();
    fixture
        .client
        .call::<_, _, ()>("RemoveLoginSlot", &())
        .await
        .unwrap();
    let slots: Vec<String> = fixture.client.call("Slots", &()).await.unwrap();
    assert_eq!(slots, ["own"]);
    let error = fixture
        .client
        .call::<_, _, ()>("RemoveLoginSlot", &())
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Missing"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_only_way_in_cannot_be_taken_away() {
    let fixture = fixture("login-last").await;
    fixture
        .client
        .call::<_, _, ()>("CreateWithSlot", &("login", fd(LOGIN)))
        .await
        .unwrap();
    let error = fixture
        .client
        .call::<_, _, ()>("RemoveLoginSlot", &())
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("LastSlot"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_vault_gets_no_new_way_in() {
    let fixture = fixture("login-locked").await;
    create(&fixture).await;
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let error = fixture
        .client
        .call::<_, _, ()>("SetLoginSlot", &(fd(LOGIN),))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Locked"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_kind_of_way_in_can_be_the_first() {
    for slot in ["own", "login", "recovery"] {
        let fixture = fixture(&format!("login-kind-{slot}")).await;
        fixture
            .client
            .call::<_, _, ()>("CreateWithSlot", &(slot, fd(LOGIN)))
            .await
            .unwrap();
        let slots: Vec<String> = fixture.client.call("Slots", &()).await.unwrap();
        assert_eq!(slots, [slot]);
    }
}
