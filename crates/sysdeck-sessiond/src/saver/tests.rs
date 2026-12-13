use std::time::Duration;

use sysdeck_testutil::PrivateBus;
use tokio::time::timeout;
use zbus::Proxy;

use super::*;

#[test]
fn a_hold_is_the_callers_and_only_the_caller_ends_it() {
    let mut holds = Holds::default();
    let cookie = holds.add(":1.5").unwrap();

    assert!(cookie != 0);
    assert!(holds.is_held());
    assert!(!holds.remove(cookie, ":1.6"));
    assert!(holds.is_held());
    assert!(holds.remove(cookie, ":1.5"));
    assert!(!holds.is_held());
    assert!(!holds.remove(cookie, ":1.5"));
}

#[test]
fn every_hold_gets_its_own_cookie_even_when_the_counter_wraps() {
    let mut holds = Holds {
        last: u32::MAX - 1,
        ..Holds::default()
    };
    let first = holds.add(":1.1").unwrap();
    let second = holds.add(":1.1").unwrap();
    let third = holds.add(":1.1").unwrap();

    assert_eq!([first, second, third], [u32::MAX, 1, 2]);
}

#[test]
fn a_program_in_a_loop_is_stopped_before_it_takes_the_rest() {
    let mut holds = Holds::default();
    for _ in 0..MOST_PER_CALLER {
        assert!(holds.add(":1.1").is_some());
    }
    assert!(holds.add(":1.1").is_none());
    assert!(holds.add(":1.2").is_some());
}

#[test]
fn there_are_never_more_holds_than_the_limit() {
    let mut holds = Holds::default();
    for number in 0..MOST {
        assert!(holds.add(&format!(":1.{number}")).is_some(), "{number}");
    }
    assert!(holds.add(":2.0").is_none());
}

#[test]
fn what_a_caller_that_left_held_is_let_go() {
    let mut holds = Holds::default();
    holds.add(":1.1").unwrap();
    holds.add(":1.1").unwrap();
    holds.add(":1.2").unwrap();

    holds.forget(":1.1");
    assert!(holds.is_held());
    holds.forget(":1.2");
    assert!(!holds.is_held());
}

async fn client(bus: &PrivateBus, path: &'static str) -> Proxy<'static> {
    Proxy::new(&bus.connect().await, NAME, path, NAME)
        .await
        .unwrap()
}

async fn next(listen: &mut watch::Receiver<bool>) -> bool {
    timeout(Duration::from_secs(5), listen.changed())
        .await
        .unwrap()
        .unwrap();
    *listen.borrow_and_update()
}

#[tokio::test]
async fn asking_holds_the_screen_and_ending_or_leaving_lets_it_go() {
    let bus = PrivateBus::start();
    let service = bus.connect().await;
    let mut listen = serve(&service).await.unwrap();
    assert!(!*listen.borrow());

    for path in PATHS {
        let asker = bus.connect().await;
        let saver = Proxy::new(&asker, NAME, path, NAME).await.unwrap();
        let cookie: u32 = saver.call("Inhibit", &("game", "playing")).await.unwrap();
        assert!(next(&mut listen).await);
        let _: () = saver.call("UnInhibit", &(cookie,)).await.unwrap();
        assert!(!next(&mut listen).await);

        let _: u32 = saver.call("Inhibit", &("game", "playing")).await.unwrap();
        assert!(next(&mut listen).await);
        // Leaving the bus, as a crash does.
        drop(saver);
        asker.graceful_shutdown().await;
        assert!(!next(&mut listen).await);
    }
}

#[tokio::test]
async fn another_program_cannot_end_a_hold_that_is_not_its_own() {
    let bus = PrivateBus::start();
    let service = bus.connect().await;
    let mut listen = serve(&service).await.unwrap();
    let owner = client(&bus, PATHS[0]).await;
    let other = client(&bus, PATHS[0]).await;

    let cookie: u32 = owner.call("Inhibit", &("game", "playing")).await.unwrap();
    assert!(next(&mut listen).await);
    let _: () = other.call("UnInhibit", &(cookie,)).await.unwrap();

    assert!(*listen.borrow());
}
