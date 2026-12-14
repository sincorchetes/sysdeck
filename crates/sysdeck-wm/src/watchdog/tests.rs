use std::ffi::OsString;
use std::sync::mpsc;

use super::*;

#[test]
fn a_beat_makes_the_silence_start_again() {
    let heartbeat = Heartbeat::new();
    thread::sleep(Duration::from_millis(60));
    assert!(heartbeat.silent_for() >= Duration::from_millis(50));
    heartbeat.beat();
    assert!(heartbeat.silent_for() < Duration::from_millis(50));
}

#[test]
fn every_copy_of_the_heartbeat_is_the_same_one() {
    let heartbeat = Heartbeat::new();
    let copy = heartbeat.clone();
    thread::sleep(Duration::from_millis(60));
    copy.beat();
    assert!(heartbeat.silent_for() < Duration::from_millis(50));
}

#[test]
fn a_loop_that_keeps_beating_is_never_taken_as_hung() {
    let heartbeat = Heartbeat::new();
    let (hung, heard) = mpsc::channel();
    let _ = watch(
        heartbeat.clone(),
        Duration::from_millis(300),
        Duration::from_millis(20),
        move |quiet| {
            let _ = hung.send(quiet);
        },
    );
    for _ in 0..30 {
        heartbeat.beat();
        thread::sleep(Duration::from_millis(30));
    }
    assert!(heard.try_recv().is_err(), "it said hung while it beat");
}

#[test]
fn a_loop_that_says_nothing_is_taken_as_hung_once_and_told_for_how_long() {
    let heartbeat = Heartbeat::new();
    heartbeat.beat();
    let (hung, heard) = mpsc::channel();
    let started = Instant::now();
    let _ = watch(
        heartbeat,
        Duration::from_millis(200),
        Duration::from_millis(20),
        move |quiet| {
            let _ = hung.send(quiet);
        },
    );
    let quiet = heard.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(quiet >= Duration::from_millis(200), "{quiet:?}");
    assert!(started.elapsed() < Duration::from_secs(3));
    // Only once: the thread ends after it.
    assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
}

#[test]
fn the_seconds_come_from_the_variable_and_nothing_chosen_is_the_default() {
    let limit = |text: Option<&str>| limit_from(text.map(OsString::from).as_deref());
    assert_eq!(limit(None), Some(HANG_AFTER));
    assert_eq!(limit(Some("60")), Some(Duration::from_secs(60)));
    assert_eq!(limit(Some(" 45 ")), Some(Duration::from_secs(45)));
}

#[test]
fn a_wrong_value_is_the_default_and_too_short_a_one_is_the_least() {
    let limit = |text: &str| limit_from(Some(OsString::from(text).as_os_str()));
    assert_eq!(limit("soon"), Some(HANG_AFTER));
    assert_eq!(limit("-3"), Some(HANG_AFTER));
    assert_eq!(limit(""), Some(HANG_AFTER));
    assert_eq!(limit("1"), Some(LEAST));
}

#[test]
fn zero_and_off_turn_it_off() {
    assert_eq!(limit_from(Some(OsString::from("0").as_os_str())), None);
    assert_eq!(limit_from(Some(OsString::from("off").as_os_str())), None);
}
