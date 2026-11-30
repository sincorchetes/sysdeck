//! Test doubles shared by the integration tests; each test file uses some of them.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use sysdeck_authz::{AuthError, Authorizer};
use sysdeck_core::{host::process::ProcessSnapshot, netfilter::Rule};
use sysdeckd::{
    processes::{ProcessError, ProcessList},
    source::{RuleError, RuleSource},
};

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
