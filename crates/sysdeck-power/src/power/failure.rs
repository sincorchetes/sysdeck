//! Why a call to the bus failed, in words the user can act on.

use zbus::fdo;

/// Why the state could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// `power-profiles-daemon` is not running (or not installed).
    Unavailable,
    Other(String),
}

/// Sorts a failed reading into what the user can do about it.
pub fn failure(error: &zbus::Error) -> Failure {
    match error {
        zbus::Error::FDO(e)
            if matches!(
                **e,
                fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_)
            ) =>
        {
            Failure::Unavailable
        }
        zbus::Error::MethodError(name, _, _)
            if matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.ServiceUnknown"
                    | "org.freedesktop.DBus.Error.NameHasNoOwner"
            ) =>
        {
            Failure::Unavailable
        }
        other => Failure::Other(other.to_string()),
    }
}

/// The reason the daemon or polkit gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    }
}
