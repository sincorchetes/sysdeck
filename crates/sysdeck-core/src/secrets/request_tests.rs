//! A request of NetworkManager becoming a question, and the answer going back.

use std::{collections::HashMap, time::Duration};

use super::{
    tests::{INTERACTIVE, error_name, rig},
    *,
};

#[tokio::test]
async fn a_request_becomes_a_question_and_the_answer_goes_back_as_networkmanager_wants_it() {
    let mut rig = rig(4).await;
    let call = rig.ask("vpn", &["password", "x-vpn-message:Enter it"], INTERACTIVE);
    let question = rig.question().await;
    assert_eq!(question.connection, "work");
    assert_eq!(question.setting, "vpn");
    assert_eq!(question.fields, ["password"]);
    assert_eq!(question.message.as_deref(), Some("Enter it"));
    question.answer(vec!["hunter2".into()]);
    let reply = call.await.unwrap().unwrap();
    let secrets =
        HashMap::<String, String>::try_from(reply["vpn"]["secrets"].try_clone().unwrap()).unwrap();
    assert_eq!(secrets["password"], "hunter2");
}

#[tokio::test]
async fn a_wifi_key_is_answered_as_a_property_of_its_section() {
    let mut rig = rig(4).await;
    let call = rig.ask("802-11-wireless-security", &[], INTERACTIVE);
    let question = rig.question().await;
    assert_eq!(question.fields, ["psk"]);
    question.answer(vec!["hunter2hunter2".into()]);
    let reply = call.await.unwrap().unwrap();
    let psk: &str = reply["802-11-wireless-security"]["psk"]
        .downcast_ref()
        .unwrap();
    assert_eq!(psk, "hunter2hunter2");
}

#[tokio::test]
async fn a_refusal_reaches_networkmanager_as_the_user_canceling() {
    let mut rig = rig(4).await;
    let call = rig.ask("vpn", &[], INTERACTIVE);
    rig.question().await.refuse();
    let error = call.await.unwrap().unwrap_err();
    assert!(
        error_name(&error).ends_with("SecretAgent.Error.UserCanceled"),
        "{error:?}"
    );
}

#[tokio::test]
async fn an_answer_with_the_wrong_number_of_values_is_a_refusal() {
    let mut rig = rig(4).await;
    for values in [vec![], vec![Typed::of("a"), Typed::of("b")]] {
        let call = rig.ask("vpn", &[], INTERACTIVE);
        rig.question().await.answer(values);
        assert!(call.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn nobody_is_asked_when_the_user_may_not_be_or_the_section_is_not_one_it_answers() {
    let mut rig = rig(4).await;
    for (setting, flags) in [("vpn", 0), ("gsm", INTERACTIVE), ("vpn", 6)] {
        let error = rig.ask(setting, &[], flags).await.unwrap().unwrap_err();
        assert!(
            error_name(&error).ends_with("SecretAgent.Error.NoSecrets"),
            "{setting} {flags}"
        );
    }
    assert!(rig.questions.try_recv().is_err(), "no question was made");
}

#[tokio::test]
async fn with_no_room_for_another_question_the_request_is_not_taken() {
    let mut rig = rig(1).await;
    let first = rig.ask("vpn", &[], INTERACTIVE);
    while rig.questions.is_empty() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let error = rig.ask("vpn", &[], INTERACTIVE).await.unwrap().unwrap_err();
    assert!(
        error_name(&error).ends_with("SecretAgent.Error.NoSecrets"),
        "{error:?}"
    );
    rig.question().await.refuse();
    assert!(first.await.unwrap().is_err());
}

#[tokio::test]
async fn a_request_networkmanager_gives_up_is_marked_so_it_is_no_use_answering() {
    let mut rig = rig(4).await;
    let call = rig.ask("vpn", &[], INTERACTIVE);
    let question = rig.question().await;
    assert!(!question.is_cancelled());
    let path = zbus::ObjectPath::try_from("/org/freedesktop/NetworkManager/Settings/1").unwrap();
    rig.proxy()
        .await
        .call::<_, _, ()>("CancelGetSecrets", &(path, "vpn"))
        .await
        .unwrap();
    assert!(question.is_cancelled());
    question.refuse();
    assert!(call.await.unwrap().is_err());
}

#[tokio::test]
async fn a_connection_that_is_not_networkmanager_is_refused_and_nobody_is_asked() {
    let mut rig = rig(4).await;
    let stranger = rig.stranger.clone();
    let error = rig
        .ask_from(&stranger, "vpn", &["password"], INTERACTIVE)
        .await
        .unwrap()
        .unwrap_err();
    assert!(
        matches!(&error, zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::AccessDenied(_))),
        "{error:?}"
    );
    assert!(rig.questions.try_recv().is_err(), "no question was made");
}

#[tokio::test]
async fn giving_up_on_one_request_leaves_the_others_and_an_answered_one_is_forgotten() {
    let mut rig = rig(4).await;
    let nm = rig.caller.clone();
    let first = rig.ask_of(
        &nm,
        "/org/freedesktop/NetworkManager/Settings/1",
        "vpn",
        &[],
        1,
    );
    let one = rig.question().await;
    let second = rig.ask_of(
        &nm,
        "/org/freedesktop/NetworkManager/Settings/2",
        "vpn",
        &[],
        1,
    );
    let two = rig.question().await;
    let third = rig.ask_of(
        &nm,
        "/org/freedesktop/NetworkManager/Settings/3",
        "vpn",
        &[],
        1,
    );
    let three = rig.question().await;
    // The first is answered, and so no longer waits.
    one.refuse();
    assert!(first.await.unwrap().is_err());
    let rig = &rig;
    let cancel = move |at: &'static str| {
        let path = zbus::ObjectPath::try_from(at).unwrap();
        async move {
            rig.proxy()
                .await
                .call::<_, _, ()>("CancelGetSecrets", &(path, "vpn"))
                .await
                .unwrap();
        }
    };
    cancel("/org/freedesktop/NetworkManager/Settings/2").await;
    assert!(two.is_cancelled(), "the request given up on is marked");
    assert!(
        !three.is_cancelled(),
        "another one of the same setting is not"
    );
    cancel("/org/freedesktop/NetworkManager/Settings/3").await;
    assert!(
        three.is_cancelled(),
        "one asked after an answered one is still found"
    );
    two.refuse();
    three.refuse();
    assert!(second.await.unwrap().is_err() && third.await.unwrap().is_err());
}

#[tokio::test]
async fn only_networkmanager_gives_up_on_a_request() {
    let mut rig = rig(4).await;
    let call = rig.ask("vpn", &[], INTERACTIVE);
    let question = rig.question().await;
    let path = zbus::ObjectPath::try_from("/org/freedesktop/NetworkManager/Settings/1").unwrap();
    let stranger = rig.stranger.clone();
    let refused = rig
        .proxy_from(&stranger)
        .await
        .call::<_, _, ()>("CancelGetSecrets", &(path, "vpn"))
        .await
        .unwrap_err();
    assert!(
        matches!(&refused, zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::AccessDenied(_))),
        "{refused:?}"
    );
    assert!(!question.is_cancelled());
    question.refuse();
    assert!(call.await.unwrap().is_err());
}
