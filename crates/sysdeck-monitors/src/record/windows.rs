//! The windows there are, as the bar offers them to record: one line each, the identifier the
//! compositor gives it and its title, in a file of the folder of the session that only the
//! user can read. The titles are what programs say, so they are cleaned and cut on the way in
//! and on the way out, and no more are kept than a menu can show.

use std::io;

use super::{LONGEST_TARGET, is_window_id};
use crate::Folders;
use crate::number::{get_text, put_text};

/// The most windows listed.
pub const MOST_WINDOWS: usize = 32;
/// The longest title kept, in characters.
const LONGEST_TITLE: usize = 80;
/// The most the file can hold: the lines of the most windows with titles of four bytes a
/// character.
const LONGEST: u64 = (MOST_WINDOWS * (LONGEST_TARGET + LONGEST_TITLE * 4 + 2)) as u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// What the compositor calls it, which is what a request names it by.
    pub id: String,
    pub title: String,
}

/// A title as it is kept: no control characters (a tab or a line break would be a line of its
/// own) and not long.
fn clean(title: &str) -> String {
    title
        .chars()
        .filter(|c| !c.is_control())
        .take(LONGEST_TITLE)
        .collect()
}

/// Writes the windows, those that have an identifier a request can name and as many as can be
/// listed. Says whether the file changed, so that one that says the same is not written again.
pub fn tell_windows(folders: &Folders, windows: &[Window]) -> io::Result<bool> {
    let text: String = windows
        .iter()
        .filter(|window| is_window_id(&window.id))
        .take(MOST_WINDOWS)
        .map(|window| format!("{}\t{}\n", window.id, clean(&window.title)))
        .collect();
    if get_text(&folders.windows(), LONGEST).as_deref() == Some(text.as_str()) {
        return Ok(false);
    }
    put_text(folders, "windows", &text).map(|()| true)
}

/// The windows as the compositor said them: the lines that make sense, and no more than can be
/// listed.
pub fn windows(folders: &Folders) -> Vec<Window> {
    let Some(text) = get_text(&folders.windows(), LONGEST) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let (id, title) = line.split_once('\t')?;
            is_window_id(id).then(|| Window {
                id: id.to_owned(),
                title: clean(title),
            })
        })
        .take(MOST_WINDOWS)
        .collect()
}

#[cfg(test)]
mod tests;
