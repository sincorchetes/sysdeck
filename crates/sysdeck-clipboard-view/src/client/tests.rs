//! The panel against the real service on a private bus, with a fake clipboard.

use std::sync::{Arc, Mutex};

use sysdeck_clipboardd::{
    history::{Content, History, Limits},
    put::Put,
    service::{NAME, PATH, Service},
};
use sysdeck_owners::Everyone;
use sysdeck_testutil::PrivateBus;
use zeroize::Zeroizing;

use super::*;

struct Put1(Mutex<Vec<String>>);

impl Put for Put1 {
    fn put(&self, content: &Content) -> Result<(), String> {
        if let Content::Text(text) = content {
            self.0.lock().unwrap().push(text.to_string());
        }
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_action_does_what_it_says_and_tells_the_history_as_it_is_now() {
    let bus = PrivateBus::start();
    let history = Arc::new(Mutex::new(History::new(Limits::default())));
    let put = Arc::new(Put1(Mutex::new(vec![])));
    let server = bus.connect().await;
    server
        .object_server()
        .at(
            PATH,
            Service::new(history.clone(), Arc::new(Everyone), put.clone()),
        )
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    let ids: Vec<u64> = ["one", "two"]
        .iter()
        .map(|text| {
            history
                .lock()
                .unwrap()
                .offer(Content::Text(Zeroizing::new((*text).to_owned())))
                .unwrap()
        })
        .collect();
    let connection = bus.connect().await;

    let now = run(&connection, Act::Refresh).await;
    assert_eq!(now.done, None);
    let rows = now.now.unwrap().rows;
    assert_eq!(
        rows.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(),
        ["two", "one"]
    );

    assert_eq!(run(&connection, Act::Select(ids[0])).await.done, Some(true));
    assert_eq!(put.0.lock().unwrap().as_slice(), ["one"]);
    assert_eq!(run(&connection, Act::Select(999)).await.done, Some(false));

    let paused = run(&connection, Act::Pause(true)).await;
    assert_eq!(
        (paused.done, paused.now.unwrap().paused),
        (Some(true), true)
    );
    let resumed = run(&connection, Act::Pause(false)).await;
    assert!(!resumed.now.unwrap().paused);

    let deleted = run(&connection, Act::Delete(ids[1])).await;
    assert_eq!(deleted.done, Some(true));
    assert_eq!(deleted.now.unwrap().rows.len(), 1);
    assert_eq!(
        run(&connection, Act::Delete(ids[1])).await.done,
        Some(false)
    );

    let cleared = run(&connection, Act::Clear).await;
    assert_eq!(
        (cleared.done, cleared.now.unwrap().rows.len()),
        (Some(true), 0)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_history_that_is_not_running_gives_nothing() {
    let bus = PrivateBus::start();
    let answer = run(&bus.connect().await, Act::Clear).await;
    assert_eq!(answer.done, Some(false));
    assert!(answer.now.is_none());
}
