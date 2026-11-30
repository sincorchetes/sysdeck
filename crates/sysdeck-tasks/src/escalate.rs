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

/// What a D-Bus error from the service means for the user.
pub(crate) fn error_of(error: &Error) -> SignalError {
    let Error::FDO(e) = error else {
        return SignalError::Failed(error.to_string());
    };
    match **e {
        fdo::Error::UnixProcessIdUnknown(_) => SignalError::Gone,
        fdo::Error::InvalidArgs(_) => SignalError::Protected,
        fdo::Error::AccessDenied(_) | fdo::Error::InteractiveAuthorizationRequired(_) => {
            SignalError::Denied
        }
        // No service: the machine is not set up to signal other users' processes.
        fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => SignalError::NotPermitted,
        _ => SignalError::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests;
