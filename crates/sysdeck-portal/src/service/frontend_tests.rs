//! Who the portal answers: the connection that holds the name of the frontend, and nobody else.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use zbus::{Proxy, Variant};

use super::tests::{Answer, REQUEST, SCREEN, SESSION, create, path, select, served, start};
use super::*;
use crate::frontend::FRONTEND;

/// The same interface, called by a program that is not the frontend.
async fn stranger(
    bus: &sysdeck_testutil::PrivateBus,
    object: &str,
    interface: &str,
) -> Proxy<'static> {
    let connection = bus.connect().await;
    Proxy::new(&connection, NAME, object.to_owned(), interface.to_owned())
        .await
        .unwrap()
}

const SCREENCAST: &str = "org.freedesktop.impl.portal.ScreenCast";

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_the_frontend_makes_no_session_and_starts_none() {
    let (proxy, fake, _server, bus) = served(|| Outcome::Streams(vec![SCREEN])).await;
    let stranger = stranger(&bus, PATH, SCREENCAST).await;
    let none: HashMap<&str, Variant<'_>> = HashMap::new();

    let made: Answer = stranger
        .call(
            "CreateSession",
            &(
                path(REQUEST),
                path(SESSION),
                "org.trusted.Meet",
                none.clone(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(made.0, OTHER);
    // It was not made: the frontend can still make it.
    assert_eq!(create(&proxy, SESSION).await.0, DONE);
    assert_eq!(select(&proxy, None).await, DONE);

    // The session of another program is neither chosen for nor started by a stranger.
    let chosen: Answer = stranger
        .call(
            "SelectSources",
            &(
                path(REQUEST),
                path(SESSION),
                "org.trusted.Meet",
                none.clone(),
            ),
        )
        .await
        .unwrap();
    let started: Answer = stranger
        .call(
            "Start",
            &(path(REQUEST), path(SESSION), "org.trusted.Meet", "", none),
        )
        .await
        .unwrap();
    assert_eq!((chosen.0, started.0), (OTHER, OTHER));
    assert!(started.1.is_empty());
    assert_eq!(fake.stopped.load(Ordering::Relaxed), 0);
    // And the frontend starts it afterwards as if nothing had been asked.
    assert_eq!(start(&proxy).await.0, DONE);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_the_frontend_closes_no_session() {
    let (proxy, fake, _server, bus) = served(|| Outcome::Streams(vec![SCREEN])).await;
    create(&proxy, SESSION).await;
    select(&proxy, None).await;
    start(&proxy).await;
    let stranger = stranger(&bus, SESSION, "org.freedesktop.impl.portal.Session").await;

    stranger.call::<_, _, ()>("Close", &()).await.unwrap();

    assert_eq!(fake.stopped.load(Ordering::Relaxed), 0, "still shared");
    // The name is still taken: the session is there.
    assert_eq!(create(&proxy, SESSION).await.0, OTHER);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_the_frontend_takes_no_picture() {
    const SCREENSHOT: &str = "org.freedesktop.impl.portal.Screenshot";
    let (proxy, fake, _server, bus) = served(|| Outcome::Failed).await;
    let none: HashMap<&str, Variant<'_>> = HashMap::new();
    let ask = (path(REQUEST), "org.trusted.Meet", "", none);

    let stranger = stranger(&bus, PATH, SCREENSHOT).await;
    let refused: Answer = stranger.call("Screenshot", &ask).await.unwrap();
    assert_eq!(refused.0, OTHER);
    assert_eq!(fake.shots.load(Ordering::Relaxed), 0, "nobody was asked");

    // The frontend is asked, and the user of the test says no: another answer than a refusal.
    let frontend = Proxy::new(proxy.connection(), NAME, PATH, SCREENSHOT)
        .await
        .unwrap();
    let asked: Answer = frontend.call("Screenshot", &ask).await.unwrap();
    assert_eq!(asked.0, CANCELLED);
    assert_eq!(fake.shots.load(Ordering::Relaxed), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_frontend_is_whoever_holds_its_name_now() {
    let (proxy, _fake, _server, bus) = served(|| Outcome::Failed).await;
    proxy.connection().release_name(FRONTEND).await.unwrap();
    assert_eq!(
        create(&proxy, SESSION).await.0,
        OTHER,
        "it let go of the name"
    );
    let next = bus.connect().await;
    next.request_name(FRONTEND).await.unwrap();
    let frontend = Proxy::new(&next, NAME, PATH, SCREENCAST).await.unwrap();
    assert_eq!(create(&frontend, SESSION).await.0, DONE);
}
