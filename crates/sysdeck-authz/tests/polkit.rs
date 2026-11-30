//! Integration test: `PolkitAuthorizer` against a fake polkit on a private bus.

use sysdeck_authz::{AuthError, Authorizer, PolkitAuthorizer};
use sysdeck_testutil::{Asked, PrivateBus, serve_polkit};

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
