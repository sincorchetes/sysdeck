#![allow(clippy::unwrap_used)]

use std::time::Duration;

use sysdeck_panel::Update;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::*;

use crate::testing::{FakeScanner, Place};

/// A running job and the two ends that talk to it.
pub(super) struct Running {
    pub(super) requests: mpsc::Sender<Request>,
    pub(super) updates: mpsc::Receiver<Update>,
    pub(super) handle: JoinHandle<()>,
}

impl Running {
    pub(super) fn start(plan: Option<Plan>, scanner: Arc<dyn Scanner>) -> Self {
        let (requests, waiting) = mpsc::channel(64);
        let (tx, updates) = mpsc::channel(64);
        let handle = tokio::spawn(watch(plan, scanner, waiting, Outbox::new(ID, tx)));
        Self {
            requests,
            updates,
            handle,
        }
    }

    pub(super) async fn ask(&self, request: Request) {
        self.requests.send(request).await.unwrap();
    }

    /// The next thing the job says, or none if it says nothing for a long while.
    pub(super) async fn next(&mut self) -> Option<Message> {
        let update = time::timeout(Duration::from_secs(30), self.updates.recv())
            .await
            .ok()??;
        assert_eq!(update.panel, ID);
        Some(*update.message.downcast::<Message>().unwrap())
    }

    pub(super) async fn rows(&mut self, text: &str, seq: u64) -> Vec<String> {
        self.ask(Request::Search {
            seq,
            text: text.to_owned(),
        })
        .await;
        loop {
            match self.next().await.unwrap() {
                Message::Results { seq: got, rows } if got == seq => {
                    return rows.into_iter().map(|row| row.path).collect();
                }
                Message::Index(_) | Message::Results { .. } => {}
                other => panic!("not a result: {other:?}"),
            }
        }
    }
}

pub(super) fn summary_of(state: Option<Message>) -> Option<Summary> {
    match state {
        Some(Message::Index(IndexState::Ready(summary))) => Some(summary),
        _ => None,
    }
}

#[tokio::test]
async fn without_a_home_it_says_so_and_ends_when_it_is_not_asked_any_more() {
    let mut job = Running::start(None, FakeScanner::ok());
    assert!(matches!(
        job.next().await,
        Some(Message::Index(IndexState::NoHome))
    ));
    job.ask(Request::Search {
        seq: 1,
        text: "x".into(),
    })
    .await;
    drop(job.requests);
    job.handle.await.unwrap();
}

#[tokio::test]
async fn no_index_is_said_and_a_search_has_nothing_to_look_in() {
    let place = Place::new();
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    assert!(matches!(
        job.next().await,
        Some(Message::Index(IndexState::Missing))
    ));
    assert_eq!(job.rows("anything", 1).await, Vec::<String>::new());
}

#[tokio::test]
async fn an_index_is_read_and_searched_and_the_order_is_the_one_of_the_search() {
    let place = Place::new();
    place.write(&[
        "docs/",
        "docs/report.txt",
        "x/annual-report.txt",
        "report/",
        "notes.md",
    ]);
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    let summary = summary_of(job.next().await).unwrap();
    assert_eq!(
        (summary.entries, summary.scanned_at, summary.partial),
        (5, 1_000, false)
    );
    assert_eq!(
        job.rows("report", 7).await,
        ["report", "docs/report.txt", "x/annual-report.txt"]
    );
    job.ask(Request::Search {
        seq: 8,
        text: "docs report".into(),
    })
    .await;
    let Some(Message::Results { seq, rows }) = job.next().await else {
        panic!("no results")
    };
    assert_eq!(seq, 8);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, Kind::File);
}

#[tokio::test]
async fn a_question_that_cannot_be_asked_has_no_results() {
    let place = Place::new();
    place.write(&["a"]);
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    assert!(job.rows("   ", 1).await.is_empty());
    assert!(job.rows("a b c d e f g h i", 2).await.is_empty());
}

#[tokio::test]
async fn a_file_that_is_not_an_index_is_said_and_the_search_goes_on_without_it() {
    let place = Place::new();
    std::fs::create_dir_all(&place.plan.folder).unwrap();
    std::fs::write(place.plan.folder.join(FILE_NAME), "not an index").unwrap();
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    let Some(Message::Index(IndexState::Unreadable(why))) = job.next().await else {
        panic!("not unreadable");
    };
    assert!(!why.is_empty());
    assert!(job.rows("a", 1).await.is_empty());
}

#[tokio::test]
async fn an_index_that_changed_is_read_again_before_the_next_search_and_said() {
    let place = Place::new();
    place.write(&["old.txt"]);
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    assert_eq!(job.rows("txt", 1).await, ["old.txt"]);
    std::thread::sleep(Duration::from_millis(20));
    place.write(&["new.txt", "newer.txt"]);
    job.ask(Request::Search {
        seq: 2,
        text: "txt".into(),
    })
    .await;
    assert_eq!(summary_of(job.next().await).map(|s| s.entries), Some(2));
    let Some(Message::Results { seq: 2, rows }) = job.next().await else {
        panic!("no results")
    };
    assert_eq!(rows.len(), 2);
}

#[test]
fn of_a_batch_only_the_last_search_is_made_and_the_rest_keeps_its_order() {
    let search = |seq| Request::Search {
        seq,
        text: seq.to_string(),
    };
    let check = Request::Check {
        path: "a".into(),
        kind: Kind::File,
        then: Then::Copy,
    };
    let batch = vec![
        search(1),
        check.clone(),
        search(2),
        Request::Scan,
        search(3),
    ];
    assert_eq!(
        coalesced(batch),
        vec![check.clone(), Request::Scan, search(3)]
    );
    assert_eq!(coalesced(vec![search(1)]), vec![search(1)]);
    assert_eq!(
        coalesced(vec![check.clone(), Request::Scan]),
        vec![check, Request::Scan]
    );
    assert_eq!(coalesced(vec![]), vec![]);
    assert_eq!(coalesced(vec![search(1), search(2)]), vec![search(2)]);
}

#[tokio::test]
async fn a_search_typed_over_is_not_made() {
    let place = Place::new();
    place.write(&["alpha", "beta"]);
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    for seq in 1..=5 {
        job.ask(Request::Search {
            seq,
            text: "a".into(),
        })
        .await;
    }
    let mut seen = Vec::new();
    while let Some(Message::Results { seq, .. }) = job.next().await {
        seen.push(seq);
        if seq == 5 {
            break;
        }
    }
    assert_eq!(seen.last(), Some(&5));
    assert!(seen.len() <= 2, "{seen:?}");
}
