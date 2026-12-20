//! The line a service writes for one request.

use std::fs;

use zbus::{Connection, fdo, message::Header, names::BusName};

use crate::Journal;

/// Writes down that the caller of the current method asked for `what`, on the process
/// `pid` if the request is about one (`0` is not: no process is named in the line), and how it
/// went. `what` comes from the caller, so it is quoted and escaped
/// in the line.
pub async fn note_request(
    journal: &impl Journal,
    connection: &Connection,
    header: &Header<'_>,
    what: &str,
    pid: u32,
    result: &fdo::Result<()>,
) {
    let uid = caller_uid(connection, header).await;
    let comm = if pid == 0 {
        String::new()
    } else {
        comm_of(pid)
    };
    journal.note(&record(uid, what, pid, &comm, result));
}

/// The user id of whoever called, if the bus can tell.
async fn caller_uid(connection: &Connection, header: &Header<'_>) -> Option<u32> {
    let sender = header.sender()?.clone();
    let bus = fdo::DBusProxy::new(connection).await.ok()?;
    bus.get_connection_unix_user(BusName::Unique(sender))
        .await
        .ok()
}

/// The line for the journal. `what` comes from the caller, so it is quoted and
/// escaped: it cannot start a line of its own.
fn record(uid: Option<u32>, what: &str, pid: u32, comm: &str, result: &fdo::Result<()>) -> String {
    let who = uid.map_or_else(|| "unknown".to_owned(), |uid| uid.to_string());
    let outcome = match result {
        Ok(()) => "done".to_owned(),
        Err(error) => format!("refused: {error}"),
    };
    let process = if pid == 0 {
        String::new()
    } else {
        format!(" for pid {pid} ({comm})")
    };
    format!("uid {who} asked {what:?}{process}: {outcome}")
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
