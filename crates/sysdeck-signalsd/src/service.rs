//! The `org.sysdeck.Signals1` D-Bus object.

use std::fs;

use sysdeck_authz::{Authorizer, require};
use sysdeck_core::{
    host::signal::{Signal, SignalError},
    wire::ACTION_PROCESSES_SIGNAL,
};
use zbus::{Connection, fdo, interface, message::Header, names::BusName};

use crate::{journal::Journal, signaller::Signaller};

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
        let uid = caller_uid(connection, &header).await;
        let line = record(uid, signal, pid, &comm_of(pid), &result);
        self.journal.note(&line);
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
            fdo::Error::InvalidArgs(format!("{name:?} is not a signal sysdeck sends"))
        })?;
        if pid == self.own_pid {
            return Err(fdo::Error::InvalidArgs(
                "the service never signals itself".into(),
            ));
        }
        require(
            &self.authorizer,
            header,
            ACTION_PROCESSES_SIGNAL,
            interactive,
        )
        .await?;
        self.signaller
            .send(pid, start_ticks, signal)
            .map_err(to_dbus_error)
    }
}

/// The user id of whoever called, if the bus can tell.
async fn caller_uid(connection: &Connection, header: &Header<'_>) -> Option<u32> {
    let sender = header.sender()?.clone();
    let bus = fdo::DBusProxy::new(connection).await.ok()?;
    bus.get_connection_unix_user(BusName::Unique(sender))
        .await
        .ok()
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

/// The line for the journal. The signal name comes from the caller, so it is quoted and
/// escaped: it cannot start a line of its own.
fn record(
    uid: Option<u32>,
    signal: &str,
    pid: u32,
    comm: &str,
    result: &fdo::Result<()>,
) -> String {
    let who = uid.map_or_else(|| "unknown".to_owned(), |uid| uid.to_string());
    let outcome = match result {
        Ok(()) => "sent".to_owned(),
        Err(error) => format!("refused: {error}"),
    };
    format!("uid {who} asked {signal:?} for pid {pid} ({comm}): {outcome}")
}

/// The name of the process, for the journal; `?` if it cannot be read.
fn comm_of(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|text| clean(&text))
        .unwrap_or_else(|_| "?".to_owned())
}

/// The text without line breaks or other control characters.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests;
