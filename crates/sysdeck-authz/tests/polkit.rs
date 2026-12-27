//! Integration test: `PolkitAuthorizer` against a fake polkit on a private bus.

use sysdeck_authz::{AuthError, Authorizer, Details, PolkitAuthorizer};
use sysdeck_testutil::{Asked, PrivateBus, serve_polkit, serve_polkit_with_details};

const ACTION: &str = "org.example.act";

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_caller_passes_and_polkit_is_asked_about_the_caller_and_the_action() {
    let bus = PrivateBus::start();
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let authorizer = PolkitAuthorizer::new(bus.connect().await);

    assert_eq!(authorizer.check(":1.77", ACTION, false).await, Ok(()));

    assert_eq!(
        *asked.lock().unwrap(),
        [Asked {
            subject_kind: "system-bus-name".into(),
            caller: ":1.77".into(),
            action: ACTION.into(),
            flags: 0,
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_interactive_question_lets_polkit_ask_the_user() {
    let bus = PrivateBus::start();
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let authorizer = PolkitAuthorizer::new(bus.connect().await);

    authorizer.check(":1.1", ACTION, false).await.unwrap();
    authorizer.check(":1.1", ACTION, true).await.unwrap();

    let flags: Vec<u32> = asked.lock().unwrap().iter().map(|a| a.flags).collect();
    assert_eq!(flags, [0, 1], "1 is AllowUserInteraction");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_that_could_authenticate_is_told_so() {
    let bus = PrivateBus::start();
    let (_polkit, _asked) = serve_polkit(&bus, (false, true)).await;
    let authorizer = PolkitAuthorizer::new(bus.connect().await);

    let answer = authorizer.check(":1.1", ACTION, false).await;

    assert_eq!(answer, Err(AuthError::AuthenticationRequired));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_caller_is_not_authorized() {
    let bus = PrivateBus::start();
    let (_polkit, _asked) = serve_polkit(&bus, (false, false)).await;
    let authorizer = PolkitAuthorizer::new(bus.connect().await);

    let answer = authorizer.check(":1.1", ACTION, true).await;

    assert_eq!(answer, Err(AuthError::NotAuthorized));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_polkit_the_answer_is_a_failure_that_refuses() {
    let bus = PrivateBus::start();
    let authorizer = PolkitAuthorizer::new(bus.connect().await);

    let answer = authorizer.check(":1.1", ACTION, false).await;

    assert!(matches!(answer, Err(AuthError::Failed(_))), "{answer:?}");
}

fn about_a_signal() -> Details {
    Details::none().with("pid", 4242).with("signal", "SIGTERM")
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_request_is_about_reaches_polkit_with_the_question() {
    let bus = PrivateBus::start();
    let (_polkit, asked, details) = serve_polkit_with_details(&bus, (true, false), true).await;
    let authorizer = PolkitAuthorizer::new(bus.connect().await);

    let answer = authorizer
        .check_for(":1.7", ACTION, &about_a_signal(), true)
        .await;

    assert_eq!(answer, Ok(()));
    assert_eq!(asked.lock().unwrap().len(), 1, "asked once");
    assert_eq!(
        *details.lock().unwrap(),
        [vec![
            ("pid".to_owned(), "4242".to_owned()),
            ("signal".to_owned(), "SIGTERM".to_owned()),
        ]]
    );
    // The plain question says nothing about it.
    authorizer.check(":1.7", ACTION, false).await.unwrap();
    assert_eq!(details.lock().unwrap()[1], []);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_polkit_that_does_not_take_details_from_us_is_asked_again_without_them() {
    let bus = PrivateBus::start();
    let (_polkit, asked, details) = serve_polkit_with_details(&bus, (false, true), false).await;
    let authorizer = PolkitAuthorizer::new(bus.connect().await);

    let answer = authorizer
        .check_for(":1.7", ACTION, &about_a_signal(), true)
        .await;

    // The answer is polkit's to the plain question, not a failure.
    assert_eq!(answer, Err(AuthError::AuthenticationRequired));
    assert_eq!(
        asked.lock().unwrap().len(),
        1,
        "the first was refused whole"
    );
    assert_eq!(*details.lock().unwrap(), [vec![]]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_is_not_asked_twice_and_no_polkit_is_still_a_failure() {
    let bus = PrivateBus::start();
    let (_polkit, asked, _) = serve_polkit_with_details(&bus, (false, false), true).await;
    let authorizer = PolkitAuthorizer::new(bus.connect().await);
    let refused = authorizer
        .check_for(":1.7", ACTION, &about_a_signal(), true)
        .await;
    assert_eq!(refused, Err(AuthError::NotAuthorized));
    assert_eq!(asked.lock().unwrap().len(), 1);

    let alone = PrivateBus::start();
    let nobody = PolkitAuthorizer::new(alone.connect().await);
    let failed = nobody
        .check_for(":1.7", ACTION, &about_a_signal(), true)
        .await;
    assert!(matches!(failed, Err(AuthError::Failed(_))), "{failed:?}");
}
