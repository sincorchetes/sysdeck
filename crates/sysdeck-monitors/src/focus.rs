//! Asking the compositor to give a window the focus, from the bar. The bar writes one line in a
//! file of the folder of the session, `window` and the identifier the compositor listed the window
//! with (`crate::record::windows`); the compositor reads it, forgets it, and checks that the
//! window is still there and that the screen is not locked before it does anything. The
//! vocabulary is closed: anything but exactly that line is nothing.

use std::io;

use crate::Folders;
use crate::number::{get_text, put_text, take_away};
use crate::record::is_window_id;

/// The longest a request can be, in bytes: the word, a space, an identifier and a line break.
const LONGEST: u64 = 72;
const WORD: &str = "window";

/// Asks for the focus to go to the window with this identifier. The last request written is the
/// one that stands. An identifier a request could not carry is an error, and nothing is written.
pub fn ask(folders: &Folders, id: &str) -> io::Result<()> {
    if !is_window_id(id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not the identifier of a window",
        ));
    }
    put_text(folders, "focus-request", &format!("{WORD} {id}"))
}

/// The identifier of the window that was asked for, if the request is exactly one.
pub fn asked(folders: &Folders) -> Option<String> {
    let text = get_text(&folders.focus_request(), LONGEST)?;
    let id = text
        .strip_suffix('\n')
        .unwrap_or(&text)
        .strip_prefix(WORD)?
        .strip_prefix(' ')?;
    is_window_id(id).then(|| id.to_owned())
}

/// Forgets the request: whoever took it does, so that it is not done twice.
pub fn clear(folders: &Folders) -> io::Result<()> {
    take_away(&folders.focus_request())
}

#[cfg(test)]
mod tests;
