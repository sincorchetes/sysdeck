//! A client of the tests: it answers what it was told to and writes down what it was asked.

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};

use crate::{
    client::{Answer, BackupsClient},
    model::{Entry, Failure, JobState, Listing, Pin, Snapshot, Status},
};

pub struct Fake {
    pub snapshots: Mutex<Result<Listing<Snapshot>, Failure>>,
    /// The folders, by path.
    pub trees: Mutex<HashMap<String, Result<Listing<Entry>, Failure>>>,
    /// What beginning a restore says.
    pub start: Mutex<Result<String, Failure>>,
    /// What the job says each time it is asked, in order; the last one is said for ever after.
    pub statuses: Mutex<VecDeque<Result<Status, Failure>>>,
    pub cancel: Mutex<Result<(), Failure>>,
    /// The lines of `Status`.
    pub report: Mutex<Result<Vec<String>, Failure>>,
    /// What asking for a run says.
    pub ran: Mutex<Result<String, Failure>>,
    pub calls: Mutex<Vec<String>>,
    pub started: Mutex<Vec<Pin>>,
}

impl Fake {
    pub fn new() -> Self {
        Self {
            snapshots: Mutex::new(Ok(listing(vec![]))),
            trees: Mutex::new(HashMap::new()),
            start: Mutex::new(Ok("00000000000000ab".into())),
            statuses: Mutex::new(VecDeque::from([Ok(running(0, 0))])),
            cancel: Mutex::new(Ok(())),
            report: Mutex::new(Ok(Vec::new())),
            ran: Mutex::new(Ok("started 00000000000000ab".into())),
            calls: Mutex::new(Vec::new()),
            started: Mutex::new(Vec::new()),
        }
    }

    fn note(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    /// Says these, one for each time that the job is asked about.
    pub fn say(&self, statuses: Vec<Result<Status, Failure>>) {
        *self.statuses.lock().unwrap() = statuses.into();
    }
}

pub fn listing<T>(rows: Vec<T>) -> Listing<T> {
    Listing {
        rows,
        truncated: false,
        hidden: 0,
    }
}

pub fn running(files: u64, bytes: u64) -> Status {
    Status {
        state: JobState::Running,
        files,
        bytes,
    }
}

pub fn ended(state: JobState) -> Status {
    Status {
        state,
        files: 0,
        bytes: 0,
    }
}

impl BackupsClient for Fake {
    fn snapshots(&self) -> Answer<'_, Listing<Snapshot>> {
        self.note("snapshots".into());
        let answer = self.snapshots.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn tree(&self, snapshot: &str, path: &str) -> Answer<'_, Listing<Entry>> {
        self.note(format!("tree {snapshot} {path}"));
        let answer = self
            .trees
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .unwrap_or(Err(Failure::Missing));
        Box::pin(async move { answer })
    }

    fn start(&self, pin: &Pin) -> Answer<'_, String> {
        self.note(format!("start {}", pin.path));
        self.started.lock().unwrap().push(pin.clone());
        let answer = self.start.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn status(&self, job: &str) -> Answer<'_, Status> {
        self.note(format!("status {job}"));
        let mut statuses = self.statuses.lock().unwrap();
        let answer = if statuses.len() > 1 {
            statuses.pop_front()
        } else {
            statuses.front().cloned()
        }
        .unwrap_or(Err(Failure::Missing));
        Box::pin(async move { answer })
    }

    fn cancel(&self, job: &str) -> Answer<'_, ()> {
        self.note(format!("cancel {job}"));
        let answer = *self.cancel.lock().unwrap();
        Box::pin(async move { answer })
    }

    fn report(&self) -> Answer<'_, Vec<String>> {
        self.note("report".into());
        let answer = self.report.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn run_now(&self, source: &str) -> Answer<'_, String> {
        self.note(format!("run {source}"));
        let answer = self.ran.lock().unwrap().clone();
        Box::pin(async move { answer })
    }
}
