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

/// The `$(key)` names in the message of `action` in the text of a policy file, sorted. Polkit
/// fills them from the details of the question, and shows a `$(key)` it was not given as it is
/// written.
pub fn message_keys(policy: &str, action: &str) -> Vec<String> {
    let message = policy
        .split("<action id=\"")
        .find_map(|block| block.strip_prefix(action)?.strip_prefix('"'))
        .and_then(|block| block.split_once("<message>"))
        .and_then(|(_, rest)| rest.split_once("</message>"))
        .map_or("", |(message, _)| message);
    let mut keys: Vec<String> = message
        .split("$(")
        .skip(1)
        .filter_map(|rest| rest.split_once(')'))
        .map(|(key, _)| key.to_owned())
        .collect();
    keys.sort();
    keys
}

/// Checks what the question number `at` of a scripted authorizer was about: it said `expected`,
/// and the keys it gave are exactly those that the message of `action` in `policy` names, so
/// that the user never reads a `$(key)` as it is written.
pub fn assert_told(
    told: &Arc<Mutex<Vec<Details>>>,
    at: usize,
    expected: &[(&str, &str)],
    policy: &str,
    action: &str,
) {
    let told = told.lock().unwrap();
    let said: Vec<(&str, &str)> = told[at].pairs().collect();
    assert_eq!(said, expected, "what the question said");
    let mut given: Vec<&str> = expected.iter().map(|(key, _)| *key).collect();
    given.sort_unstable();
    assert_eq!(
        given,
        message_keys(policy, action),
        "the keys of the message of {action}"
    );
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::{assert_told, message_keys};
    use crate::Details;

    fn told() -> Arc<Mutex<Vec<Details>>> {
        let details = Details::none().with("signal", "SIGTERM").with("pid", 7);
        Arc::new(Mutex::new(vec![details]))
    }

    const POLICY: &str = r#"
  <action id="org.example.one">
    <message>Authentication is required to send $(signal) to process $(pid)</message>
  </action>
  <action id="org.example.one.more">
    <message>Authentication is required for $(thing)</message>
  </action>
  <action id="org.example.plain">
    <message>Authentication is required</message>
  </action>"#;

    #[test]
    fn the_keys_of_a_message_are_those_of_its_action_and_no_other() {
        assert_eq!(message_keys(POLICY, "org.example.one"), ["pid", "signal"]);
        assert_eq!(message_keys(POLICY, "org.example.one.more"), ["thing"]);
        assert!(message_keys(POLICY, "org.example.plain").is_empty());
        assert!(message_keys(POLICY, "org.example.gone").is_empty());
        assert!(message_keys(POLICY, "org.example").is_empty(), "a prefix");
    }

    #[test]
    fn a_question_that_says_what_its_message_names_passes() {
        let said = [("signal", "SIGTERM"), ("pid", "7")];
        assert_told(&told(), 0, &said, POLICY, "org.example.one");
    }

    #[test]
    #[should_panic(expected = "what the question said")]
    fn a_question_that_said_something_else_fails() {
        let said = [("signal", "SIGKILL"), ("pid", "7")];
        assert_told(&told(), 0, &said, POLICY, "org.example.one");
    }

    #[test]
    #[should_panic(expected = "the keys of the message")]
    fn a_question_whose_keys_are_not_those_of_the_message_fails() {
        let said = [("signal", "SIGTERM"), ("pid", "7")];
        assert_told(&told(), 0, &said, POLICY, "org.example.one.more");
    }
}
