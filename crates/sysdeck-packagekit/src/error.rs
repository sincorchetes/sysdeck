//! Why a request to PackageKit did not work.

use std::fmt;

use zbus::DBusError;

use crate::model::clean;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// PackageKit is not on this machine, or not running and not startable.
    Unavailable,
    /// It answered, or the bus did, with a reason.
    Failed(String),
    /// What was asked is not something that can be sent.
    Invalid(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => f.write_str("PackageKit is not available on this machine"),
            Self::Failed(reason) => f.write_str(reason),
            Self::Invalid(what) => write!(f, "invalid request: {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<zbus::Error> for Error {
    fn from(error: zbus::Error) -> Self {
        match &error {
            zbus::Error::FDO(e)
                if matches!(
                    **e,
                    zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
                ) =>
            {
                Self::Unavailable
            }
            zbus::Error::MethodError(name, _, _)
                if matches!(
                    name.as_str(),
                    "org.freedesktop.DBus.Error.ServiceUnknown"
                        | "org.freedesktop.DBus.Error.NameHasNoOwner"
                ) =>
            {
                Self::Unavailable
            }
            zbus::Error::MethodError(name, message, _) => Self::Failed(match message {
                Some(text) if !text.is_empty() => clean(text, 300, false),
                _ => name.rsplit('.').next().unwrap_or(name.as_str()).to_owned(),
            }),
            zbus::Error::FDO(e) => Self::Failed(match e.description() {
                Some(reason) if !reason.is_empty() => clean(reason, 300, false),
                _ => e.name().rsplit('.').next().unwrap_or_default().to_owned(),
            }),
            other => Self::Failed(clean(&other.to_string(), 300, false)),
        }
    }
}
