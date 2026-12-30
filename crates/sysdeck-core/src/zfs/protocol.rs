//! What `sysdeck-zfsd` and the program that runs ZFS say to each other over their socket: one
//! line each way, then the listing. The runner trusts nothing of it.

use super::{MAX_ENTRIES, MAX_POOLS, request::Request};

/// Longest request taken, and longest reply: room for the most pools, datasets and snapshots,
/// each of the longest line, since datasets and snapshots each have their own most.
pub const MAX_REQUEST: usize = 8192;
pub const MAX_REPLY: usize = 2_097_152;
const MAX_REASON: usize = 400;
/// The pools, the datasets, the snapshots and the line of what was left out.
const MAX_LINES: usize = MAX_POOLS + 2 * MAX_ENTRIES + 1;

pub fn encode(request: &Request) -> String {
    request.fields().join("\t") + "\n"
}

pub fn decode(line: &str) -> Option<Request> {
    let line = line.strip_suffix('\n')?;
    let fields: Vec<&str> = line.split('\t').collect();
    Request::from_fields(&fields).ok()
}

/// The listing as it is now, or why nothing was done.
pub type Reply = Result<Vec<String>, String>;

pub fn encode_reply(reply: &Reply) -> String {
    match reply {
        Ok(lines) => lines
            .iter()
            .fold("ok\n".to_owned(), |out, line| out + line + "\n"),
        Err(reason) => format!("error\t{}\n", one_line(reason)),
    }
}

pub fn decode_reply(text: &str) -> Reply {
    let mut lines = text.lines();
    let head = lines.next().unwrap_or_default();
    if head == "ok" {
        return Ok(lines.take(MAX_LINES).map(str::to_owned).collect());
    }
    Err(match head.strip_prefix("error\t") {
        Some(reason) => one_line(reason),
        None => "the program that runs ZFS gave no answer".to_owned(),
    })
}

fn one_line(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_REASON)
        .collect()
}

#[cfg(test)]
mod tests;
