//! Whether a caller may do something. The D-Bus services only know this trait, so
//! polkit (see [`crate::polkit`]) can be swapped or faked.

use std::{fmt, future::Future};

use zbus::{fdo, message::Header};

use crate::details::Details;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Not allowed, and authenticating would not change that.
    NotAuthorized,
    /// Not allowed yet, but the user could authenticate.
    AuthenticationRequired,
    /// The question could not be answered; the caller is refused all the same.
    Failed(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAuthorized => f.write_str("not authorized"),
            Self::AuthenticationRequired => f.write_str("authentication is required"),
            Self::Failed(reason) => write!(f, "could not check the authorization: {reason}"),
        }
    }
}

impl std::error::Error for AuthError {}

pub trait Authorizer {
    /// Whether the bus connection `caller` (its unique name) may do `action`.
    /// `interactive` allows the answer to involve asking the user to authenticate;
    /// a periodic read passes `false`, so it never opens a prompt.
    fn check(
        &self,
        caller: &str,
        action: &str,
        interactive: bool,
    ) -> impl Future<Output = Result<(), AuthError>> + Send;

    /// The same question, said with what the request is about, for the words that the user
    /// is shown. An authorizer that shows nothing asks the plain question.
    fn check_for(
        &self,
        caller: &str,
        action: &str,
        _details: &Details,
        interactive: bool,
    ) -> impl Future<Output = Result<(), AuthError>> + Send {
        self.check(caller, action, interactive)
    }
}

/// Refuses the method call unless the caller named in `header` may do `action`.
pub async fn require(
    authorizer: &impl Authorizer,
    header: &Header<'_>,
    action: &str,
    interactive: bool,
) -> fdo::Result<()> {
    require_for(authorizer, header, action, &Details::none(), interactive).await
}

/// The same, telling the user what the request is about: `details` fill the `$(key)` of the
/// message of `action`. An action whose message has a `$(key)` is asked with that key.
pub async fn require_for(
    authorizer: &impl Authorizer,
    header: &Header<'_>,
    action: &str,
    details: &Details,
    interactive: bool,
) -> fdo::Result<()> {
    let caller = header
        .sender()
        .ok_or_else(|| fdo::Error::AccessDenied("the caller has no bus name".into()))?;
    authorizer
        .check_for(caller.as_str(), action, details, interactive)
        .await
        .map_err(to_dbus_error)
}

/// `InteractiveAuthorizationRequired` is the D-Bus convention for "ask again with
/// interaction allowed".
fn to_dbus_error(error: AuthError) -> fdo::Error {
    let message = error.to_string();
    match error {
        AuthError::NotAuthorized => fdo::Error::AccessDenied(message),
        AuthError::AuthenticationRequired => fdo::Error::InteractiveAuthorizationRequired(message),
        AuthError::Failed(_) => fdo::Error::Failed(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_is_its_own_dbus_error() {
        assert!(matches!(
            to_dbus_error(AuthError::NotAuthorized),
            fdo::Error::AccessDenied(_)
        ));
        assert!(matches!(
            to_dbus_error(AuthError::AuthenticationRequired),
            fdo::Error::InteractiveAuthorizationRequired(_)
        ));
        assert!(matches!(
            to_dbus_error(AuthError::Failed("x".into())),
            fdo::Error::Failed(_)
        ));
    }

    #[test]
    fn the_messages_say_what_happened() {
        assert!(
            AuthError::NotAuthorized
                .to_string()
                .contains("not authorized")
        );
        assert!(
            AuthError::AuthenticationRequired
                .to_string()
                .contains("authentication")
        );
        assert!(
            AuthError::Failed("no polkit".into())
                .to_string()
                .contains("no polkit")
        );
    }
}
