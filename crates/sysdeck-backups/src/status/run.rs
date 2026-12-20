//! The key that asks for a copy of the source the cursor is on, now (`RunSourceNow` of the service). It
//! is asked about first, because a copy is work that the machine does for hours and a key that is
//! pressed by mistake must not start one; and what comes of it is said, because the service answers
//! when the run has begun and not when it ends: the status is read again to follow it.

use std::sync::Arc;

use sysdeck_panel::Job;

use super::{ID, StatusPanel};
use crate::{jobs::limited_run, model::Failure};

/// What the person is told after they asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Started(String),
    NotStarted(String, Failure),
}

/// What the task tells the panel.
pub(super) struct Ran {
    pub source: String,
    pub result: Result<String, Failure>,
}

impl StatusPanel {
    /// `b`: asks whether to copy the source that the cursor is on.
    pub(super) fn ask_run(&mut self) {
        self.outcome = None;
        self.ask = self.name_at_cursor();
    }

    /// The answer to the question: `y` is the only yes.
    pub(super) fn answer_run(&mut self, yes: bool) -> Vec<Job> {
        let Some(source) = self.ask.take() else {
            return vec![];
        };
        if !yes {
            return vec![];
        }
        let client = Arc::clone(&self.client);
        vec![Job::new(ID, move |out| async move {
            let result = limited_run(client.run_now(&source)).await;
            out.send(Ran { source, result }).await;
        })]
    }

    pub(super) fn ran(&mut self, ran: Ran) {
        self.outcome = Some(match ran.result {
            Ok(_) => Outcome::Started(ran.source),
            Err(failure) => Outcome::NotStarted(ran.source, failure),
        });
    }
}
