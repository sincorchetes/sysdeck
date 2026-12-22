//! The fakes of the tests: a service of the system that answers what it is told, a notice that is kept,
//! and choices that do not change.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use sysdeck_backup_watch::{ask::Summaries, say::Say};
use sysdeck_core::backups::summary::{Health, Summary};

/// A summary that says only what the test cares for.
pub fn summary(health: Health) -> Summary {
    Summary {
        health,
        sources: 3,
        ..Summary::default()
    }
}

/// What the service of the system answers, one answer for each ask, and the last one forever.
pub struct Answers {
    answers: Mutex<Vec<Option<Summary>>>,
    pub asked: Mutex<u32>,
}

impl Answers {
    pub fn new(answers: Vec<Option<Summary>>) -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new(answers),
            asked: Mutex::new(0),
        })
    }
}

impl Summaries for Answers {
    fn summary(&self) -> BoxFuture<'_, Option<Summary>> {
        *self.asked.lock().unwrap() += 1;
        let mut answers = self.answers.lock().unwrap();
        let next = if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0]
        };
        Box::pin(async move { next })
    }
}

/// The notices that were told, as `(title, body)`.
#[derive(Default)]
pub struct Told(pub Mutex<Vec<(String, String)>>);

impl Say for Told {
    fn say<'a>(&'a self, summary: &'a str, body: &'a str) -> BoxFuture<'a, ()> {
        self.0
            .lock()
            .unwrap()
            .push((summary.to_owned(), body.to_owned()));
        Box::pin(async {})
    }
}
