use std::time::Duration;

use sysdeck_panel::Update;
use tokio::time::timeout;

use super::*;
use crate::testing::{Fake, entry, page, run};

const WAIT: Duration = Duration::from_secs(5);
/// Fast enough to follow in a test.
const EVERY: Duration = Duration::from_millis(20);

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    *update.message.downcast::<Message>().unwrap()
}

fn start(fake: &Arc<Fake>) -> (mpsc::Sender<Request>, mpsc::Receiver<Update>) {
    let (requests, request_rx) = mpsc::channel(8);
    let (tx, updates) = mpsc::channel(32);
    tokio::spawn(watch(fake.clone(), request_rx, Outbox::new(ID, tx), EVERY));
    (requests, updates)
}

fn load(generation: u64, follow: bool) -> Request {
    Request::Load {
        generation,
        filter: Filter::default(),
        follow,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_is_answered_with_the_number_it_came_with() {
    let fake = Arc::new(Fake::new(Ok(page(run(1, 3), true))));
    let (requests, mut updates) = start(&fake);
    requests.send(load(7, false)).await.unwrap();
    let Message::Page {
        generation,
        page,
        older,
    } = next(&mut updates).await
    else {
        panic!("a page was expected");
    };
    assert_eq!((generation, older, page.entries.len()), (7, false, 3));
}

#[tokio::test(flavor = "multi_thread")]
async fn older_entries_are_asked_from_the_position_given_and_come_marked_as_older() {
    let fake = Arc::new(Fake::new(Ok(page(run(10, 3), false))));
    *fake.older.lock().unwrap() = Ok(page(run(1, 3), true));
    let (requests, mut updates) = start(&fake);
    requests
        .send(Request::Older {
            generation: 2,
            filter: Filter::default(),
            before: run(10, 1)[0].position.clone(),
        })
        .await
        .unwrap();
    let Message::Page {
        generation,
        older,
        page,
    } = next(&mut updates).await
    else {
        panic!("a page was expected");
    };
    assert_eq!((generation, older, page.exhausted), (2, true, true));
    assert_eq!(*fake.calls.lock().unwrap(), ["older cursor-10"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn while_following_what_is_new_is_told_once_after_the_last_entry_shown() {
    let fake = Arc::new(Fake::new(Ok(page(run(1, 3), true))));
    let (requests, mut updates) = start(&fake);
    requests.send(load(1, true)).await.unwrap();
    let _ = next(&mut updates).await;
    *fake.tail.lock().unwrap() = vec![entry(4, 6, "a.service", "new one")];
    let Message::Tail {
        generation,
        entries,
    } = next(&mut updates).await
    else {
        panic!("a tail was expected");
    };
    assert_eq!((generation, entries.len()), (1, 1));
    *fake.tail.lock().unwrap() = vec![entry(5, 6, "a.service", "newer")];
    let _ = next(&mut updates).await;
    let calls = fake.calls.lock().unwrap().clone();
    assert!(calls.contains(&"after cursor-3".to_owned()), "{calls:?}");
    assert!(
        calls.contains(&"after cursor-4".to_owned()),
        "it moved on: {calls:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn it_stops_asking_when_following_is_turned_off_and_starts_again_when_it_is_turned_on() {
    let fake = Arc::new(Fake::new(Ok(page(run(1, 2), true))));
    let (requests, mut updates) = start(&fake);
    requests.send(load(1, false)).await.unwrap();
    let _ = next(&mut updates).await;
    *fake.tail.lock().unwrap() = vec![entry(3, 6, "a.service", "late")];
    assert!(
        timeout(Duration::from_millis(200), updates.recv())
            .await
            .is_err(),
        "not following"
    );
    requests.send(Request::Follow(true)).await.unwrap();
    assert!(matches!(next(&mut updates).await, Message::Tail { .. }));
    requests.send(Request::Follow(false)).await.unwrap();
    *fake.tail.lock().unwrap() = vec![entry(4, 6, "a.service", "later")];
    assert!(
        timeout(Duration::from_millis(200), updates.recv())
            .await
            .is_err(),
        "not following again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_that_finds_nothing_follows_from_the_start_and_a_new_load_follows_the_new_filter() {
    let fake = Arc::new(Fake::new(Ok(page(vec![], true))));
    let (requests, mut updates) = start(&fake);
    requests.send(load(1, true)).await.unwrap();
    let _ = next(&mut updates).await;
    *fake.newest.lock().unwrap() = Ok(page(run(1, 2), true));
    let Message::Tail { entries, .. } = next(&mut updates).await else {
        panic!("what appeared is new");
    };
    assert_eq!(entries.len(), 2);
    requests
        .send(Request::Load {
            generation: 2,
            filter: Filter {
                text: Some("x".into()),
                ..Filter::default()
            },
            follow: true,
        })
        .await
        .unwrap();
    loop {
        if let Message::Page { generation: 2, .. } = next(&mut updates).await {
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_journal_that_cannot_be_read_is_told_with_the_number_of_the_request() {
    let fake = Arc::new(Fake::new(Err(Trouble::Unreadable)));
    let (requests, mut updates) = start(&fake);
    requests.send(load(3, true)).await.unwrap();
    let Message::Trouble {
        generation,
        trouble,
    } = next(&mut updates).await
    else {
        panic!("a trouble was expected");
    };
    assert_eq!((generation, trouble), (3, Trouble::Unreadable));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_ends_when_the_panel_is_gone() {
    let fake = Arc::new(Fake::new(Ok(page(vec![], true))));
    let (requests, request_rx) = mpsc::channel(1);
    let (tx, updates) = mpsc::channel(8);
    let task = tokio::spawn(watch(fake, request_rx, Outbox::new(ID, tx), EVERY));
    drop(requests);
    drop(updates);
    assert!(timeout(WAIT, task).await.is_ok());
}
