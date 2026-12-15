//! Asking for a recording without the keys, and saying that one is going on. The bar writes
//! what the user chose in its menu, as a few words in a file of the folder of the session; the
//! compositor, which watches that folder, reads it, forgets it, and does what the key would
//! have done. The words are a closed list: anything else is nothing. The recorder says that it
//! is recording with the time it began, so the bar can show for how long.

use std::io;

use crate::Folders;
use crate::number::{get, get_text, put, put_text, take_away};

/// The longest a request can be, in bytes: the longest word and a little more.
const LONGEST: u64 = 32;

/// What can be asked of the recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// The screen the keyboard is on, with the sound wanted or not.
    Screen { sound: bool },
    /// A part of the screen, which the user then drags over.
    Area { sound: bool },
    /// The window that has the focus.
    Window { sound: bool },
    /// Stops the recording that is going on.
    Stop,
    /// Pauses it, or goes on with it.
    Pause,
}

impl Request {
    fn word(self) -> &'static str {
        match self {
            Self::Screen { sound: false } => "screen",
            Self::Screen { sound: true } => "screen sound",
            Self::Area { sound: false } => "area",
            Self::Area { sound: true } => "area sound",
            Self::Window { sound: false } => "window",
            Self::Window { sound: true } => "window sound",
            Self::Stop => "stop",
            Self::Pause => "pause",
        }
    }

    /// Exactly one of the words of the list, with nothing around it but a line break.
    fn parse(text: &str) -> Option<Self> {
        const ALL: [Request; 8] = [
            Request::Screen { sound: false },
            Request::Screen { sound: true },
            Request::Area { sound: false },
            Request::Area { sound: true },
            Request::Window { sound: false },
            Request::Window { sound: true },
            Request::Stop,
            Request::Pause,
        ];
        let text = text.strip_suffix('\n').unwrap_or(text);
        ALL.into_iter().find(|request| request.word() == text)
    }
}

/// Asks for it. The last request written is the one that stands.
pub fn ask(folders: &Folders, request: Request) -> io::Result<()> {
    put_text(folders, "record-request", request.word())
}

/// What was asked, if it is one of the words of the list.
pub fn asked(folders: &Folders) -> Option<Request> {
    Request::parse(&get_text(&folders.record_request(), LONGEST)?)
}

/// Forgets the request: whoever took it does, so that it is not done twice.
pub fn clear_request(folders: &Folders) -> io::Result<()> {
    take_away(&folders.record_request())
}

/// Says since when (seconds of the clock) a recording is going on, or, with `None`, that none is.
pub fn set_active(folders: &Folders, since: Option<u64>) -> io::Result<()> {
    match since {
        Some(seconds) => put(folders, "recording", seconds),
        None => take_away(&folders.recording()),
    }
}

/// Since when a recording is going on, as the recorder said: none if it said nothing or what it
/// said makes no sense.
pub fn active_since(folders: &Folders) -> Option<u64> {
    get(&folders.recording())
}

#[cfg(test)]
mod tests;
