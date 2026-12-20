//! How an attempt ended.

use crate::error::StateError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A copy was made and the run ended well.
    Done,
    /// The run ended in any other way.
    Failed,
    /// The destination is not there (a disk that is not plugged in): the copy was skipped, which is
    /// not a failure, and nothing is made again before it is due.
    Offline,
    /// The destination is there and it is **not the pinned repository**: another one, another key,
    /// something foreign. Held back like a failure, and told apart from it.
    Wrong,
    /// Another run holds what this one needs.
    Busy,
}

impl Outcome {
    pub fn word(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Offline => "offline",
            Self::Wrong => "wrong",
            Self::Busy => "busy",
        }
    }

    pub fn parse(word: &str) -> Result<Self, StateError> {
        match word {
            "done" => Ok(Self::Done),
            "failed" => Ok(Self::Failed),
            "offline" => Ok(Self::Offline),
            "wrong" => Ok(Self::Wrong),
            "busy" => Ok(Self::Busy),
            _ => Err(StateError::Malformed("an outcome of the list")),
        }
    }
}
