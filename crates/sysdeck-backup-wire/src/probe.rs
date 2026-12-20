//! The question that the schedule asks of the class that copies before it makes a snapshot: **is the
//! destination there?** Only that class can say: the repository is its user's, closed to everyone
//! else, and it has the key and the pin. The question has no field and the answer is a word.
//!
//! `probe` is answered by `OK reachable` (the repository that is pinned, and its key opens it),
//! `OK offline` (the folder is not there, or is empty: a disk that is not plugged in) or `OK wrong`
//! (something is there that is not the pinned repository: that is not a disk that is away, it is
//! somebody's doing). `ERR failed` says that the class could not tell.

use sysdeck_backup_snap::CopyFailure;

use crate::error::WireError;

/// The whole of the request, which has no fields.
pub const PROBE: &str = "probe";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Reachable,
    Offline,
    Wrong,
}

impl Reach {
    fn word(self) -> &'static str {
        match self {
            Self::Reachable => "reachable",
            Self::Offline => "offline",
            Self::Wrong => "wrong",
        }
    }

    pub fn encode(answer: &Result<Self, CopyFailure>) -> String {
        match answer {
            Ok(reach) => format!("OK {}\n", reach.word()),
            Err(_) => "ERR failed\n".to_owned(),
        }
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Result<Self, CopyFailure>, WireError> {
        match text {
            "OK reachable" => Ok(Ok(Self::Reachable)),
            "OK offline" => Ok(Ok(Self::Offline)),
            "OK wrong" => Ok(Ok(Self::Wrong)),
            "ERR failed" => Ok(Err(CopyFailure::Failed)),
            _ => Err(WireError::Malformed("an answer of the probe")),
        }
    }
}
