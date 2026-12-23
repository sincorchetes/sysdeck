//! Why a call to NetworkManager failed, in terms the user can act on.

use zbus::fdo;

/// Why the state could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// NetworkManager is not running (or not installed).
    Unavailable,
    Other(String),
}

/// Sorts a failed reading into what the user can do about it.
pub fn failure(error: &zbus::Error) -> Failure {
    match error {
        zbus::Error::FDO(e) => match **e {
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => Failure::Unavailable,
            _ => Failure::Other(error.to_string()),
        },
        _ => Failure::Other(error.to_string()),
    }
}

/// The reason NetworkManager gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    }
}
