//! `/etc/sysdeck/backup-guests`: the machines that are frozen before a snapshot. A file of root's,
//! one line for each machine and four words in each, like `backup-volumes`:
//!
//! ```text
//! # a comment, and blank lines, are allowed
//! 5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11 <64 digits of the pin> continue refuse
//! ```
//!
//! The uuid in lower case; the pin of its disks; `continue` or `abort` when the guest agent fails;
//! `refuse` or `accept` for a machine whose disks are not all on the run. A line that is not exactly
//! that makes the **whole file** an error: nothing is frozen by guesswork.

use crate::{
    codec::{CodecError, plain, uuid, wrong},
    pin::DiskPin,
    wanted::{MAX_DOMAINS, OnAgentFailure, Wanted},
};

/// 64 lines of at most 118 bytes, and room for comments.
pub const MAX_PROFILE_BYTES: usize = 16 * 1024;

pub fn parse_profile(text: &str) -> Result<Vec<Wanted>, CodecError> {
    plain(text, MAX_PROFILE_BYTES)?;
    let mut machines: Vec<Wanted> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let wanted = machine(line, number)?;
        if machines.iter().any(|each| each.uuid == wanted.uuid) {
            return Err(wrong(number, "a machine twice"));
        }
        if machines.len() == MAX_DOMAINS {
            return Err(CodecError::TooManyLines);
        }
        machines.push(wanted);
    }
    Ok(machines)
}

fn machine(line: &str, number: usize) -> Result<Wanted, CodecError> {
    let words: Vec<&str> = line.split(' ').collect();
    let [uuid_word, pin, policy, partial] = words.as_slice() else {
        return Err(wrong(number, "four words, one space between each"));
    };
    Ok(Wanted {
        uuid: uuid(uuid_word).ok_or_else(|| wrong(number, "a uuid in lower case"))?,
        pin: DiskPin::from_hex(pin)
            .ok_or_else(|| wrong(number, "a pin of 64 digits in lower case"))?,
        on_agent_failure: match *policy {
            "continue" => OnAgentFailure::Continue,
            "abort" => OnAgentFailure::Abort,
            _ => return Err(wrong(number, "continue or abort")),
        },
        accept_inconsistent: match *partial {
            "refuse" => false,
            "accept" => true,
            _ => return Err(wrong(number, "refuse or accept")),
        },
    })
}

/// The text that `parse_profile` reads back as the same machines.
pub fn render_profile(wanted: &[Wanted]) -> String {
    wanted
        .iter()
        .map(|each| {
            let policy = match each.on_agent_failure {
                OnAgentFailure::Continue => "continue",
                OnAgentFailure::Abort => "abort",
            };
            let partial = if each.accept_inconsistent {
                "accept"
            } else {
                "refuse"
            };
            format!("{} {} {policy} {partial}\n", each.uuid, each.pin)
        })
        .collect()
}

#[cfg(test)]
mod tests;
