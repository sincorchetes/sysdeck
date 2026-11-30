//! Test doubles shared by the integration tests; each test file uses some of them.
#![allow(dead_code)]

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_core::{host::process::ProcessSnapshot, netfilter::Rule};
use sysdeck_testutil::PrivateBus;
use sysdeckd::{
    authorizer::{AuthError, Authorizer},
    processes::{ProcessError, ProcessList},
    source::{RuleError, RuleSource},
};
use zbus::{Connection, OwnedVariant, interface};

/// An authorizer that lets everyone do everything.
pub struct AllowAll;

impl Authorizer for AllowAll {
    async fn check(&self, _: &str, _: &str, _: bool) -> Result<(), AuthError> {
        Ok(())
    }
}

/// One question as an authorizer received it: caller, action and `interactive`.
pub type Question = (String, String, bool);

/// An authorizer with a fixed answer that remembers what it was asked.
pub struct Scripted {
    pub answer: Result<(), AuthError>,
    pub asked: Arc<Mutex<Vec<Question>>>,
}

impl Scripted {
    pub fn new(answer: Result<(), AuthError>) -> Self {
        Self {
            answer,
            asked: Arc::default(),
        }
    }
}

impl Authorizer for Scripted {
    async fn check(&self, caller: &str, action: &str, interactive: bool) -> Result<(), AuthError> {
        self.asked
            .lock()
            .unwrap()
            .push((caller.into(), action.into(), interactive));
        self.answer.clone()
    }
}

/// A rule source that counts how often it is read, so a refused call can be shown
/// not to have touched it.
pub struct Counting(pub Arc<Mutex<usize>>);

impl RuleSource for Counting {
    async fn rules(&self) -> Result<Vec<Rule>, RuleError> {
        *self.0.lock().unwrap() += 1;
        Ok(vec![])
    }
}

/// A process list that counts how often it is read, like [`Counting`] for the rules.
pub struct CountingList(pub Arc<Mutex<usize>>, pub ProcessSnapshot);

impl ProcessList for CountingList {
    async fn snapshot(&self) -> Result<ProcessSnapshot, ProcessError> {
        *self.0.lock().unwrap() += 1;
        Ok(self.1.clone())
    }
}

/// What a fake polkit saw in one `CheckAuthorization` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub subject_kind: String,
    pub caller: String,
    pub action: String,
    pub flags: u32,
}

/// A stand-in for `org.freedesktop.PolicyKit1.Authority` with a fixed answer.
pub struct FakePolkit {
    pub answer: (bool, bool),
    pub asked: Arc<Mutex<Vec<Asked>>>,
}

#[interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl FakePolkit {
    fn check_authorization(
        &self,
        subject: (String, HashMap<String, OwnedVariant>),
        action_id: String,
        _details: HashMap<String, String>,
        flags: u32,
        _cancellation_id: String,
    ) -> (bool, bool, HashMap<String, String>) {
        let (subject_kind, details) = subject;
        let caller = details
            .get("name")
            .cloned()
            .and_then(|name| String::try_from(name).ok())
            .unwrap_or_default();
        self.asked.lock().unwrap().push(Asked {
            subject_kind,
            caller,
            action: action_id,
            flags,
        });
        (self.answer.0, self.answer.1, HashMap::new())
    }
}

/// Serves a fake polkit on `bus`; keep the connection alive while it is needed.
pub async fn serve_polkit(
    bus: &PrivateBus,
    answer: (bool, bool),
) -> (Connection, Arc<Mutex<Vec<Asked>>>) {
    let asked = Arc::new(Mutex::new(vec![]));
    let polkit = FakePolkit {
        answer,
        asked: asked.clone(),
    };
    let conn = bus
        .builder()
        .name("org.freedesktop.PolicyKit1")
        .serve_at("/org/freedesktop/PolicyKit1/Authority", polkit)
        .build()
        .await
        .unwrap();
    (conn, asked)
}
