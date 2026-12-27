//! The `org.sysdeck.Priority1` D-Bus object.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    host::priority::{Nice, PriorityError},
    wire::ACTION_PROCESSES_SET_PRIORITY,
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::reprioritizer::Reprioritizer;

pub struct PriorityService<R, A, J> {
    reprioritizer: R,
    authorizer: A,
    journal: J,
}

impl<R, A, J> PriorityService<R, A, J> {
    pub fn new(reprioritizer: R, authorizer: A, journal: J) -> Self {
        Self {
            reprioritizer,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Priority1")]
impl<R, A, J> PriorityService<R, A, J>
where
    R: Reprioritizer + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Gives the process `pid` that started at `start_ticks` the niceness `nice`, if it
    /// is one of the values sysdeck offers, polkit lets the caller and it still is that
    /// process. `interactive` allows asking the user to authenticate. Every request,
    /// refused ones included, is written to the journal with who asked.
    async fn set_nice(
        &self,
        pid: u32,
        start_ticks: u64,
        nice: i32,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self
            .attempt(pid, start_ticks, nice, interactive, &header)
            .await;
        let what = format!("nice {nice}");
        note_request(&self.journal, connection, &header, &what, pid, &result).await;
        result
    }
}

impl<R: Reprioritizer, A: Authorizer, J> PriorityService<R, A, J> {
    /// The checks, in the order that asks for a password last: the niceness must be one
    /// of ours, and polkit must agree.
    async fn attempt(
        &self,
        pid: u32,
        start_ticks: u64,
        nice: i32,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        // What the question shows: which process, and the niceness it would have.
        let about = Details::none().with("pid", pid).with("nice", nice);
        let nice = Nice::from_value(nice).ok_or_else(|| {
            fdo::Error::InvalidArgs(format!("{nice} is not a niceness sysdeck sets"))
        })?;
        require_for(
            &self.authorizer,
            header,
            ACTION_PROCESSES_SET_PRIORITY,
            &about,
            interactive,
        )
        .await?;
        self.reprioritizer
            .set(pid, start_ticks, nice)
            .map_err(to_dbus_error)
    }
}

/// A process that is gone is the D-Bus "unknown process id"; the rest is a plain failure.
fn to_dbus_error(error: PriorityError) -> fdo::Error {
    let message = error.to_string();
    match error {
        PriorityError::Gone => fdo::Error::UnixProcessIdUnknown(message),
        PriorityError::NotPermitted | PriorityError::Denied | PriorityError::Failed(_) => {
            fdo::Error::Failed(message)
        }
    }
}

#[cfg(test)]
mod tests;
