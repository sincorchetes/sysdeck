//! Authorization through polkit: asks `org.freedesktop.PolicyKit1` whether a bus
//! caller may do one of the `org.sysdeck.*` actions.

use std::collections::HashMap;

use zbus::{Connection, Variant};

use crate::{
    authorizer::{AuthError, Authorizer},
    details::Details,
};

const NO_FLAGS: u32 = 0;
const ALLOW_USER_INTERACTION: u32 = 1;

/// A polkit subject: its kind and the details that name it.
type Subject<'a> = (&'a str, HashMap<&'a str, Variant<'a>>);

/// What polkit answers: authorized, needs authentication, and extra details.
type Answer = (bool, bool, HashMap<String, String>);

#[zbus::proxy(
    interface = "org.freedesktop.PolicyKit1.Authority",
    default_service = "org.freedesktop.PolicyKit1",
    default_path = "/org/freedesktop/PolicyKit1/Authority"
)]
trait Authority {
    fn check_authorization(
        &self,
        subject: Subject<'_>,
        action_id: &str,
        details: HashMap<&str, &str>,
        flags: u32,
        cancellation_id: &str,
    ) -> zbus::Result<Answer>;
}

#[derive(Clone)]
pub struct PolkitAuthorizer {
    conn: Connection,
}

impl PolkitAuthorizer {
    /// `conn` is the system bus connection the questions are asked over.
    pub fn new(conn: Connection) -> Self {
        Self { conn }
    }
}

impl PolkitAuthorizer {
    async fn ask(
        &self,
        caller: &str,
        action: &str,
        details: &Details,
        interactive: bool,
    ) -> Result<(), AuthError> {
        let subject = (
            "system-bus-name",
            HashMap::from([("name", Variant::from(caller))]),
        );
        let flags = if interactive {
            ALLOW_USER_INTERACTION
        } else {
            NO_FLAGS
        };
        let authority = AuthorityProxy::new(&self.conn).await.map_err(failed)?;
        let (authorized, challenge, _) = authority
            .check_authorization(subject, action, details.pairs().collect(), flags, "")
            .await
            .map_err(failed)?;
        decide(authorized, challenge)
    }
}

impl Authorizer for PolkitAuthorizer {
    async fn check(&self, caller: &str, action: &str, interactive: bool) -> Result<(), AuthError> {
        self.ask(caller, action, &Details::none(), interactive)
            .await
    }

    /// Polkit refuses the whole question, with an error, when details come from a caller that
    /// is neither root nor the owner of the action. A service that is not the owner of its
    /// action is a mistake of the packaging, and must not be a service that authorizes nothing:
    /// the question is then asked again without details, and the journal says why. Whatever
    /// polkit answers to that is the answer; the user sees the message with its `$(key)`.
    async fn check_for(
        &self,
        caller: &str,
        action: &str,
        details: &Details,
        interactive: bool,
    ) -> Result<(), AuthError> {
        match self.ask(caller, action, details, interactive).await {
            Err(AuthError::Failed(why)) if !details.is_empty() => {
                eprintln!(
                    "sysdeck-authz: polkit did not take the details of {action} ({why}): \
                     asked again without them"
                );
                self.ask(caller, action, &Details::none(), interactive)
                    .await
            }
            answer => answer,
        }
    }
}

fn failed(error: zbus::Error) -> AuthError {
    AuthError::Failed(error.to_string())
}

fn decide(authorized: bool, challenge: bool) -> Result<(), AuthError> {
    match (authorized, challenge) {
        (true, _) => Ok(()),
        (false, true) => Err(AuthError::AuthenticationRequired),
        (false, false) => Err(AuthError::NotAuthorized),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polkit_answers_map_to_a_decision() {
        assert_eq!(decide(true, false), Ok(()));
        assert_eq!(decide(true, true), Ok(()), "authorized wins");
        assert_eq!(decide(false, true), Err(AuthError::AuthenticationRequired));
        assert_eq!(decide(false, false), Err(AuthError::NotAuthorized));
    }

    #[test]
    fn a_failed_question_keeps_its_reason() {
        let error = failed(zbus::Error::Failure("no polkit".into()));
        assert!(matches!(error, AuthError::Failed(reason) if reason.contains("no polkit")));
    }
}
