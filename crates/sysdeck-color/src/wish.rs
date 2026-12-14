//! What the user wants of the color, as the `color` file beside sysdeck's configuration says it:
//! one `key = value` on each line, written by the Display panel and read by the compositor.
//! What is read is bounded and what makes no sense is left out, the rest of the file is kept.
//!
//! ```text
//! night = on
//! day = 6500
//! warm = 4000
//! from = 22:00
//! to = 06:00
//! transition = 60
//! profile DP-1 = /home/user/.local/share/icc/screen.icc
//! ```

use std::fmt::Write;

use crate::night::{MINUTES_PER_DAY, NightLight};
use crate::temperature::Kelvin;

/// Lines of the file that are looked at, and the profiles that are kept.
const MAX_LINES: usize = 256;
pub const MAX_PROFILES: usize = 16;
const MAX_NAME: usize = 64;
const MAX_PATH: usize = 4096;
/// The longest a change may take: half a day.
const MAX_TRANSITION: u16 = MINUTES_PER_DAY / 2;

/// The profile of a monitor, by the name of its connector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub monitor: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wish {
    pub night: NightLight,
    pub profiles: Vec<Profile>,
}

impl Wish {
    /// The profile asked for a monitor.
    pub fn profile_of(&self, monitor: &str) -> Option<&str> {
        let found = self.profiles.iter().find(|p| p.monitor == monitor);
        found.map(|profile| profile.path.as_str())
    }
}

/// The minute of the day of a clock as `H:MM` or `HH:MM`; none if it is not a time of a day.
pub fn parse_clock(text: &str) -> Option<u16> {
    let (hours, minutes) = text.split_once(':')?;
    let (hours, minutes): (u16, u16) = (hours.trim().parse().ok()?, minutes.trim().parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// A minute of the day as `HH:MM`; one past the day is that of the next.
pub fn format_clock(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60 % 24, minute % 60)
}

/// A name of a connector: one word with nothing in it that is not printable.
fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME && name.chars().all(|c| c.is_ascii_graphic())
}

/// A path to a file of the user: absolute, in one line.
fn is_path(path: &str) -> bool {
    path.starts_with('/') && path.len() <= MAX_PATH && !path.chars().any(char::is_control)
}

pub fn parse(text: &str) -> Wish {
    let mut wish = Wish::default();
    for line in text.lines().take(MAX_LINES) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let number = || value.parse::<u16>().ok();
        match key {
            "night" => match value {
                "on" => wish.night.enabled = true,
                "off" => wish.night.enabled = false,
                _ => {}
            },
            "day" => wish.night.day = number().map_or(wish.night.day, Kelvin::new),
            "warm" => wish.night.night = number().map_or(wish.night.night, Kelvin::new),
            "from" => wish.night.from = parse_clock(value).unwrap_or(wish.night.from),
            "to" => wish.night.to = parse_clock(value).unwrap_or(wish.night.to),
            "transition" => {
                let kept = number().map_or(wish.night.transition, |n| n.min(MAX_TRANSITION));
                wish.night.transition = kept;
            }
            _ => profile(&mut wish, key, value),
        }
    }
    wish
}

/// `profile NAME = PATH`: a later line for the same monitor replaces the earlier.
fn profile(wish: &mut Wish, key: &str, path: &str) {
    let Some(("profile", monitor)) = key.split_once(char::is_whitespace) else {
        return;
    };
    let monitor = monitor.trim();
    if !is_name(monitor) || !is_path(path) {
        return;
    }
    let new = Profile {
        monitor: monitor.to_owned(),
        path: path.to_owned(),
    };
    if let Some(known) = wish.profiles.iter_mut().find(|p| p.monitor == monitor) {
        *known = new;
    } else if wish.profiles.len() < MAX_PROFILES {
        wish.profiles.push(new);
    }
}

pub fn render(wish: &Wish) -> String {
    let night = &wish.night;
    let mut text = String::new();
    // Writing to a string cannot fail.
    let _ = writeln!(text, "night = {}", if night.enabled { "on" } else { "off" });
    let _ = writeln!(text, "day = {}", night.day.get());
    let _ = writeln!(text, "warm = {}", night.night.get());
    let _ = writeln!(text, "from = {}", format_clock(night.from));
    let _ = writeln!(text, "to = {}", format_clock(night.to));
    let _ = writeln!(text, "transition = {}", night.transition);
    for profile in &wish.profiles {
        let _ = writeln!(text, "profile {} = {}", profile.monitor, profile.path);
    }
    text
}

#[cfg(test)]
mod tests;
