//! Integration test: the agent served on a private bus, called the way polkit calls it,
//! with a fake helper behind a socket and a scripted screen.

mod common;

use common::{Mode, RIGHT_ANSWER, Rig, Seen, UID, USER, error_name, finished, tempdir, wait_for};
use std::time::Duration;

use sysdeck_auth::SystemHelper;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(5);
const CANCELLED: &str = "org.freedesktop.PolicyKit1.Error.Cancelled";
const FAILED: &str = "org.freedesktop.PolicyKit1.Error.Failed";

fn seen(answer: &str) -> Seen {
    Seen {
        user: USER.into(),
        cookie: "cookie-1".into(),
        answer: Some(answer.into()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_right_answer_authenticates_and_the_helper_knows_who_and_for_what() {
    let mode = Mode::Answers(vec![Some(RIGHT_ANSWER)]);
    let (rig, helper) = Rig::with_fake_helper(vec![], mode).await;

    rig.begin("cookie-1", UID).await.unwrap();

    assert_eq!(
        finished(&rig.log).await,
        [
            "begin:alice:org.example.act",
            "prompt:Secret word: :false",
            "end"
        ]
    );
    assert_eq!(*helper.seen.lock().unwrap(), [seen(RIGHT_ANSWER)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_answer_is_retried_with_a_fresh_conversation() {
    let mode = Mode::Answers(vec![Some("wrong"), Some(RIGHT_ANSWER)]);
    let (rig, helper) = Rig::with_fake_helper(vec![], mode).await;

    rig.begin("cookie-1", UID).await.unwrap();

    let log = finished(&rig.log).await;
    assert_eq!(
        log,
        [
            "begin:alice:org.example.act",
            "prompt:Secret word: :false",
            "failed:2",
            "prompt:Secret word: :false",
            "end"
        ]
    );
    assert_eq!(
        *helper.seen.lock().unwrap(),
        [seen("wrong"), seen(RIGHT_ANSWER)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn three_wrong_answers_fail_the_request() {
    let mode = Mode::Answers(vec![Some("a"), Some("b"), Some("c"), Some(RIGHT_ANSWER)]);
    let (rig, helper) = Rig::with_fake_helper(vec![], mode).await;

    let error = rig.begin("cookie-1", UID).await.unwrap_err();

    assert_eq!(error_name(&error), FAILED);
    let log = finished(&rig.log).await;
    let failures: Vec<&String> = log.iter().filter(|l| l.starts_with("failed:")).collect();
    assert_eq!(failures, ["failed:2", "failed:1", "failed:0"]);
    assert_eq!(
        helper.seen.lock().unwrap().len(),
        3,
        "the right answer never got its turn"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_up_at_the_prompt_is_a_cancellation() {
    let (rig, _helper) = Rig::with_fake_helper(vec![], Mode::Answers(vec![None])).await;

    let error = rig.begin("cookie-1", UID).await.unwrap_err();

    assert_eq!(error_name(&error), CANCELLED);
    assert_eq!(finished(&rig.log).await.last().unwrap(), "end");
}

#[tokio::test(flavor = "multi_thread")]
async fn polkit_can_cancel_a_request_that_waits_for_the_user() {
    let (rig, _helper) = Rig::with_fake_helper(vec![], Mode::Hold).await;
    let pending = rig.begin("cookie-1", UID);
    let cancelling = async {
        wait_for(&rig.log, "prompt:").await;
        rig.cancel("cookie-1").await;
    };

    // A request that cancelling does not end would wait for the user for ever.
    let (result, ()) = tokio::join!(timeout(WAIT, pending), cancelling);

    let result = result.expect("the request did not end when polkit cancelled it");
    assert_eq!(error_name(&result.unwrap_err()), CANCELLED);
    assert_eq!(finished(&rig.log).await.last().unwrap(), "end");
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_request_nobody_is_serving_does_nothing() {
    let (rig, _helper) = Rig::with_fake_helper(vec![], Mode::Hold).await;
    rig.cancel("no-such-cookie").await;
    assert!(rig.log.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_pam_says_reaches_the_screen() {
    let preamble = vec![
        "PAM_TEXT_INFO touch the key",
        "PAM_ERROR_MSG careful, last try",
    ];
    let mode = Mode::Answers(vec![Some(RIGHT_ANSWER)]);
    let (rig, _helper) = Rig::with_fake_helper(preamble, mode).await;

    rig.begin("cookie-1", UID).await.unwrap();

    let log = finished(&rig.log).await;
    assert_eq!(
        &log[1..3],
        ["info:touch the key", "error:careful, last try"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_to_authenticate_as_fails_without_bothering_the_screen() {
    let (rig, helper) = Rig::with_fake_helper(vec![], Mode::Hold).await;

    let error = rig.begin("cookie-1", 9999).await.unwrap_err();

    assert_eq!(error_name(&error), FAILED);
    assert!(rig.log.lock().unwrap().is_empty());
    assert!(helper.seen.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_that_is_gone_cancels_the_request() {
    let (mut rig, _helper) = Rig::with_fake_helper(vec![], Mode::Hold).await;
    rig.close_screen().await;

    let error = rig.begin("cookie-1", UID).await.unwrap_err();

    assert_eq!(error_name(&error), CANCELLED);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_any_helper_the_request_fails_and_the_screen_is_told_it_ended() {
    let helper = SystemHelper::new(tempdir().join("none"), vec![]);
    let rig = Rig::start(helper, Mode::Hold).await;

    let error = rig.begin("cookie-1", UID).await.unwrap_err();

    assert_eq!(error_name(&error), FAILED);
    assert_eq!(
        finished(&rig.log).await,
        ["begin:alice:org.example.act", "end"]
    );
}
