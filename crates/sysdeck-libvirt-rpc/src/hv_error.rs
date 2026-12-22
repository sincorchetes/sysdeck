//! What a failure of the client is in the terms of the contract of `sysdeck-libvirt`, so that a
//! refusal or a bad reply looks the same here and through libvirt-dbus. The daemon speaks in
//! codes (`virErrorNumber`), not in text, so nothing here reads a message to decide.

use std::io::ErrorKind;

use sysdeck_libvirt::{GuestFault, HvError, Unavailable};

use crate::{
    client_error::ClientError,
    error::Error,
    protocol::error_code::{
        ACCESS_DENIED, AGENT_COMMAND_TIMEOUT, AGENT_UNRESPONSIVE, ARGUMENT_UNSUPPORTED,
        AUTH_CANCELLED, AUTH_FAILED, AUTH_UNAVAILABLE, NO_DOMAIN, NO_SUPPORT, OPERATION_DENIED,
        OPERATION_INVALID, OPERATION_TIMEOUT,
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

/// What a failure of the freeze or the thaw of a guest is. The codes that mean something here mean
/// something else in other calls, so they are read **only** for these two: the client sends no mount
/// points and no flags, which is what makes `ARGUMENT_UNSUPPORTED` say "no agent".
///
/// A timeout is `TimedOut`, which for a freeze means that the guest **may be frozen**: whoever froze
/// it thaws anyway. The thaw of what is not frozen is not an error.
pub fn map_guest(error: ClientError) -> HvError {
    if let ClientError::Remote(remote) = &error {
        match remote.code {
            OPERATION_INVALID => return HvError::Guest(GuestFault::NotRunning),
            AGENT_UNRESPONSIVE | ARGUMENT_UNSUPPORTED => {
                return HvError::Guest(GuestFault::AgentUnavailable);
            }
            AGENT_COMMAND_TIMEOUT | OPERATION_TIMEOUT => return HvError::TimedOut,
            _ => {}
        }
    }
    map(error)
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
