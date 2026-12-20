//! How a volume stands after its last attempt, in words that tell apart what needs nobody (a disk
//! that is away) from what needs somebody (a repository that is not the pinned one). Whether it is
//! *late* is another question (`late`), and the two are shown side by side.

use crate::{outcome::Outcome, state::VolumeState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Nothing was ever attempted.
    New,
    /// The last attempt made a copy.
    Current,
    /// The last attempt found the destination away: nothing to do but plug it in.
    Offline,
    /// The last attempt found another run holding the repository.
    Busy,
    /// The last attempt failed.
    Failing,
    /// The last attempt found something that is not the pinned repository where it should be.
    PinError,
}

impl Standing {
    pub fn word(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Current => "current",
            Self::Offline => "offline",
            Self::Busy => "busy",
            Self::Failing => "failing",
            Self::PinError => "pin-error",
        }
    }
}

pub fn standing(state: &VolumeState) -> Standing {
    match state.last.map(|(_, how)| how) {
        None => Standing::New,
        Some(Outcome::Done) => Standing::Current,
        Some(Outcome::Offline) => Standing::Offline,
        Some(Outcome::Busy) => Standing::Busy,
        Some(Outcome::Failed) => Standing::Failing,
        Some(Outcome::Wrong) => Standing::PinError,
    }
}
