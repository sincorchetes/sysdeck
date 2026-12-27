//! Authorizers for the tests of the services that use this crate: one that lets
//! everyone in, and one with a fixed answer that remembers what it was asked.
//! Only built with the `testing` feature, which the test builds turn on.

use std::sync::{Arc, Mutex};

use crate::{AuthError, Authorizer, Details};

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
    /// What each question was about, in the order they were asked.
    pub told: Arc<Mutex<Vec<Details>>>,
}

impl Scripted {
    pub fn new(answer: Result<(), AuthError>) -> Self {
        Self {
            answer,
            asked: Arc::default(),
            told: Arc::default(),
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

    async fn check_for(
        &self,
        caller: &str,
        action: &str,
        details: &Details,
        interactive: bool,
    ) -> Result<(), AuthError> {
        self.told.lock().unwrap().push(details.clone());
        self.check(caller, action, interactive).await
    }
}
