//! Integration test: only the current owner of `org.freedesktop.PolicyKit1` may ask the
//! agent to authenticate, and the owner is looked up again at every call.

mod common;

use common::{Mode, POLKIT_NAME, RIGHT_ANSWER, Rig, UID, error_name, finished};
use sysdeck_auth::SystemHelper;

const FAILED: &str = "org.freedesktop.PolicyKit1.Error.Failed";

fn quiet_agent() -> Mode {
    Mode::Answers(vec![Some(RIGHT_ANSWER)])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_polkit_is_refused_and_no_prompt_appears() {
    let rig = Rig::start(SystemHelper::default(), quiet_agent()).await;
    let impostor = rig.bus.connect().await;

    let error = rig.begin_from(&impostor, "c", UID).await.unwrap_err();

    assert_eq!(error_name(&error), FAILED);
    assert!(error.to_string().contains("not the owner"), "{error}");
    assert!(rig.log.lock().unwrap().is_empty(), "the screen was asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_owning_the_name_refuses_every_caller() {
    let rig = Rig::start(SystemHelper::default(), quiet_agent()).await;
    let released = rig.polkit.release_name(POLKIT_NAME).await.unwrap();
    assert!(released);

    let error = rig.begin("c", UID).await.unwrap_err();

    assert_eq!(error_name(&error), FAILED);
    assert!(rig.log.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_changed_hands_is_followed_at_the_next_call() {
    let mode = Mode::Answers(vec![Some(RIGHT_ANSWER), Some(RIGHT_ANSWER)]);
    let (rig, _helper) = Rig::with_fake_helper(vec![], mode).await;
    rig.begin("first", UID).await.unwrap();
    finished(&rig.log).await;

    let successor = rig.bus.connect().await;
    assert!(rig.polkit.release_name(POLKIT_NAME).await.unwrap());
    successor.request_name(POLKIT_NAME).await.unwrap();

    let old = rig.begin("second", UID).await.unwrap_err();
    assert_eq!(error_name(&old), FAILED);
    assert!(rig.begin_from(&successor, "third", UID).await.is_ok());
}
