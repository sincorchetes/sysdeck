//! `UnlockWithPrompt` over the bus, with a prompter inside that answers as the user would.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

use futures_util::StreamExt;
use sysdeck_core::keyring::prompt::{NAME as PROMPTER, PATH as PROMPTER_PATH};
use zbus::{Connection, OwnedFd, interface};

use super::tests::{PASSWORD, error_name, fixture};
use crate::{pipe, prompt::seated};

type Asked = Arc<Mutex<Vec<(String, HashMap<String, String>)>>>;

/// What the user types, in order; `None` is closing the question.
struct User {
    answers: Mutex<VecDeque<Option<&'static str>>>,
    asked: Asked,
}

#[interface(name = "org.sysdeck.KeyringPrompt1")]
impl User {
    fn ask(&self, kind: String, details: HashMap<String, String>) -> (bool, OwnedFd) {
        self.asked.lock().unwrap().push((kind, details));
        let answer = self.answers.lock().unwrap().pop_front().flatten();
        (
            answer.is_some(),
            pipe::give(answer.unwrap_or("")).unwrap().into(),
        )
    }
}

/// A prompter inside the fixture's keyring, answering with `answers`.
async fn the_user(
    fixture: &super::tests::Fixture,
    answers: Vec<Option<&'static str>>,
) -> (Connection, Asked) {
    let asked = Asked::default();
    let user = User {
        answers: Mutex::new(answers.into()),
        asked: asked.clone(),
    };
    let prompter = seated::seat(&fixture.prompter, user).await;
    (prompter, asked)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_box_on_the_bus_is_never_asked_for_the_password() {
    // N-01: whoever holds the name of the prompter on the bus is nobody to the keyring.
    let fixture = fixture("promptbus").await;
    let asked = Asked::default();
    let impostor = fixture._bus.connect().await;
    let user = User {
        answers: Mutex::new(vec![Some("planted")].into()),
        asked: asked.clone(),
    };
    impostor
        .object_server()
        .at(PROMPTER_PATH, user)
        .await
        .unwrap();
    impostor.request_name(PROMPTER).await.unwrap();
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("NoPrompter"), "{error:?}");
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_vault_the_user_is_asked_for_a_new_password_and_it_is_made() {
    let fixture = fixture("promptnew").await;
    let (_user, asked) = the_user(&fixture, vec![Some(PASSWORD)]).await;
    let mut unlocked = fixture.client.receive_signal("Unlocked").await.unwrap();
    fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap();
    assert!(unlocked.next().await.is_some());
    let status: (bool, bool) = fixture.client.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, true));
    assert_eq!(asked.lock().unwrap()[0].0, "create");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_asked_again_and_says_how_many_tries_are_left() {
    let fixture = fixture("promptwrong").await;
    super::tests::create(&fixture).await;
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let (_user, asked) = the_user(&fixture, vec![Some("nope"), Some(PASSWORD)]).await;
    fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap();
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].0, "unlock");
    assert!(asked[0].1.is_empty());
    assert_eq!(asked[1].1["attempts_left"], "4");
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_the_question_leaves_it_locked_and_says_so() {
    let fixture = fixture("promptclose").await;
    super::tests::create(&fixture).await;
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let (_user, _asked) = the_user(&fixture, vec![None]).await;
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Cancelled"), "{error:?}");
    let status: (bool, bool) = fixture.client.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_prompter_it_says_there_is_none() {
    let fixture = fixture("promptnone").await;
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("NoPrompter"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn too_many_wrong_passwords_are_refused_for_good() {
    let fixture = fixture("prompttoomany").await;
    super::tests::create(&fixture).await;
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let (_user, asked) = the_user(&fixture, vec![Some("1"); 6]).await;
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("TooManyTries"), "{error:?}");
    assert_eq!(asked.lock().unwrap().len(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_vault_is_not_asked_about() {
    let fixture = fixture("promptopen").await;
    super::tests::create(&fixture).await;
    let (_user, asked) = the_user(&fixture, vec![]).await;
    fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap();
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_box_is_told_when_the_password_of_the_login_changed() {
    let fixture = fixture("promptchanged").await;
    fixture
        .client
        .call::<_, _, ()>("CreateWithSlot", &("login", super::tests::fd(PASSWORD)))
        .await
        .unwrap();
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let new = "the new password of the login";
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(super::tests::fd(new),))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Password"), "{error:?}");
    let (_user, asked) = the_user(&fixture, vec![Some(PASSWORD), Some(new)]).await;
    fixture
        .client
        .call::<_, _, ()>("UnlockWithPrompt", &())
        .await
        .unwrap();
    assert_eq!(asked.lock().unwrap()[0].1["login_changed"], "1");
    // The prompter of the fixture is inside, so it is asked for the new
    // password once the vault opened, and the same one the login gave is written in the slot.
    // A prompter that did not come in is asked nothing (`a_box_on_the_bus_is_never_asked_for_the_password`).
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert_eq!(asked.lock().unwrap()[1].0, "login");
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    let error = fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(super::tests::fd(PASSWORD),))
        .await
        .unwrap_err();
    assert!(error_name(&error).ends_with("Password"), "{error:?}");
    fixture
        .client
        .call::<_, _, ()>("UnlockWithLogin", &(super::tests::fd(new),))
        .await
        .unwrap();
}
