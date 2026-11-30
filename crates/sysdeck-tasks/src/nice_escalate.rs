//! A niceness the kernel refuses to set for the user, asked of the priority service.
//!
//! The service holds the one capability needed (`CAP_SYS_NICE`) and asks polkit, which
//! asks the user for the password. The key that confirmed the change is the user's
//! deliberate action, so the request is interactive.

use sysdeck_core::{
    daemon::set_priority,
    host::priority::{Nice, PriorityError},
};
use sysdeck_panel::Job;
use zbus::{Connection, Error};

use crate::{
    ID, Message,
    escalate::{Refusal, refusal},
    nice::NiceOutcome,
    signals::Target,
};

/// Starts the work that asks for a niceness the kernel refused. The program asks the
/// service; the tests answer by themselves.
pub trait NiceEscalator: Send {
    /// A job that sets `nice` on `target` and reports the [`NiceOutcome`] to the panel.
    fn job(&self, target: Target, nice: Nice) -> Job;
}

/// Asks `sysdeck-priorityd` over the system bus.
pub struct ViaPriorityService;

impl NiceEscalator for ViaPriorityService {
    fn job(&self, target: Target, nice: Nice) -> Job {
        Job::new(ID, move |out| async move {
            let result = match Connection::system().await {
                Ok(connection) => through(&connection, &target, nice).await,
                Err(e) => Err(error_of(&e)),
            };
            out.send(Message::Reprioritized(NiceOutcome {
                target,
                nice,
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
    nice: Nice,
) -> Result<(), PriorityError> {
    set_priority(connection, target.pid, target.start_ticks, nice, true)
        .await
        .map_err(|e| error_of(&e))
}

/// What a D-Bus error from the priority service means for the user.
pub(crate) fn error_of(error: &Error) -> PriorityError {
    match refusal(error) {
        Refusal::Gone => PriorityError::Gone,
        Refusal::Denied => PriorityError::Denied,
        Refusal::Unavailable => PriorityError::NotPermitted,
        Refusal::InvalidArgs | Refusal::Failed(_) => PriorityError::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests;
