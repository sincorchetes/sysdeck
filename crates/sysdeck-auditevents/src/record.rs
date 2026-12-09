//! A record of the kernel's audit, taken apart.
//!
//! The text is untrusted: a program can influence names and commands in it, so every value is
//! cleaned and cut, and a line that does not look right is left out, never an error.

use sysdeck_core::security::fields::{clean, fields};

/// Most characters of a value, and of a whole line.
const MOST_VALUE: usize = 120;
const MOST_LINE: usize = 500;
/// What `auid` holds when no user logged in for the process.
const NO_LOGIN: &str = "4294967295";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failed,
    /// The record says nothing about it (a service started, a rule changed).
    Unsaid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Microseconds since the epoch.
    pub time: u64,
    /// The type of the record: `USER_LOGIN`, `USER_CMD`...
    pub kind: String,
    pub outcome: Outcome,
    pub user: String,
    /// What was done, and by which program.
    pub what: String,
    /// The whole line, cleaned and cut.
    pub message: String,
}

/// The record a line of the journal's audit transport tells, or nothing for another thing (and for
/// the refusals of SELinux and AppArmor, which belong to the Access control tab).
pub fn parse(time: u64, line: &str) -> Option<Record> {
    // The records quote their `msg` with apostrophes, which hide the pairs inside from `fields`.
    let line = clean(&line.replace('\'', " "), MOST_LINE);
    let kind = line.split_whitespace().next()?;
    if !is_type(kind) || is_refusal(kind) {
        return None;
    }
    let fields = fields(&line);
    let get = |key: &str| {
        fields
            .iter()
            .find(|(k, v)| *k == key && !v.is_empty())
            .map(|(_, v)| clean(v, MOST_VALUE))
    };
    let user = get("acct")
        .or_else(|| get("auid").filter(|a| a != NO_LOGIN))
        .or_else(|| get("uid"))
        .unwrap_or_default();
    let mut what = [
        get("op"),
        get("cmd").or_else(|| get("exe")).or_else(|| get("name")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    if let Some(addr) = get("addr").filter(|a| a != "?") {
        what = format!("{what} ({addr})");
    }
    Some(Record {
        time,
        kind: kind.to_owned(),
        outcome: match get("res").as_deref() {
            Some("success" | "1") => Outcome::Success,
            Some("failed" | "0") => Outcome::Failed,
            _ => Outcome::Unsaid,
        },
        user,
        what: what.trim().to_owned(),
        message: line,
    })
}

/// A record type is written in capitals and underscores.
fn is_type(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 40
        && word
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn is_refusal(kind: &str) -> bool {
    matches!(kind, "AVC" | "USER_AVC" | "SELINUX_ERR" | "AVC_PATH") || kind.starts_with("APPARMOR_")
}

#[cfg(test)]
mod tests;
