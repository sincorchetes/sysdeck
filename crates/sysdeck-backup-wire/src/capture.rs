//! The fourth socket of the backups: the one of the class that copies a mounted snapshot into the
//! repository. Unlike the other three it is **long**: the request is one line and the reply comes
//! when the copy ends, hours later, and meanwhile the connection is the leash. The driver closes
//! it to cancel, and the class ends the copy when it sees the connection closed.
//!
//! `capture run=<id> vg=<name> lv=<name>` is answered by `OK snapshot=<id>` or `ERR <word>`. The
//! request carries no path, no repository and no pattern: the class takes what is copied and
//! where it goes from files that root owns, and only the run and the volume come from the driver.

use sysdeck_backup_snap::{CopyFailure, LvmName, Receipt, RunId};

use crate::{
    error::WireError,
    fields::{self, Line},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureRequest {
    pub run: RunId,
    pub vg: LvmName,
    pub lv: LvmName,
}

impl CaptureRequest {
    pub fn encode(&self) -> String {
        format!("capture run={} vg={} lv={}\n", self.run, self.vg, self.lv)
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        let mut line = Line::parse(text)?;
        if line.verb != "capture" {
            return Err(WireError::Malformed("a verb of the protocol"));
        }
        let request = Self {
            run: RunId::parse(line.take("run")?).map_err(|_| WireError::Malformed("a run id"))?,
            vg: fields::name(line.take("vg")?)?,
            lv: fields::name(line.take("lv")?)?,
        };
        line.end()?;
        Ok(request)
    }
}

/// What the class says when the copy is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureReply {
    Copied(Receipt),
    Failed(CopyFailure),
}

const FAILURES: [(&str, CopyFailure); 5] = [
    ("failed", CopyFailure::Failed),
    ("incomplete", CopyFailure::Incomplete),
    ("unreadable", CopyFailure::Unreadable),
    ("busy", CopyFailure::Busy),
    ("refused", CopyFailure::Refused),
];

impl CaptureReply {
    pub fn encode(&self) -> String {
        match self {
            Self::Copied(receipt) => format!("OK snapshot={receipt}\n"),
            // A copy that was stopped is the driver's own doing and is never said.
            Self::Failed(why) => {
                let word = FAILURES
                    .iter()
                    .find_map(|(word, failure)| (failure == why).then_some(*word));
                format!("ERR {}\n", word.unwrap_or("failed"))
            }
        }
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        if let Some(word) = text.strip_prefix("ERR ") {
            return FAILURES
                .iter()
                .find_map(|(known, failure)| (*known == word).then_some(Self::Failed(*failure)))
                .ok_or(WireError::Malformed("a reason of the list"));
        }
        let mut line = Line::parse(text)?;
        if line.verb != "OK" {
            return Err(WireError::Malformed("a reply is OK or ERR"));
        }
        let receipt = Receipt::new(line.take("snapshot")?)
            .map_err(|_| WireError::Malformed("a snapshot id"))?;
        line.end()?;
        Ok(Self::Copied(receipt))
    }
}
