use std::time::Duration;

use super::*;

const SOON: Duration = Duration::from_millis(400);
const LONG_ENOUGH: Duration = Duration::from_millis(120);

#[test]
fn nothing_is_on_screen_until_the_shell_says_so() {
    let visibility = Visibility::default();
    let seen = visibility.watch("tasks");
    assert!(!seen.is_shown());
    visibility.show_only(Some("tasks"));
    assert!(seen.is_shown());
}

#[test]
fn only_the_panel_that_is_shown_is_and_the_others_stop_being() {
    let visibility = Visibility::default();
    let (tasks, wifi) = (visibility.watch("tasks"), visibility.watch("wifi"));
    visibility.show_only(Some("tasks"));
    assert!(tasks.is_shown() && !wifi.is_shown());
    visibility.show_only(Some("wifi"));
    assert!(!tasks.is_shown() && wifi.is_shown());
    visibility.show_only(None);
    assert!(!tasks.is_shown() && !wifi.is_shown());
}

#[test]
fn a_job_that_starts_after_the_panel_was_shown_finds_it_shown() {
    let visibility = Visibility::default();
    visibility.show_only(Some("tasks"));
    assert!(visibility.watch("tasks").is_shown());
    assert!(!visibility.watch("wifi").is_shown());
}

#[test]
fn every_job_of_a_panel_sees_the_same() {
    let visibility = Visibility::default();
    let (first, second) = (visibility.watch("tasks"), visibility.watch("tasks"));
    visibility.show_only(Some("tasks"));
    assert!(first.is_shown() && second.is_shown());
}

#[test]
fn what_has_no_shell_is_always_on_screen() {
    assert!(Seen::always().is_shown());
    assert!(Seen::default().is_shown());
}

#[tokio::test]
async fn a_job_of_a_panel_that_is_shown_does_not_wait() {
    let visibility = Visibility::default();
    visibility.show_only(Some("tasks"));
    let mut seen = visibility.watch("tasks");
    tokio::time::timeout(SOON, seen.shown()).await.unwrap();
}

#[tokio::test]
async fn a_job_of_a_panel_that_is_not_shown_waits_until_it_is() {
    let visibility = Visibility::default();
    let mut seen = visibility.watch("tasks");
    let waiting = tokio::spawn(async move { seen.shown().await });
    tokio::time::sleep(LONG_ENOUGH).await;
    assert!(!waiting.is_finished(), "it went on with the panel hidden");
    visibility.show_only(Some("tasks"));
    tokio::time::timeout(SOON, waiting).await.unwrap().unwrap();
}

#[tokio::test]
async fn a_job_does_not_wait_forever_for_a_shell_that_is_gone() {
    let visibility = Visibility::default();
    let mut seen = visibility.watch("tasks");
    drop(visibility);
    tokio::time::timeout(SOON, seen.shown()).await.unwrap();
}
