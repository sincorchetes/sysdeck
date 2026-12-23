//! What an error of the bus means for the person.

use crate::model::Failure;

/// The names of the errors of the service (`sysdeck_core::backups::BACKUPS_ERROR_PREFIX`).
pub(super) const ERROR_PREFIX: &str = "org.sysdeck.Backups1.Error.";

/// What an error of the bus means for the person. Only the name of the error is read; its sentence
/// is the service's and is not shown.
pub fn failure_of(error: zbus::Error) -> Failure {
    match &error {
        zbus::Error::MethodError(name, _, _) => failure_named(name.as_str()),
        zbus::Error::FDO(error) => failure_fdo(error),
        zbus::Error::IncorrectType
        | zbus::Error::SignatureMismatch(..)
        | zbus::Error::OutOfBounds => Failure::Failed,
        _ => Failure::Unavailable,
    }
}

/// The meaning of the name of an error of the bus.
pub(super) fn failure_named(name: &str) -> Failure {
    if let Some(word) = name.strip_prefix(ERROR_PREFIX) {
        return match word {
            "Refused" => Failure::Refused,
            "Changed" => Failure::Changed,
            "Missing" => Failure::Missing,
            "Limit" => Failure::Limit,
            "NoSpace" => Failure::NoSpace,
            "Busy" => Failure::Busy,
            "Failed" => Failure::Failed,
            _ => Failure::Unavailable,
        };
    }
    match name {
        "org.freedesktop.DBus.Error.AccessDenied"
        | "org.freedesktop.DBus.Error.AuthFailed"
        | "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired" => Failure::Denied,
        "org.freedesktop.DBus.Error.NoReply" | "org.freedesktop.DBus.Error.Timeout" => {
            Failure::TimedOut
        }
        "org.freedesktop.DBus.Error.Failed" => Failure::Failed,
        _ => Failure::Unavailable,
    }
}

/// The errors that the bus itself knows come as variants, not as names.
fn failure_fdo(error: &zbus::fdo::Error) -> Failure {
    use zbus::fdo::Error;
    match error {
        Error::AccessDenied(_)
        | Error::AuthFailed(_)
        | Error::InteractiveAuthorizationRequired(_) => Failure::Denied,
        Error::NoReply(_) | Error::Timeout(_) | Error::TimedOut(_) => Failure::TimedOut,
        Error::Failed(_) | Error::InvalidArgs(_) => Failure::Failed,
        _ => Failure::Unavailable,
    }
}
