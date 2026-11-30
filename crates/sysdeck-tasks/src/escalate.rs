//! Signals the kernel refuses to send for the user, asked of the signals service instead.
//!
//! The service holds the one capability needed (`CAP_KILL`) and asks polkit, which asks
//! the user for the password. The key that sent the signal is the user's deliberate
//! action, so the request is interactive.

use sysdeck_core::{
    daemon::send_signal,
    host::signal::{Signal, SignalError},
};
use sysdeck_panel::Job;
use zbus::{Connection, Error, fdo};

use crate::{
    ID, Message,
    signals::{Outcome, Target},
};

/// Starts the work that asks for a signal the kernel refused. The program asks the
/// service; the tests answer by themselves.
pub trait Escalator: Send {
    /// A job that sends `signal` to `target` and reports the [`Outcome`] to the panel.
    fn job(&self, target: Target, signal: Signal) -> Job;
}

/// Asks `sysdeck-signalsd` over the system bus.
pub struct ViaService;

impl Escalator for ViaService {
    fn job(&self, target: Target, signal: Signal) -> Job {
        Job::new(ID, move |out| async move {
            let result = match Connection::system().await {
                Ok(connection) => through(&connection, &target, signal).await,
                Err(e) => Err(error_of(&e)),
            };
            out.send(Message::Signalled(Outcome {
                target,
                signal,
                result,
            }))
            .await;
        })
    }
}

/// Asks the service on `connection`, letting polkit prompt for a password.
pub(crate) async fn through(
    connection: &Connection,
    target: &Target,
    signal: Signal,
) -> Result<(), SignalError> {
    send_signal(connection, target.pid, target.start_ticks, signal, true)
        .await
        .map_err(|e| error_of(&e))
}

/// What a D-Bus error from one of the privileged services means, whichever it is. Each
/// service turns it into its own error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The process is gone, or its pid now belongs to another process.
    Gone,
    /// The service did not take what it was asked.
    InvalidArgs,
    /// polkit said no, or the user cancelled the password.
    Denied,
    /// No service: the machine is not set up for it.
    Unavailable,
    Failed(String),
}

pub(crate) fn refusal(error: &Error) -> Refusal {
    let Error::FDO(e) = error else {
        return Refusal::Failed(error.to_string());
    };
    match **e {
        fdo::Error::UnixProcessIdUnknown(_) => Refusal::Gone,
        fdo::Error::InvalidArgs(_) => Refusal::InvalidArgs,
        fdo::Error::AccessDenied(_) | fdo::Error::InteractiveAuthorizationRequired(_) => {
            Refusal::Denied
        }
        fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => Refusal::Unavailable,
        _ => Refusal::Failed(error.to_string()),
    }
}

/// What a D-Bus error from the signals service means for the user.
pub(crate) fn error_of(error: &Error) -> SignalError {
    match refusal(error) {
        Refusal::Gone => SignalError::Gone,
        Refusal::InvalidArgs => SignalError::Protected,
        Refusal::Denied => SignalError::Denied,
        Refusal::Unavailable => SignalError::NotPermitted,
        Refusal::Failed(reason) => SignalError::Failed(reason),
    }
}

#[cfg(test)]
mod tests;
