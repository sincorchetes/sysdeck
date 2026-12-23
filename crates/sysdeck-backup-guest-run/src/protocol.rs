//! The line protocol of the socket, with no socket in it: what the cycle may say and what the unit
//! answers. One line each way, ASCII, ended by `\n`.
//!
//! ```text
//! freeze <run> <source>      ->  ready <n> | nothing | abort <uuid>:<why> ... | busy | unavailable | refused <code>
//! thaw                       ->  thawed | thaw_failed <n> | deadline
//! ```
//!
//! The **limit of 256 bytes is for what the client says**. What the unit answers has its own bound
//! ([`MAX_REPLY`]): the list of machines of an `abort` is at most [`MAX_ABORTS`] of 54 bytes each.

use sysdeck_backup_guest::Why;
use sysdeck_backup_snap::{RunId, Source};
use sysdeck_libvirt::DomainUuid;

use crate::pass::Verdict;

/// A line of the client has at most this many bytes, without the `\n`.
pub const MAX_LINE: usize = 256;
/// A line of the unit has at most this many bytes.
pub const MAX_REPLY: usize = 4096;
/// A profile has at most 64 machines, and so an `abort` names at most these.
pub const MAX_ABORTS: usize = 64;

/// What the cycle asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Freeze { run: RunId, source: Source },
    Thaw,
}

/// A line that is not a command: it is refused, and what it said is not repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bad;

/// A line without its `\n`. Words are separated by one space: more is not a command.
pub fn parse_command(line: &str) -> Result<Command, Bad> {
    let printable = line.bytes().all(|byte| (0x20..0x7f).contains(&byte));
    // The length is the business of whoever reads the line (`MAX_LINE`); the names are bounded as well.
    if !printable {
        return Err(Bad);
    }
    let words: Vec<&str> = line.split(' ').collect();
    match words.as_slice() {
        ["thaw"] => Ok(Command::Thaw),
        ["freeze", run, source] => Ok(Command::Freeze {
            run: RunId::parse(run).map_err(|_| Bad)?,
            source: Source::parse(source).map_err(|_| Bad)?,
        }),
        _ => Err(Bad),
    }
}

/// Why a request was turned away before anything was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Not the user that the socket is for.
    Peer,
    /// Not a command, too long, too slow or sent too early.
    Command,
    /// A source that the list of volumes does not have, or has with no path.
    Volume,
    /// The profile cannot be a plan (a machine twice).
    Profile,
    /// The folder of the unit could not give the lock or the journal.
    State,
}

impl Refusal {
    fn word(self) -> &'static str {
        match self {
            Self::Peer => "peer",
            Self::Command => "command",
            Self::Volume => "volume",
            Self::Profile => "profile",
            Self::State => "state",
        }
    }
}

/// What the unit answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Ready(usize),
    Nothing,
    Abort(Vec<(DomainUuid, Why)>),
    Busy,
    Unavailable,
    Refused(Refusal),
    Thawed,
    /// Machines that could not be thawed: somebody has to look.
    ThawFailed(usize),
    /// The watchdog thawed before the cycle said so: no copy is to be believed.
    Deadline,
}

impl From<&Verdict> for Reply {
    fn from(verdict: &Verdict) -> Self {
        match verdict {
            Verdict::Ready { frozen } => Self::Ready(*frozen),
            Verdict::Nothing => Self::Nothing,
            Verdict::Abort(why) => Self::Abort(why.clone()),
        }
    }
}

impl Reply {
    /// The line, without its `\n`; never longer than [`MAX_REPLY`].
    pub fn render(&self) -> String {
        match self {
            Self::Ready(count) => format!("ready {count}"),
            Self::Nothing => "nothing".to_owned(),
            Self::Abort(machines) => {
                let named = machines
                    .iter()
                    .take(MAX_ABORTS)
                    .map(|(uuid, why)| format!("{uuid}:{}", why.word()));
                std::iter::once("abort".to_owned())
                    .chain(named)
                    .collect::<Vec<_>>()
                    .join(" ")
            }
            Self::Busy => "busy".to_owned(),
            Self::Unavailable => "unavailable".to_owned(),
            Self::Refused(code) => format!("refused {}", code.word()),
            Self::Thawed => "thawed".to_owned(),
            Self::ThawFailed(count) => format!("thaw_failed {count}"),
            Self::Deadline => "deadline".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests;
