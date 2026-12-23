//! Whether each monitor is driven in HDR, as a file in the folder of the session: the compositor
//! writes it when something changes (a monitor is lit, its HDR is refused, it goes), and
//! `sysdeck-wm --hdr-status` and the Display panel read it. With `SYSDECK_WM_HDR` off the compositor
//! writes nothing, so there is no file, and that is what "not asked for" looks like.
//!
//! One line for each monitor, the name of the connector and a word:
//!
//! ```text
//! HDMI-A-1 hdr
//! eDP-1 sdr
//! DP-2 refused-modeset
//! ```
//!
//! What is read is bounded, and a line that makes no sense is left out.

use std::fs;
use std::io;

use crate::number::{get_text, put_text, take_away};
use crate::text::is_plain_name;
use crate::{Folders, MAX_MONITORS};

/// More than a file of this kind takes, in bytes.
const LONGEST: u64 = 2048;
const HEADER: &str = "# Written by sysdeck-wm. Changes made by hand may be lost.\n";

/// Why the card or the monitor said no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The test of the commit failed, or the card gave no framebuffer of ten bits.
    Test,
    /// The commit that does the modeset failed.
    Modeset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Sdr,
    Hdr,
    /// HDR was asked for and refused: the monitor stays in SDR until it is unplugged.
    Refused(Reason),
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Self::Sdr => "sdr",
            Self::Hdr => "hdr",
            Self::Refused(Reason::Test) => "refused-test",
            Self::Refused(Reason::Modeset) => "refused-modeset",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        [
            Self::Sdr,
            Self::Hdr,
            Self::Refused(Reason::Test),
            Self::Refused(Reason::Modeset),
        ]
        .into_iter()
        .find(|status| status.word() == word)
    }
}

/// What the file said of one monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub name: String,
    pub status: Status,
}

/// What a program that looks finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// There is no file: HDR was not asked for, or the compositor is not running.
    NotAsked,
    /// There is one, and it is not what the compositor writes (too long, or not text).
    Unreadable,
    /// The monitors it said, which may be none.
    Monitors(Vec<Monitor>),
}

/// Says how each monitor is. A name that cannot go into a file as it is, and the monitors after
/// the most that are kept, are left out.
pub fn set(folders: &Folders, monitors: &[Monitor]) -> io::Result<()> {
    put_text(folders, "hdr", &render(monitors))
}

/// Takes the file away, for the session that stops asking for HDR. Nothing there is not an error.
pub fn clear(folders: &Folders) -> io::Result<()> {
    take_away(&folders.hdr())
}

/// What the compositor said.
pub fn read(folders: &Folders) -> Report {
    if matches!(fs::metadata(folders.hdr()), Err(error) if error.kind() == io::ErrorKind::NotFound)
    {
        return Report::NotAsked;
    }
    get_text(&folders.hdr(), LONGEST)
        .map_or(Report::Unreadable, |text| Report::Monitors(parse(&text)))
}

fn render(monitors: &[Monitor]) -> String {
    let mut text = String::from(HEADER);
    for monitor in monitors
        .iter()
        .filter(|monitor| is_plain_name(&monitor.name))
        .take(MAX_MONITORS)
    {
        text.push_str(&format!("{} {}\n", monitor.name, monitor.status.word()));
    }
    text
}

fn parse(text: &str) -> Vec<Monitor> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_ascii_whitespace();
            let (name, word) = (words.next()?, words.next()?);
            let monitor = Monitor {
                name: name.to_owned(),
                status: Status::from_word(word)?,
            };
            (words.next().is_none() && is_plain_name(name)).then_some(monitor)
        })
        .take(MAX_MONITORS)
        .collect()
}

#[cfg(test)]
mod tests;
