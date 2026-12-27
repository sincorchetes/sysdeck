//! The `org.sysdeck.Signals1` D-Bus object.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    host::signal::{Signal, SignalError},
    wire::ACTION_PROCESSES_SIGNAL,
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::signaller::Signaller;

pub struct SignalsService<S, A, J> {
    signaller: S,
    authorizer: A,
    journal: J,
    /// The service itself, which it never signals.
    own_pid: u32,
}

impl<S, A, J> SignalsService<S, A, J> {
    pub fn new(signaller: S, authorizer: A, journal: J, own_pid: u32) -> Self {
        Self {
            signaller,
            authorizer,
            journal,
            own_pid,
        }
    }
}

#[interface(name = "org.sysdeck.Signals1")]
impl<S, A, J> SignalsService<S, A, J>
where
    S: Signaller + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Sends the signal named `signal` to the process `pid` that started at
    /// `start_ticks`, if polkit lets the caller and it still is that process.
    /// `interactive` allows asking the user to authenticate. Every request, refused ones
    /// included, is written to the journal with who asked.
    async fn send(
        &self,
        pid: u32,
        start_ticks: u64,
        signal: &str,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self
            .attempt(pid, start_ticks, signal, interactive, &header)
            .await;
        note_request(
            &self.journal,
            connection,
            &header,
            &printable(signal),
            pid,
            &result,
        )
        .await;
        result
    }
}

impl<S: Signaller, A: Authorizer, J> SignalsService<S, A, J> {
    /// The checks, in the order that asks for a password last: the signal must be one of
    /// ours, the target must not be the service, and polkit must agree.
    async fn attempt(
        &self,
        pid: u32,
        start_ticks: u64,
        name: &str,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        let signal = Signal::from_name(name).ok_or_else(|| {
            fdo::Error::InvalidArgs(format!(
                "{:?} is not a signal sysdeck sends",
                printable(name)
            ))
        })?;
        if pid == self.own_pid {
            return Err(fdo::Error::InvalidArgs(
                "the service never signals itself".into(),
            ));
        }
        // What the question shows: which signal, and to which process.
        let about = Details::none()
            .with("signal", signal.name())
            .with("pid", pid);
        require_for(
            &self.authorizer,
            header,
            ACTION_PROCESSES_SIGNAL,
            &about,
            interactive,
        )
        .await?;
        self.signaller
            .send(pid, start_ticks, signal)
            .map_err(to_dbus_error)
    }
}

/// The name of a signal as the caller gave it, as something safe to put in the journal and in
/// an answer: no longer than a name is, whatever was sent.
fn printable(text: &str) -> String {
    text.chars()
        .take(16)
        .map(|c| if c.is_ascii_graphic() { c } else { '?' })
        .collect()
}

/// A process that is gone is the D-Bus "unknown process id"; a refused target (process 1)
/// is an invalid argument; the rest is a plain failure.
fn to_dbus_error(error: SignalError) -> fdo::Error {
    let message = error.to_string();
    match error {
        SignalError::Gone => fdo::Error::UnixProcessIdUnknown(message),
        SignalError::Protected => fdo::Error::InvalidArgs(message),
        SignalError::NotPermitted | SignalError::Denied | SignalError::Failed(_) => {
            fdo::Error::Failed(message)
        }
    }
}

#[cfg(test)]
mod tests;
