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

use crate::record::Why;
use sysdeck_backup_snap::{RunId, Source};
use sysdeck_libvirt::DomainUuid;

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
    pub fn word(self) -> &'static str {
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

impl Refusal {
    /// The inverse of [`Refusal::word`].
    pub fn parse(word: &str) -> Option<Self> {
        [
            Self::Peer,
            Self::Command,
            Self::Volume,
            Self::Profile,
            Self::State,
        ]
        .into_iter()
        .find(|each| each.word() == word)
    }
}

impl Reply {
    /// A line of the unit, without its `\n`: **exactly** what [`Reply::render`] writes and nothing
    /// else. Every word is compared with the ones that are written (a number is digits with no sign
    /// and no leading zero, a machine is a uuid and one of the words of [`Why`]), so a line with
    /// another byte, another space or another word is `Bad`; the line is cut in as many pieces as the
    /// longest answer has, so no length of text makes it allocate more.
    pub fn parse(line: &str) -> Result<Self, Bad> {
        let count = |text: &str| {
            let plain = !text.is_empty()
                && text.bytes().all(|byte| byte.is_ascii_digit())
                && (text == "0" || !text.starts_with('0'));
            if plain {
                text.parse::<usize>().map_err(|_| Bad)
            } else {
                Err(Bad)
            }
        };
        let words: Vec<&str> = line.splitn(MAX_ABORTS + 2, ' ').collect();
        match words.as_slice() {
            ["ready", n] => Ok(Self::Ready(count(n)?)),
            ["nothing"] => Ok(Self::Nothing),
            ["busy"] => Ok(Self::Busy),
            ["unavailable"] => Ok(Self::Unavailable),
            ["thawed"] => Ok(Self::Thawed),
            ["thaw_failed", n] => Ok(Self::ThawFailed(count(n)?)),
            ["deadline"] => Ok(Self::Deadline),
            ["refused", code] => Refusal::parse(code).map(Self::Refused).ok_or(Bad),
            ["abort", named @ ..] if named.len() <= MAX_ABORTS => named
                .iter()
                .map(|each| machine(each))
                .collect::<Result<Vec<_>, Bad>>()
                .map(Self::Abort),
            _ => Err(Bad),
        }
    }
}

/// `<uuid>:<why>`.
fn machine(text: &str) -> Result<(DomainUuid, Why), Bad> {
    let (uuid, why) = text.split_once(':').ok_or(Bad)?;
    Ok((
        DomainUuid::parse(uuid).map_err(|_| Bad)?,
        Why::parse(why).ok_or(Bad)?,
    ))
}

#[cfg(test)]
mod tests;
