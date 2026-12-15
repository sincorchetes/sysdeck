use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc as plain,
    },
    time::{Duration, Instant},
};

use super::*;
use crate::state::{Sound, Wifi};

static FOLLOWING: AtomicBool = AtomicBool::new(false);

fn half() -> Option<State> {
    Some(State::Sound(Sound::Level(50)))
}

/// Follows until the source is dropped, as the real ones do.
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
    let mut source = Watcher::start(
        Indicator::Wifi,
        Server {
            read: half,
            follow: follow_until_closed,
        },
        move || {
            let _ = told.send(());
        },
    );
    heard.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(source.indicator(), Indicator::Wifi);
    assert_eq!(source.read(), Some(State::Sound(Sound::Level(50))));
    assert_ne!(source.read(), Some(State::Wifi(Wifi::Off)));
    wait_for(|| FOLLOWING.load(Ordering::SeqCst));
    drop(source);
    wait_for(|| !FOLLOWING.load(Ordering::SeqCst));
}
