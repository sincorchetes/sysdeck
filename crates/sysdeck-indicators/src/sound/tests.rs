use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc as plain,
    },
    time::{Duration, Instant},
};

use super::*;

fn output(percent: u32, muted: bool) -> Option<Output> {
    Some(Output { percent, muted })
}

#[test]
fn a_muted_output_is_muted_whatever_its_level_and_no_output_is_nothing() {
    assert_eq!(state_of(output(80, true)), Some(State::Sound(Sound::Muted)));
    assert_eq!(
        state_of(output(80, false)),
        Some(State::Sound(Sound::Level(80)))
    );
    assert_eq!(state_of(None), None);
}

#[test]
fn a_level_that_does_not_fit_is_the_largest_one() {
    assert_eq!(
        state_of(output(100_000, false)),
        Some(State::Sound(Sound::Level(u8::MAX)))
    );
}

static FOLLOWING: AtomicBool = AtomicBool::new(false);

fn half() -> Option<Output> {
    output(50, false)
}

/// Follows until the source is dropped, as the real one does.
fn follow_until_closed(events: &mpsc::Sender<()>) {
    FOLLOWING.store(true, Ordering::SeqCst);
    while !events.is_closed() {
        std::thread::sleep(Duration::from_millis(5));
    }
    FOLLOWING.store(false, Ordering::SeqCst);
}

fn wait_for(what: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !what() {
        assert!(Instant::now() < until, "it did not happen in time");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn it_reads_at_the_start_tells_the_bar_and_stops_following_when_dropped() {
    let (told, heard) = plain::channel();
    let mut source = SoundSource::start(
        Server {
            read: half,
            follow: follow_until_closed,
        },
        move || {
            let _ = told.send(());
        },
    );
    heard.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(source.indicator(), Indicator::Sound);
    assert_eq!(source.read(), Some(State::Sound(Sound::Level(50))));
    wait_for(|| FOLLOWING.load(Ordering::SeqCst));
    drop(source);
    wait_for(|| !FOLLOWING.load(Ordering::SeqCst));
}
