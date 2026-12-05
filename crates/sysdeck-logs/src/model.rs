//! What the panel shows, in its own terms.
//!
//! A journal entry is written by whoever can log, which is any program of any user, so **every
//! text in it is untrusted**: it is cleaned of terminal escape sequences and control characters
//! and cut before it is kept, so a program cannot clear the screen, move the cursor, set the title
//! or fill the memory of sysdeck by logging.

use std::fmt;

use crate::range::Range;

/// Longest message kept, in characters.
pub const MAX_MESSAGE: usize = 2000;
/// Longest value of a field kept, and most fields kept, for the detail of an entry.
pub const MAX_VALUE: usize = 1000;
pub const MAX_FIELDS: usize = 96;
/// Longest name of a field or a unit.
pub const MAX_NAME: usize = 128;

/// Text from a log, safe to draw: escape sequences taken out, the other control characters
/// (but the tab, kept as a space) replaced, and at most `most` characters.
pub fn clean(bytes: &[u8], most: usize) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    let (mut count, mut chars) = (0_usize, text.chars().peekable());
    while let Some(c) = chars.next() {
        if count >= most {
            break;
        }
        let kept = match c {
            '\u{1b}' => {
                skip_escape(&mut chars);
                None
            }
            '\t' | '\n' | '\r' => Some(' '),
            c if c.is_control() => Some('\u{fffd}'),
            c => Some(c),
        };
        if let Some(kept) = kept {
            out.push(kept);
            count += 1;
        }
    }
    out
}

/// Takes out what follows an `ESC`: a CSI (`[`... a final byte), an OSC (`]`... until `BEL` or
/// `ESC \`), or a single character of the others.
fn skip_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match chars.next() {
        Some('[') => {
            for c in chars.by_ref() {
                if ('\u{40}'..='\u{7e}').contains(&c) {
                    break;
                }
            }
        }
        Some(']') => {
            while let Some(c) = chars.next() {
                if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                    break;
                }
            }
        }
        _ => {}
    }
}

/// How serious an entry is, as `syslog` says: 0 is an emergency and 7 is debugging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Priority(pub u8);

impl Priority {
    pub const INFO: Priority = Priority(6);

    /// The priority of an entry: `PRIORITY` is a digit; an entry with none is plain information.
    pub fn of(field: Option<&[u8]>) -> Self {
        match field {
            Some([digit @ b'0'..=b'7']) => Priority(digit - b'0'),
            _ => Self::INFO,
        }
    }

    /// The short word for it, in the order of the levels.
    pub fn word(self) -> &'static str {
        [
            "emerg", "alert", "crit", "err", "warn", "notice", "info", "debug",
        ][usize::from(self.0.min(7))]
    }
}

/// Where an entry is in the journal: when it was written, and which one of those of that moment.
/// A cursor of the journal says it exactly, so paging never repeats or loses an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    pub time: u64,
    pub cursor: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub position: Position,
    /// Microseconds since the epoch.
    pub time: u64,
    pub priority: Priority,
    /// The unit that wrote it, or the program when it is not a unit's.
    pub source: String,
    pub pid: Option<u32>,
    pub message: String,
    /// The boot it belongs to, as the hexadecimal id.
    pub boot: String,
    /// Every field, for the detail, in the order the journal keeps them.
    pub fields: Vec<(String, String)>,
}

/// How serious an entry has to be to be shown: that level or worse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    All,
    Error,
    Warning,
    Notice,
    Info,
}

impl Level {
    pub const ALL: [Level; 5] = [
        Level::All,
        Level::Error,
        Level::Warning,
        Level::Notice,
        Level::Info,
    ];

    /// The worst-to-least priority numbers that pass, or none for everything.
    pub fn priorities(self) -> Option<std::ops::RangeInclusive<u8>> {
        match self {
            Level::All => None,
            Level::Error => Some(0..=3),
            Level::Warning => Some(0..=4),
            Level::Notice => Some(0..=5),
            Level::Info => Some(0..=6),
        }
    }

    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// Which boots are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    /// The one that is running.
    Current,
    All,
}

/// How far back to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Hour,
    Day,
    Week,
    Forever,
}

impl Window {
    pub const ALL: [Window; 4] = [Window::Hour, Window::Day, Window::Week, Window::Forever];

    pub fn seconds(self) -> Option<u64> {
        match self {
            Window::Hour => Some(3_600),
            Window::Day => Some(86_400),
            Window::Week => Some(7 * 86_400),
            Window::Forever => None,
        }
    }

    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|w| *w == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// What the user asked to see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub level: Level,
    /// A unit by its name (`sshd.service`), or none for every one.
    pub unit: Option<String>,
    pub boot: Boot,
    pub window: Window,
    /// Chosen ends; while either is set they are what is looked at, not the window.
    pub range: Range,
    /// Text the message must contain, whatever its case.
    pub text: Option<String>,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            level: Level::Info,
            unit: None,
            boot: Boot::Current,
            window: Window::Day,
            range: Range::default(),
            text: None,
        }
    }
}

/// What a request for entries came to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    /// Oldest first.
    pub entries: Vec<Entry>,
    /// There is nothing older to ask for.
    pub exhausted: bool,
    /// A search stopped looking before it found enough: it went back as far as this.
    pub searched_to: Option<u64>,
}

/// Why the journal could not be read, in words a person can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// There is no journal on this machine that this user may read.
    Unreadable,
    Other(String),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable => f.write_str("no journal that this user may read"),
            Self::Other(reason) => f.write_str(reason),
        }
    }
}

#[cfg(test)]
mod tests;
