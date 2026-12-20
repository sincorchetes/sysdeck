//! A client of the tests: it answers what it was told to and writes down what it was asked.

use std::{collections::HashMap, sync::Mutex};

use crate::{
    client::{Answer, BackupsClient},
    model::{Delivered, Entry, Failure, Listing, Pin, Snapshot},
};

pub struct Fake {
    pub snapshots: Mutex<Result<Listing<Snapshot>, Failure>>,
    /// The folders, by path.
    pub trees: Mutex<HashMap<String, Result<Listing<Entry>, Failure>>>,
    pub restore: Mutex<Result<Delivered, Failure>>,
    pub calls: Mutex<Vec<String>>,
    pub restored: Mutex<Vec<Pin>>,
}

impl Fake {
    pub fn new() -> Self {
        Self {
            snapshots: Mutex::new(Ok(listing(vec![]))),
            trees: Mutex::new(HashMap::new()),
            restore: Mutex::new(Ok(Delivered::default())),
            calls: Mutex::new(Vec::new()),
            restored: Mutex::new(Vec::new()),
        }
    }

    fn note(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
}

pub fn listing<T>(rows: Vec<T>) -> Listing<T> {
    Listing {
        rows,
        truncated: false,
        hidden: 0,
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

    fn restore(&self, pin: &Pin) -> Answer<'_, Delivered> {
        self.note(format!("restore {}", pin.path));
        self.restored.lock().unwrap().push(pin.clone());
        let answer = self.restore.lock().unwrap().clone();
        Box::pin(async move { answer })
    }
}
