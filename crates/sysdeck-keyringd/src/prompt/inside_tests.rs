//! Who is let into the seat of the prompter, and when: only one that is awaited, only while none
//! is inside, and the one that went is let go.

use std::{
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use zbus::connection::Builder;

use super::*;

const NOT_LONG: Duration = Duration::from_millis(100);

/// Both ends of a connection peer to peer: the keyring's and the prompter's.
async fn pair() -> (Connection, Connection) {
    let (keyring, prompter) = UnixStream::pair().unwrap();
    let keyring = Builder::unix_stream(keyring)
        .server(zbus::Guid::generate())
        .p2p()
        .build();
    let prompter = Builder::unix_stream(prompter).p2p().build();
    let (keyring, prompter) = tokio::join!(keyring, prompter);
    (keyring.unwrap(), prompter.unwrap())
}

fn nobody_starts(wait: Duration) -> Inside {
    Inside::new(|| Box::pin(async { true }), wait)
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_is_not_awaited_is_sent_away() {
    let inside = nobody_starts(NOT_LONG);
    let (keyring, _prompter) = pair().await;
    assert_eq!(inside.came_in(keyring), None);
    assert!(inside.prompter().await.is_err(), "and it is not inside");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_comes_in_while_it_is_awaited_is_the_one_asked_and_it_is_started_once() {
    let started = Arc::new(AtomicUsize::new(0));
    let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
    let counted = started.clone();
    let inside = Arc::new(Inside::new(
        move || {
            counted.fetch_add(1, Ordering::SeqCst);
            let _ = tell.send(());
            Box::pin(async { true })
        },
        Duration::from_secs(5),
    ));
    let seating = inside.clone();
    let comes = tokio::spawn(async move {
        told.recv().await.unwrap();
        let (keyring, prompter) = pair().await;
        let seat = seating.came_in(keyring).expect("awaited");
        (seat, prompter)
    });
    assert!(inside.prompter().await.is_ok());
    let (seat, _prompter) = comes.await.unwrap();
    assert!(inside.prompter().await.is_ok(), "it stays inside");
    assert_eq!(started.load(Ordering::SeqCst), 1);

    let (second, _other) = pair().await;
    assert_eq!(inside.came_in(second), None, "nobody is awaited now");
    inside.went(seat);
    assert!(inside.connection().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn while_one_is_inside_another_is_sent_away_even_if_one_is_awaited() {
    let inside = nobody_starts(NOT_LONG);
    let (first, _a) = pair().await;
    inside.seat(first);
    inside.slot().awaited += 1;
    let (second, _b) = pair().await;
    assert_eq!(inside.came_in(second), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_one_that_went_is_let_go() {
    let inside = nobody_starts(NOT_LONG);
    inside.slot().awaited += 1;
    let (first, _a) = pair().await;
    let seat = inside.came_in(first).unwrap();
    inside.went(Seat(seat.0 + 1));
    assert!(
        inside.connection().is_some(),
        "another seat is not this one"
    );
    inside.went(seat);
    assert!(inside.connection().is_none());
    inside.slot().awaited -= 1;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_does_not_come_in_time_is_nobody_and_is_no_longer_awaited() {
    let inside = nobody_starts(NOT_LONG);
    let began = Instant::now();
    assert!(inside.prompter().await.is_err());
    assert!(began.elapsed() >= NOT_LONG);
    assert_eq!(inside.slot().awaited, 0);
    let (late, _prompter) = pair().await;
    assert_eq!(inside.came_in(late), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_never_ends_is_within_the_wait() {
    let inside = Inside::new(|| Box::pin(std::future::pending()), NOT_LONG);
    let began = Instant::now();
    assert!(inside.prompter().await.is_err());
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompter_that_cannot_be_started_is_not_waited_for() {
    let inside = Inside::new(|| Box::pin(async { false }), Duration::from_secs(30));
    let began = Instant::now();
    assert!(inside.prompter().await.is_err());
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bus_with_no_prompter_to_start_is_told_at_once() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let inside = Inside::started_by(bus.connect().await, Duration::from_secs(30));
    let began = Instant::now();
    assert!(inside.prompter().await.is_err());
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_one_that_went_before_does_not_send_away_the_one_that_came_after() {
    let inside = nobody_starts(NOT_LONG);
    inside.slot().awaited += 1;
    let (first, _a) = pair().await;
    let gone = inside.came_in(first).unwrap();
    inside.went(gone);
    let (second, _b) = pair().await;
    let seated = inside.came_in(second).unwrap();
    assert_ne!(gone, seated, "each one has a seat of its own");
    inside.went(gone);
    assert!(inside.connection().is_some(), "the second one stays");
    inside.slot().awaited -= 1;
}
