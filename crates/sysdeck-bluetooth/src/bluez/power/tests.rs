use std::{cell::Cell, io};

use super::*;

/// Answers `answers` in turn, and counts the calls.
async fn asked(answers: &[Result<(), &str>]) -> (Result<(), String>, usize) {
    let calls = Cell::new(0);
    let result = again_if_busy(
        || {
            let at = calls.get();
            calls.set(at + 1);
            let answer = answers
                .get(at)
                .or(answers.last())
                .cloned()
                .unwrap_or(Ok(()));
            std::future::ready(answer.map_err(str::to_owned))
        },
        Duration::ZERO,
    )
    .await;
    (result, calls.get())
}

#[tokio::test]
async fn an_answer_that_is_right_is_not_asked_again() {
    assert_eq!(asked(&[Ok(())]).await, (Ok(()), 1));
}

#[tokio::test]
async fn busy_is_asked_again_until_it_is_right() {
    assert_eq!(
        asked(&[Err("Busy"), Err("Busy"), Ok(())]).await,
        (Ok(()), 3)
    );
}

#[tokio::test]
async fn busy_forever_is_given_up_after_the_tries() {
    assert_eq!(asked(&[Err("Busy")]).await, (Err("Busy".to_owned()), TRIES));
}

#[tokio::test]
async fn any_other_failure_is_said_at_once() {
    assert_eq!(
        asked(&[Err("Blocked through rfkill"), Ok(())]).await,
        (Err("Blocked through rfkill".to_owned()), 1)
    );
}

#[tokio::test]
async fn busy_followed_by_another_failure_says_the_last_one() {
    assert_eq!(
        asked(&[Err("Busy"), Err("Failed")]).await,
        (Err("Failed".to_owned()), 2)
    );
}

#[test]
fn the_reason_is_alone_when_the_block_was_lifted() {
    assert_eq!(explain("Busy".to_owned(), Ok(())), "Busy");
}

#[test]
fn the_reason_carries_why_the_block_could_not_be_lifted() {
    let denied = Err(io::Error::from(io::ErrorKind::PermissionDenied));
    assert_eq!(
        explain("Blocked through rfkill".to_owned(), denied),
        "Blocked through rfkill (rfkill: permission denied)"
    );
}

#[test]
fn the_tries_and_the_pause_are_short_enough_for_a_key() {
    assert!(TRIES * PAUSE.as_millis() as usize <= 1000);
}

/// A BlueZ of pretend and a file where the events of rfkill would go.
async fn with_rfkill(on: bool, file_exists: bool) -> (Result<(), String>, Vec<u8>, Vec<String>) {
    let fake = crate::fake::Fake::start(None).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let folder = sysdeck_testutil::TempDir::new("power");
    let file = folder.path().join("rfkill");
    if file_exists {
        std::fs::write(&file, b"").unwrap_or_default();
    }
    let result = bluez
        .power_through(crate::fake::ADAPTER, on, Some(&file))
        .await;
    (result, std::fs::read(&file).unwrap_or_default(), fake.log())
}

#[tokio::test]
async fn powering_on_lifts_the_block_first_and_then_powers() {
    let (result, written, log) = with_rfkill(true, true).await;
    assert_eq!(result, Ok(()));
    assert_eq!(written, [0, 0, 0, 0, 2, 3, 0, 0]);
    assert_eq!(log, ["Powered true"]);
}

#[tokio::test]
async fn powering_off_leaves_rfkill_alone() {
    let (result, written, log) = with_rfkill(false, true).await;
    assert_eq!(result, Ok(()));
    assert_eq!(written, Vec::<u8>::new());
    assert_eq!(log, ["Powered false"]);
}

#[tokio::test]
async fn a_block_that_cannot_be_lifted_does_not_stop_the_adapter_being_powered() {
    let (result, _, log) = with_rfkill(true, false).await;
    assert_eq!(result, Ok(()));
    assert_eq!(log, ["Powered true"]);
}

#[tokio::test]
async fn an_object_that_is_not_bluez_s_is_refused_before_anything_is_touched() {
    let fake = crate::fake::Fake::start(None).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let folder = sysdeck_testutil::TempDir::new("power");
    let file = folder.path().join("rfkill");
    std::fs::write(&file, b"").unwrap_or_default();
    let result = bluez.power_through("/elsewhere", true, Some(&file)).await;
    assert_eq!(result, Err("not a Bluetooth object: /elsewhere".to_owned()));
    assert_eq!(std::fs::read(&file).unwrap_or_default(), Vec::<u8>::new());
}
