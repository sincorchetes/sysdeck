use std::sync::mpsc;
use std::time::Instant;

use super::*;

const LONG_ENOUGH: Duration = Duration::from_millis(150);
const SOON: Duration = Duration::from_millis(1000);

/// A thread that does what the beat does: sleeps until needed, then beats, counting the beats.
fn counting(waiting: Arc<Waiting>) -> mpsc::Receiver<Instant> {
    let (beats, heard) = mpsc::channel();
    thread::spawn(move || {
        loop {
            waiting.sleep_until_needed();
            if beats.send(Instant::now()).is_err() {
                return;
            }
            waiting.rest();
        }
    });
    heard
}

#[test]
fn nobody_waiting_means_no_beat_at_all() {
    let beat = Beat::idle();
    let heard = counting(beat.waiting.clone());
    assert!(
        heard.recv_timeout(LONG_ENOUGH).is_err(),
        "it beat for nobody"
    );
}

#[test]
fn it_beats_while_someone_waits_and_at_the_pace_of_the_beat() {
    let beat = Beat::idle();
    let heard = counting(beat.waiting.clone());
    let needed = beat.needed();
    let first = heard.recv_timeout(SOON).unwrap();
    let second = heard.recv_timeout(SOON).unwrap();
    let gap = second.duration_since(first);
    assert!(
        gap >= EVERY.saturating_sub(Duration::from_millis(10)),
        "{gap:?}"
    );
    assert!(gap < EVERY * 6, "{gap:?}");
    drop(needed);
}

#[test]
fn it_goes_back_to_sleep_when_the_last_one_that_waited_is_gone() {
    let beat = Beat::idle();
    let heard = counting(beat.waiting.clone());
    let (first, second) = (beat.needed(), beat.needed());
    heard.recv_timeout(SOON).unwrap();
    drop(first);
    // One still waits: it goes on.
    heard.recv_timeout(SOON).unwrap();
    drop(second);
    // Whatever was on its way is heard; then nothing.
    thread::sleep(LONG_ENOUGH);
    while heard.try_recv().is_ok() {}
    assert!(
        heard.recv_timeout(LONG_ENOUGH * 2).is_err(),
        "it beat for nobody"
    );
}

#[test]
fn it_wakes_at_once_when_someone_starts_to_wait() {
    let beat = Beat::idle();
    let heard = counting(beat.waiting.clone());
    thread::sleep(LONG_ENOUGH);
    let started = Instant::now();
    let _needed = beat.needed();
    heard.recv_timeout(SOON).unwrap();
    assert!(started.elapsed() < EVERY * 4, "{:?}", started.elapsed());
}

#[test]
fn the_count_never_goes_below_nobody() {
    let waiting = Waiting::default();
    waiting.one_less();
    waiting.one_less();
    assert_eq!(*waiting.lock(), 0);
    waiting.one_more();
    assert_eq!(*waiting.lock(), 1);
}

#[test]
fn a_clone_of_the_beat_asks_for_the_same_one() {
    let beat = Beat::idle();
    let copy = beat.clone();
    let needed = copy.needed();
    assert_eq!(*beat.waiting.lock(), 1);
    drop(needed);
    assert_eq!(*beat.waiting.lock(), 0);
}
