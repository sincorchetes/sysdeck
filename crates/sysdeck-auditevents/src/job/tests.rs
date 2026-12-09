use sysdeck_panel::Update;

use super::*;
use crate::record::Outcome;

/// A journal with the given records, or one that cannot be read.
pub struct Fake(pub Result<Vec<Record>, Trouble>);

impl Source for Fake {
    fn newest(&self) -> Result<Vec<Record>, Trouble> {
        self.0.clone()
    }
}

pub fn record(kind: &str, outcome: Outcome, user: &str, time: u64) -> Record {
    Record {
        time,
        kind: kind.into(),
        outcome,
        user: user.into(),
        what: "login /usr/sbin/sshd".into(),
        message: format!("{kind} pid=1 acct=\"{user}\""),
    }
}

async fn answer(fake: Fake) -> Reading {
    let (asks, waiting) = mpsc::channel(1);
    let (tx, mut updates) = mpsc::channel::<Update>(4);
    tokio::spawn(job(Arc::new(fake), waiting).into_future(tx));
    asks.send(()).await.unwrap();
    *updates
        .recv()
        .await
        .unwrap()
        .message
        .downcast::<Reading>()
        .unwrap()
}

#[tokio::test]
async fn each_ask_is_answered_with_what_the_journal_has() {
    let reading = answer(Fake(Ok(vec![record(
        "USER_LOGIN",
        Outcome::Success,
        "a",
        5,
    )])))
    .await;
    assert_eq!(reading.0.unwrap().len(), 1);
}

#[tokio::test]
async fn a_journal_that_cannot_be_read_is_reported_not_raised() {
    assert_eq!(
        answer(Fake(Err(Trouble::Unreadable))).await.0,
        Err(Trouble::Unreadable)
    );
}

#[tokio::test]
async fn the_job_ends_when_the_panel_is_gone() {
    let (asks, waiting) = mpsc::channel(1);
    let (tx, _updates) = mpsc::channel::<Update>(1);
    let done = tokio::spawn(job(Arc::new(Fake(Ok(vec![]))), waiting).into_future(tx));
    drop(asks);
    done.await.unwrap();
}
