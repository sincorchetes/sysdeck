//! Test doubles shared by the integration tests; each test file uses some of them.
#![allow(dead_code, unused_imports)]

use std::sync::{Arc, Mutex};

pub use sysdeck_authz::testing::{AllowAll, Scripted};
use sysdeck_core::{host::process::ProcessSnapshot, netfilter::Rule};
use sysdeckd::{
    processes::{ProcessError, ProcessList},
    source::{RuleError, RuleSource},
};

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
