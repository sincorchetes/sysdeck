//! A stand-in for polkit on a private bus, for the tests of the services that ask it.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use serde::Serialize;
use zbus::{Connection, OwnedVariant, fdo, interface, zvariant::Type};

use crate::PrivateBus;

/// What a fake polkit saw in one `CheckAuthorization` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub subject_kind: String,
    pub caller: String,
    pub action: String,
    pub flags: u32,
}

/// `AuthorizationResult`: polkit answers with **one struct** `(bba{ss})`, not three values, and
/// the real clients (PackageKit's, in C) refuse anything else.
#[derive(Serialize, Type)]
struct AuthorizationResult {
    authorized: bool,
    challenge: bool,
    details: HashMap<String, String>,
}

/// `org.freedesktop.PolicyKit1.Authority` with a fixed answer: authorized, and needs
/// authentication.
pub struct FakePolkit {
    pub answer: (bool, bool),
    pub asked: Arc<Mutex<Vec<Asked>>>,
    /// The details of each question, sorted by key.
    pub details: Details,
    /// Whether the caller is one polkit takes details from (root, or the owner of the action).
    /// From any other, the real polkit refuses the whole question with an error.
    pub trusts_details: bool,
}

/// The details that a fake polkit was given, one list for each question.
pub type Details = Arc<Mutex<Vec<Vec<(String, String)>>>>;

#[interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl FakePolkit {
    fn check_authorization(
        &self,
        subject: (String, HashMap<String, OwnedVariant>),
        action_id: String,
        details: HashMap<String, String>,
        flags: u32,
        _cancellation_id: String,
    ) -> fdo::Result<(AuthorizationResult,)> {
        if !details.is_empty() && !self.trusts_details {
            return Err(fdo::Error::Failed(
                "Only trusted callers (e.g. uid 0 or an action owner) can use \
                 CheckAuthorization() and pass details"
                    .into(),
            ));
        }
        let mut given: Vec<(String, String)> = details.into_iter().collect();
        given.sort();
        self.details.lock().unwrap().push(given);
        let (subject_kind, named) = subject;
        let caller = named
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
        // In a one-element tuple: a struct alone would be sent as its fields, three arguments.
        Ok((AuthorizationResult {
            authorized: self.answer.0,
            challenge: self.answer.1,
            details: HashMap::new(),
        },))
    }
}

/// The `$(key)` names in the message of `action` in the text of a policy file. Polkit fills them
/// from the details of the question, and shows a `$(key)` it was not given as it is written: a
/// service is tested to give every one of them, and no other.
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

/// Serves a fake polkit on `bus`; keep the connection alive while it is needed.
pub async fn serve_polkit(
    bus: &PrivateBus,
    answer: (bool, bool),
) -> (Connection, Arc<Mutex<Vec<Asked>>>) {
    let (conn, asked, _) = serve_polkit_with_details(bus, answer, true).await;
    (conn, asked)
}

/// The same, giving also the details of each question. With `trusts_details` false it is a
/// polkit for which the caller is not the owner of the action: a question with details is an
/// error.
pub async fn serve_polkit_with_details(
    bus: &PrivateBus,
    answer: (bool, bool),
    trusts_details: bool,
) -> (Connection, Arc<Mutex<Vec<Asked>>>, Details) {
    let asked = Arc::new(Mutex::new(vec![]));
    let details = Details::default();
    let polkit = FakePolkit {
        answer,
        asked: asked.clone(),
        details: details.clone(),
        trusts_details,
    };
    let conn = bus
        .builder()
        .name("org.freedesktop.PolicyKit1")
        .serve_at("/org/freedesktop/PolicyKit1/Authority", polkit)
        .build()
        .await
        .unwrap();
    (conn, asked, details)
}

#[cfg(test)]
mod tests {
    use super::message_keys;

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
}
