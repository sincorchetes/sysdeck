//! The unit and the connection that the tests of every layer share: a unit that says what it is told
//! to, and a log in which each side writes what it was asked, in order.

#![allow(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use sysdeck_backup_snap::{RunId, Source};

use super::{Freezer, Froze, Hold, Stop, Thawed};

pub(crate) type Log = Arc<Mutex<Vec<String>>>;

pub(crate) fn note(log: &Log, text: &str) {
    log.lock().unwrap().push(text.to_owned());
}

pub(crate) fn events(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

#[derive(Debug)]
pub(crate) struct FakeHold {
    pub(crate) log: Log,
    pub(crate) thawed: Option<Thawed>,
    pub(crate) done: bool,
}

impl Hold for FakeHold {
    fn thaw(mut self: Box<Self>) -> Thawed {
        note(&self.log, "thaw");
        self.done = true;
        self.thawed.take().unwrap()
    }
}

impl Drop for FakeHold {
    fn drop(&mut self) {
        if !self.done {
            note(&self.log, "closed without a thaw");
        }
    }
}

pub(crate) struct FakeFreezer {
    pub(crate) log: Log,
    pub(crate) answers: VecDeque<Result<Option<(usize, Thawed)>, Stop>>,
}

impl Freezer for FakeFreezer {
    fn freeze(&mut self, run: RunId, source: &Source) -> Result<Froze, Stop> {
        note(&self.log, &format!("freeze {run} {source}"));
        match self.answers.pop_front().unwrap()? {
            None => Ok(Froze::Nothing),
            Some((frozen, thawed)) => Ok(Froze::Ready {
                frozen,
                hold: Box::new(FakeHold {
                    log: self.log.clone(),
                    thawed: Some(thawed),
                    done: false,
                }),
            }),
        }
    }
}

/// What the unit answers to a freeze: `Ok(Some((machines, thaw)))` is `ready`, `Ok(None)` is `nothing`.
pub(crate) type Answer = Result<Option<(usize, Thawed)>, Stop>;

/// `ready 2`, and the thaw in time.
pub(crate) const FROZEN: Answer = Ok(Some((2, Thawed::Thawed)));
