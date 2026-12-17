//! The password of the login: a keyring made for it, and its way in added and taken away.

use super::tests::rig;
use super::*;
use crate::model::Vault;

fn create(login: bool) -> Command {
    Command::Create {
        password: Secret::new("the password of the login"),
        login,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keyring_made_for_the_login_says_it_opens_with_it() {
    let mut rig = rig("login-made").await;
    rig.state().await;
    let (done, snapshot) = rig.ask(create(true)).await;
    assert_eq!(done, Ok(Done::Created));
    assert!(snapshot.login_slot);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keyring_with_a_password_of_its_own_does_not_say_it() {
    let mut rig = rig("login-own").await;
    rig.state().await;
    let (_, snapshot) = rig.ask(create(false)).await;
    assert!(!snapshot.login_slot);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_login_way_in_is_added_and_then_taken_away() {
    let mut rig = rig("login-toggle").await;
    rig.made().await;
    let typed = Command::SetLoginSlot(Secret::new("the password of the login"));
    let (done, snapshot) = rig.ask(typed).await;
    assert_eq!(done, Ok(Done::LoginSlotSet));
    assert!(snapshot.login_slot);
    let (done, snapshot) = rig.ask(Command::RemoveLoginSlot).await;
    assert_eq!(done, Ok(Done::LoginSlotRemoved));
    assert!(!snapshot.login_slot);
    let (done, _) = rig.ask(Command::RemoveLoginSlot).await;
    assert_eq!(done, Err(Failure::Missing));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_only_way_in_is_not_taken_away() {
    let mut rig = rig("login-last").await;
    rig.state().await;
    let _ = rig.ask(create(true)).await;
    let (done, snapshot) = rig.ask(Command::RemoveLoginSlot).await;
    assert_eq!(done, Err(Failure::LastSlot));
    assert!(snapshot.login_slot);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_keyring_still_says_it_has_the_login_way_in() {
    let mut rig = rig("login-locked").await;
    rig.state().await;
    let _ = rig.ask(create(true)).await;
    let (_, snapshot) = rig.ask(Command::Lock).await;
    assert_eq!(snapshot.vault, Vault::Locked);
    assert!(snapshot.login_slot);
}
