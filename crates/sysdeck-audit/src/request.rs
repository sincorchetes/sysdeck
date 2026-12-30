//! The line a service writes for one request.

use std::{fs, time::Instant};

use zbus::{Connection, fdo, message::Header, names::BusName};

use crate::{
    Journal,
    limit::{BURST, Verdict, WHILE},
};

/// The most characters of what was asked, and of the reason of a refusal, that are written: both
/// may come from the caller, who would otherwise choose how long a line of the journal is (finding
/// A-02 of the audit of 2026-12-29). The escapes of `{:?}` keep the line under some kilobytes.
const MOST_CHARACTERS: usize = 256;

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
    if result.is_err() {
        match journal.refusal(uid, Instant::now()) {
            Verdict::Skip => return,
            Verdict::Write { skipped: 0 } => {}
            Verdict::Write { skipped } => journal.note(&left_unwritten(uid, skipped)),
        }
    }
    let comm = if pid == 0 {
        String::new()
    } else {
        comm_of(pid)
    };
    journal.note(&record(uid, what, pid, &comm, result));
}

/// The line that says how many refusals of a user were not written in the last while.
fn left_unwritten(uid: Option<u32>, skipped: usize) -> String {
    let who = uid.map_or_else(|| "unknown".to_owned(), |uid| uid.to_string());
    format!(
        "uid {who}: {skipped} more requests were refused and not written down, past {BURST} in {} s",
        WHILE.as_secs()
    )
}

/// The user id of whoever called, if the bus can tell.
async fn caller_uid(connection: &Connection, header: &Header<'_>) -> Option<u32> {
    let sender = header.sender()?.clone();
    let bus = fdo::DBusProxy::new(connection).await.ok()?;
    bus.get_connection_unix_user(BusName::Unique(sender))
        .await
        .ok()
}

/// The line for the journal. `what` comes from the caller, so it is cut at a bound, quoted and
/// escaped: it cannot start a line of its own, and however long it was the line stays short. The
/// reason of a refusal may quote the caller too, so it is cut and has no control characters.
fn record(uid: Option<u32>, what: &str, pid: u32, comm: &str, result: &fdo::Result<()>) -> String {
    let who = uid.map_or_else(|| "unknown".to_owned(), |uid| uid.to_string());
    let outcome = match result {
        Ok(()) => "done".to_owned(),
        Err(error) => {
            let reason = error.to_string();
            let (reason, left) = cut(&reason, MOST_CHARACTERS);
            format!("refused: {}{}", clean(reason), left_out(left))
        }
    };
    let (asked, left) = cut(what, MOST_CHARACTERS);
    let what = format!("{asked:?}{}", left_out(left));
    let process = if pid == 0 {
        String::new()
    } else {
        format!(" for pid {pid} ({comm})")
    };
    format!("uid {who} asked {what}{process}: {outcome}")
}

/// The first `most` characters of `text`, and how many bytes come after them.
fn cut(text: &str, most: usize) -> (&str, usize) {
    let (kept, rest) = match text.char_indices().nth(most) {
        Some((end, _)) => text.split_at_checked(end).unwrap_or((text, "")),
        None => (text, ""),
    };
    (kept, rest.len())
}

/// What is said of the bytes that were cut off, if any were.
fn left_out(bytes: usize) -> String {
    if bytes == 0 {
        String::new()
    } else {
        format!(" (and {bytes} bytes more)")
    }
}

/// The name of the process, for the journal; `?` if it cannot be read.
fn comm_of(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|text| name(&text))
        .unwrap_or_else(|_| "?".to_owned())
}

/// The name of a process as the line has it, between parentheses: its owner chooses it, so it
/// has no control character and no parenthesis, which would let it close them and write an
/// outcome of its own (`x): refused`) that the panel of the audit would read.
fn name(comm: &str) -> String {
    clean(comm)
        .chars()
        .map(|c| if matches!(c, '(' | ')') { '?' } else { c })
        .collect()
}

/// The text without line breaks or other control characters.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests;
