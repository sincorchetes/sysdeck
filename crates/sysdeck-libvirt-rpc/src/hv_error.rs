//! What a failure of the client is in the terms of the contract of `sysdeck-libvirt`, so that a
//! refusal or a bad reply looks the same here and through libvirt-dbus. The daemon speaks in
//! codes (`virErrorNumber`), not in text, so nothing here reads a message to decide.

use std::io::ErrorKind;

use sysdeck_libvirt::{HvError, Unavailable};

use crate::{
    client_error::ClientError,
    error::Error,
    protocol::error_code::{
        ACCESS_DENIED, AUTH_CANCELLED, AUTH_FAILED, AUTH_UNAVAILABLE, NO_DOMAIN, NO_SUPPORT,
        OPERATION_DENIED,
    },
};

pub fn map(error: ClientError) -> HvError {
    match error {
        ClientError::Remote(remote) => match remote.code {
            NO_DOMAIN => HvError::NotFound,
            ACCESS_DENIED | AUTH_FAILED | AUTH_CANCELLED | AUTH_UNAVAILABLE | OPERATION_DENIED => {
                HvError::Denied
            }
            NO_SUPPORT => HvError::Unsupported("the daemon does not offer this call"),
            _ => HvError::failed(&remote.message),
        },
        ClientError::Codec(Error::Io(kind)) => unavailable(kind),
        ClientError::Codec(Error::TooLong { what, max, .. }) => too_long(what, max),
        ClientError::Codec(Error::Closed) => HvError::Unavailable(Unavailable::NotRunning),
        ClientError::Codec(_) => HvError::Malformed("the reply of the daemon is not valid"),
        ClientError::Unexpected(_) => HvError::Malformed("a packet that is not the reply"),
        ClientError::UnsupportedAuth(_) => HvError::Unsupported("the authentication of the daemon"),
        ClientError::WrongPeer { .. } => HvError::failed("the socket is not the one of the daemon"),
        ClientError::Closed => HvError::Unavailable(Unavailable::NotRunning),
    }
}

/// A socket that is not there is a libvirt that is not installed; one that does not answer is
/// not running; one that refuses us is a refusal.
fn unavailable(kind: ErrorKind) -> HvError {
    match kind {
        ErrorKind::NotFound => HvError::Unavailable(Unavailable::NotInstalled),
        ErrorKind::PermissionDenied => HvError::Denied,
        ErrorKind::TimedOut => HvError::TimedOut,
        _ => HvError::Unavailable(Unavailable::NotRunning),
    }
}

/// A list is "too many", a text is "too large".
fn too_long(what: &'static str, max: u64) -> HvError {
    let limit = usize::try_from(max).unwrap_or(usize::MAX);
    match what {
        "domains" | "parameters" => HvError::TooMany { what, limit },
        _ => HvError::TooLarge { what, limit },
    }
}

#[cfg(test)]
mod tests;
