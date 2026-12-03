//! How a laptop charges its battery: to the top, up to 80 %, or not at all while on the mains
//! (bypass: the machine runs from the charger and the battery is left alone).
//!
//! Only some laptops let software say it: the kernel offers `charge_control_end_threshold` and
//! `charge_behaviour` under `class/power_supply/BAT*`. What each mode writes is decided here and
//! nowhere else; the service takes the name of a mode and nothing more, and the udev rule that
//! lets it write is made for the same two files. Reading needs no privilege. What the kernel says
//! is untrusted: a file is read up to a few bytes and what is not a word or a number is ignored.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// How much of a file is read: they hold a number or a short list of words.
const MAX_FILE: u64 = 128;
/// Most batteries looked at.
const MAX_BATTERIES: usize = 8;
/// The words of `charge_behaviour` sysdeck knows how to write.
const AUTO: &str = "auto";
const INHIBIT: &str = "inhibit-charge";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Charge to the top.
    Full,
    /// Stop charging at 80 %, which is kinder to the battery.
    Limit80,
    /// Do not charge: run from the charger and leave the battery as it is.
    Bypass,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Full, Mode::Limit80, Mode::Bypass];

    /// The name the caller gives the service: nothing else is accepted.
    pub fn key(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Limit80 => "limit-80",
            Self::Bypass => "bypass",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }
}

/// The two files of one battery that matter, when it has them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Battery {
    /// `charge_control_end_threshold`.
    threshold: Option<PathBuf>,
    /// `charge_behaviour`, and the words it offers.
    behaviour: Option<(PathBuf, Vec<String>)>,
}

fn text(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

fn is_word(word: &str) -> bool {
    !word.is_empty() && word.len() <= 32 && word.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

/// The words of `charge_behaviour` (`[auto] inhibit-charge`) and the one that is set.
fn behaviour_words(path: &Path) -> Option<(Vec<String>, Option<String>)> {
    let text = text(path)?;
    let (mut words, mut current) = (vec![], None);
    for token in text.split_whitespace() {
        let word = token.trim_start_matches('[').trim_end_matches(']');
        if !is_word(word) {
            return None;
        }
        if token.starts_with('[') {
            current = Some(word.to_owned());
        }
        words.push(word.to_owned());
    }
    (words.len() <= 8).then_some((words, current))
}

fn batteries(root: &Path) -> Vec<Battery> {
    let Ok(entries) = std::fs::read_dir(root.join("class/power_supply")) else {
        return vec![];
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| text(&p.join("type")).as_deref() == Some("Battery"))
        .collect();
    found.sort();
    found.truncate(MAX_BATTERIES);
    found
        .iter()
        .map(|dir| {
            let behaviour = dir.join("charge_behaviour");
            Battery {
                threshold: Some(dir.join("charge_control_end_threshold")).filter(|p| p.exists()),
                behaviour: behaviour_words(&behaviour).map(|(words, _)| (behaviour, words)),
            }
        })
        .filter(|b| b.threshold.is_some() || b.behaviour.is_some())
        .collect()
}

impl Battery {
    fn takes_bypass(&self) -> bool {
        self.behaviour
            .as_ref()
            .is_some_and(|(_, words)| words.iter().any(|w| w == INHIBIT))
    }

    fn takes_auto(&self) -> bool {
        self.behaviour
            .as_ref()
            .is_some_and(|(_, words)| words.iter().any(|w| w == AUTO))
    }

    fn takes(&self, mode: Mode) -> bool {
        match mode {
            Mode::Full => true,
            Mode::Limit80 => self.threshold.is_some(),
            Mode::Bypass => self.takes_bypass(),
        }
    }

    /// The files this battery is given for `mode`, with what is written to each.
    fn writes(&self, mode: Mode) -> Vec<(PathBuf, &'static str)> {
        let mut writes = vec![];
        let level = match mode {
            Mode::Full => Some("100"),
            Mode::Limit80 => Some("80"),
            Mode::Bypass => None,
        };
        if let (Some(path), Some(level)) = (&self.threshold, level) {
            writes.push((path.clone(), level));
        }
        if let Some((path, _)) = &self.behaviour {
            match mode {
                Mode::Bypass => writes.push((path.clone(), INHIBIT)),
                _ if self.takes_auto() => writes.push((path.clone(), AUTO)),
                _ => {}
            }
        }
        writes
    }

    /// The mode this battery is in, if what is set is exactly one of them.
    fn current(&self) -> Option<Mode> {
        let behaviour = self
            .behaviour
            .as_ref()
            .and_then(|(path, _)| behaviour_words(path)?.1);
        if behaviour.as_deref() == Some(INHIBIT) {
            return Some(Mode::Bypass);
        }
        if behaviour.as_deref().is_some_and(|b| b != AUTO) {
            return None;
        }
        let level = match &self.threshold {
            Some(path) => text(path)?.parse::<u8>().ok()?,
            None => 100,
        };
        match level {
            100 => Some(Mode::Full),
            80 if self.threshold.is_some() => Some(Mode::Limit80),
            _ => None,
        }
    }
}

/// Every file `mode` writes on this machine, with the value: empty when nothing here takes it.
pub fn plan(root: &Path, mode: Mode) -> Vec<(PathBuf, &'static str)> {
    batteries(root)
        .iter()
        .filter(|b| b.takes(mode))
        .flat_map(|b| b.writes(mode))
        .collect()
}

/// The modes this machine takes; none when it has no way to control the charge.
pub fn offered(root: &Path) -> Vec<Mode> {
    let batteries = batteries(root);
    Mode::ALL
        .into_iter()
        .filter(|m| batteries.iter().any(|b| b.takes(*m)))
        .collect()
}

/// The mode in use: every battery that can be controlled must be in the same one.
pub fn active(root: &Path) -> Option<Mode> {
    let modes: Vec<Option<Mode>> = batteries(root).iter().map(Battery::current).collect();
    let first = (*modes.first()?)?;
    modes.iter().all(|m| *m == Some(first)).then_some(first)
}

#[cfg(test)]
mod tests;
