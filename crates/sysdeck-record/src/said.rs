//! What the encoder said when it failed: the end of its words, bounded and with nothing in it
//! that could be taken for more than text, to tell the user why in the notification and not
//! only that it failed.

use std::io::Read;

/// The most bytes of what it said that are kept: the end is what says why.
const KEPT: usize = 4096;
/// The most lines of it that are told.
const LINES: usize = 3;
/// The most characters of it that are told.
const LONGEST: usize = 300;

/// The end of what was read, as text for a notification. A reader that fails gives what it
/// had given.
pub fn tail(mut reader: impl Read) -> String {
    let mut kept: Vec<u8> = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        kept.extend_from_slice(chunk.get(..read).unwrap_or_default());
        let excess = kept.len().saturating_sub(KEPT);
        kept.drain(..excess);
    }
    told(&String::from_utf8_lossy(&kept))
}

/// The last lines that say something, joined, with no control characters, and cut.
fn told(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let from = lines.len().saturating_sub(LINES);
    let joined = lines.get(from..).unwrap_or_default().join(" / ");
    let clean: String = joined.chars().filter(|c| !c.is_control()).collect();
    let mut cut: String = clean.chars().take(LONGEST).collect();
    if clean.chars().count() > LONGEST {
        cut.push('…');
    }
    cut
}

/// The error and, if the encoder said something, what it said.
pub fn explained(error: &str, said: &str) -> String {
    if said.is_empty() {
        error.to_owned()
    } else {
        format!("{error}: {said}")
    }
}

#[cfg(test)]
mod tests;
