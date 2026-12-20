//! The line that starts a run, and what the run answers. It is the third socket of the backups:
//! the one in front of `sysdeck-backup-cycle`, which systemd starts once for each connection. The
//! front service connects, writes one line and reads one line; the run goes on by itself after
//! that, and the connection is only how it says it began.
//!
//! `cycle vg=<name> lv=<name>` (or `cycle source=zfs:<dataset>`; both forms in one line are refused) is answered by `OK run=<id>` or `ERR refused|busy|failed`, and, if
//! the other end is still there when the run is over, by `END state=<end> copied=0` or `END state=done copied=1 snapshot=<id>`. The run
//! makes its own id: nobody else has a say in it.

use std::io::Read;

use sysdeck_backup_snap::{Copied, LvmName, RunId, Source, State};

use crate::{
    error::WireError,
    fields::{Line, MAX_LINE},
    source,
};

/// What a run is asked to do: back up this source (which the list of root's must allow).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleRequest {
    pub source: Source,
}

impl CycleRequest {
    pub fn lvm(vg: &LvmName, lv: &LvmName) -> Self {
        Self {
            source: Source::lvm(vg, lv),
        }
    }

    /// `cycle vg=<name> lv=<name>` for a volume, `cycle source=zfs:<dataset>` for a dataset.
    pub fn encode(&self) -> String {
        format!("cycle {}\n", source::text(&self.source))
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        let mut line = Line::parse(text)?;
        if line.verb != "cycle" {
            return Err(WireError::Malformed("a verb of the protocol"));
        }
        let request = Self {
            source: source::take(&mut line)?,
        };
        line.end()?;
        Ok(request)
    }
}

/// Why a run did not begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The volume is not on the list, or the line is not a request.
    Refused,
    /// Another run holds what this one needs.
    Busy,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beginning {
    Began(RunId),
    Not(Refusal),
}

impl Beginning {
    pub fn encode(&self) -> String {
        match self {
            Self::Began(run) => format!("OK run={run}\n"),
            Self::Not(Refusal::Refused) => "ERR refused\n".to_owned(),
            Self::Not(Refusal::Busy) => "ERR busy\n".to_owned(),
            Self::Not(Refusal::Failed) => "ERR failed\n".to_owned(),
        }
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        match text {
            "ERR refused" => return Ok(Self::Not(Refusal::Refused)),
            "ERR busy" => return Ok(Self::Not(Refusal::Busy)),
            "ERR failed" => return Ok(Self::Not(Refusal::Failed)),
            _ => {}
        }
        let mut line = Line::parse(text)?;
        if line.verb != "OK" {
            return Err(WireError::Malformed("a reply is OK or ERR"));
        }
        let run = RunId::parse(line.take("run")?).map_err(|_| WireError::Malformed("a run id"))?;
        line.end()?;
        Ok(Self::Began(run))
    }
}

/// The last line of a run: `END state=<end> copied=0`, or, only when the run is `Done` **and** the
/// copy gave a receipt, `END state=done copied=1 snapshot=<id>`. A run that did not end well never
/// says it copied, whatever its copy said: a snapshot of the repository that no run vouches for is
/// not a backup.
pub fn end_line(end: State, copied: &Copied) -> String {
    let word = match end {
        State::Done => "done",
        State::Aborted => "aborted",
        _ => "dirty",
    };
    match (end, copied) {
        (State::Done, Copied::Snapshot(receipt)) => {
            format!("END state={word} copied=1 snapshot={receipt}\n")
        }
        _ => format!("END state={word} copied=0\n"),
    }
}

/// One line from a connection that stays open: bytes are taken one at a time up to the end of
/// the line and not past it, so nothing that the other end says next is read. At most
/// `MAX_LINE` bytes before the end; a line with none or more is an error.
pub fn read_line(mut input: impl Read) -> Result<String, WireError> {
    let mut bytes = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match input.read(&mut byte) {
            Ok(1) if byte[0] == b'\n' => break,
            Ok(1) if bytes.len() < MAX_LINE => bytes.push(byte[0]),
            Ok(1) => return Err(WireError::TooLong),
            Ok(_) => return Err(WireError::Trailing),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(WireError::Malformed("the request could not be read")),
        }
    }
    String::from_utf8(bytes).map_err(|_| WireError::Malformed("text"))
}
