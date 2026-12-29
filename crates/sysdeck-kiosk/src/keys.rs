//! The keys of the machine, and the one thing that the kiosk does with them before the client sees them:
//! `Ctrl+Alt+F1` to `Ctrl+Alt+F12` asks the seat for another console, and nothing else is taken.
//!
//! Pure: no device, no seat. `libinput.rs` is what reads the keys, and the loop joins them.

use std::io;
use std::path::{Path, PathBuf};

/// A key of the keyboard, as evdev numbers it (`linux/input-event-codes.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub code: u32,
    pub pressed: bool,
    /// The time of the event, in milliseconds, as libinput gives it.
    pub time: u32,
}

/// What is done with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It is for the client.
    Forward(Key),
    /// It asked for console `n`, 1 to 12: it is not for the client.
    Switch(u32),
    /// The release of a key that asked for a console, or one pressed while that was being done.
    Dropped,
}

const LEFT_CTRL: u32 = 29;
const RIGHT_CTRL: u32 = 97;
const LEFT_ALT: u32 = 56;
const RIGHT_ALT: u32 = 100;

/// The console that a function key asks for: `F1` to `F10` are 59 to 68, and `F11` and `F12` are 87 and 88.
pub fn console_of(code: u32) -> Option<u32> {
    match code {
        59..=68 => code.checked_sub(58),
        87 => Some(11),
        88 => Some(12),
        _ => None,
    }
}

/// Follows the modifiers that are held, to know when a function key is a request for a console.
#[derive(Default)]
pub struct Chords {
    ctrl: u8,
    alt: u8,
    /// The keys that asked for a console and have not been released: their release is not forwarded.
    asked: Vec<u32>,
}

/// Counts a modifier that is held: two keys of the same kind (left and right) are two.
fn held(count: &mut u8, pressed: bool) {
    *count = if pressed {
        count.saturating_add(1)
    } else {
        count.saturating_sub(1)
    };
}

impl Chords {
    pub fn feed(&mut self, key: Key) -> Outcome {
        match key.code {
            LEFT_CTRL | RIGHT_CTRL => held(&mut self.ctrl, key.pressed),
            LEFT_ALT | RIGHT_ALT => held(&mut self.alt, key.pressed),
            _ => {}
        }
        if let Some(position) = self.asked.iter().position(|code| *code == key.code) {
            if !key.pressed {
                self.asked.swap_remove(position);
            }
            return Outcome::Dropped;
        }
        match console_of(key.code) {
            Some(console) if key.pressed && self.ctrl > 0 && self.alt > 0 => {
                self.asked.push(key.code);
                Outcome::Switch(console)
            }
            _ => Outcome::Forward(key),
        }
    }
}

/// What the loop does with a key, once it knows whether the kiosk has the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Give it to the client.
    Send(Key),
    /// Ask the seat for console `n`.
    Console(u32),
    Nothing,
}

/// Without the console no key is for the client, but a console may still be asked for (to go back).
pub fn act(outcome: Outcome, console_is_ours: bool) -> Action {
    match outcome {
        Outcome::Forward(key) if console_is_ours => Action::Send(key),
        Outcome::Switch(console) => Action::Console(console),
        Outcome::Forward(_) | Outcome::Dropped => Action::Nothing,
    }
}

/// The devices of input in `dir` (`/dev/input`), `event0`, `event1`... in the order of their numbers.
pub fn event_nodes(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let number = name
            .to_str()
            .and_then(|name| name.strip_prefix("event"))
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u32>().ok());
        if let Some(number) = number {
            found.push((number, entry.path()));
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, path)| path).collect())
}

#[cfg(test)]
mod tests;
