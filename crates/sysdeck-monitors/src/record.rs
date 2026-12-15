//! Asking for a recording without the keys, and saying that one is going on. The bar writes
//! what the user chose in its menu, as a few words in a file of the folder of the session; the
//! compositor, which watches that folder, reads it, forgets it, and does what the key would
//! have done. The words are a closed list, and what may follow them (the name of a screen, the
//! identifier of a window) is checked here and again by the compositor against what it has:
//! anything else is nothing. The recorder says that it is recording with the time it began, so
//! the bar can show for how long.

use std::io;

use crate::Folders;
use crate::number::{get, get_text, put, put_text, take_away};

mod windows;

pub use windows::{Window, tell_windows, windows};

/// The longest a request can be, in bytes: a word, a name or an identifier, and the sound.
const LONGEST: u64 = 96;
/// The longest name of a screen or identifier of a window a request carries.
pub const LONGEST_TARGET: usize = 64;

/// What can be asked of the recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A screen, with the sound wanted or not: the one with the keyboard, or the one named.
    Screen { sound: bool, output: Option<String> },
    /// A part of the screen, which the user then drags over.
    Area { sound: bool },
    /// A window: the one that has the focus, or the one with this identifier.
    Window { sound: bool, id: Option<String> },
    /// Stops the recording that is going on.
    Stop,
    /// Pauses it, or goes on with it.
    Pause,
}

/// The name of a screen as a request carries it: what a connector is called, and not long.
pub fn is_output_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_TARGET
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:+".contains(c))
}

/// The identifier of a window as a request carries it: printable, with no space, and not long.
pub fn is_window_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= LONGEST_TARGET && id.chars().all(|c| c.is_ascii_graphic())
}

impl Request {
    /// The words of the file: the kind, then `@` and what it is of if it is of one, then
    /// `sound` if the sound is wanted.
    fn words(&self) -> String {
        let (kind, target, sound) = match self {
            Self::Screen { sound, output } => ("screen", output.as_deref(), *sound),
            Self::Area { sound } => ("area", None, *sound),
            Self::Window { sound, id } => ("window", id.as_deref(), *sound),
            Self::Stop => return "stop".to_owned(),
            Self::Pause => return "pause".to_owned(),
        };
        let mut words = kind.to_owned();
        if let Some(target) = target {
            words = format!("{words} @{target}");
        }
        if sound {
            words.push_str(" sound");
        }
        words
    }

    /// Exactly the words of the list, each once and in order, with nothing around them but a
    /// line break.
    fn parse(text: &str) -> Option<Self> {
        let text = text.strip_suffix('\n').unwrap_or(text);
        let mut words = text.split(' ').peekable();
        let kind = words.next()?;
        let target = words
            .next_if(|word| word.starts_with('@'))
            .map(|word| word[1..].to_owned());
        let sound = words.next_if(|word| *word == "sound").is_some();
        if words.next().is_some() {
            return None;
        }
        let bare = target.is_none() && !sound;
        match kind {
            "stop" if bare => Some(Self::Stop),
            "pause" if bare => Some(Self::Pause),
            "area" if target.is_none() => Some(Self::Area { sound }),
            "screen" if target.as_deref().is_none_or(is_output_name) => Some(Self::Screen {
                sound,
                output: target,
            }),
            "window" if target.as_deref().is_none_or(is_window_id) => {
                Some(Self::Window { sound, id: target })
            }
            _ => None,
        }
    }
}

/// Asks for it. The last request written is the one that stands.
pub fn ask(folders: &Folders, request: &Request) -> io::Result<()> {
    put_text(folders, "record-request", &request.words())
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
