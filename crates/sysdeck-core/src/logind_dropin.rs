//! The one drop-in of logind that sysdeck writes, for the lid and idleness of a machine with
//! nobody logged in (a server, the login screen). `sysdeck-logindd` writes it; the panel reads
//! it, which anyone may.
//!
//! logind can say less than a session can: the lid, the lid on external power, and one idle
//! action for both supplies.

use crate::session_power::{Action, MAX_MINUTES};

pub const FILE_PATH: &str = "/etc/systemd/logind.conf.d/90-sysdeck.conf";
/// The most of the file that is read: it is a few lines.
pub const MAX_BYTES: u64 = 4 * 1024;

/// What is set; `None` leaves logind as the rest of its configuration has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dropin {
    pub lid: Option<Action>,
    pub lid_on_mains: Option<Action>,
    /// What is done after this many idle minutes; never `Action::Nothing`.
    pub idle: Option<(Action, u16)>,
}

fn value(action: Action) -> &'static str {
    match action {
        Action::Nothing => "ignore",
        Action::Suspend => "suspend",
        Action::Hibernate => "hibernate",
        Action::PowerOff => "poweroff",
    }
}

fn action(text: &str) -> Option<Action> {
    Action::ALL.into_iter().find(|a| value(*a) == text)
}

impl Dropin {
    /// From what a caller of the service sends: action keys, empty for "leave it", and the
    /// idle minutes, 0 when there is no idle action. Anything else is refused whole.
    pub fn from_wire(lid: &str, lid_on_mains: &str, idle: &str, minutes: u16) -> Option<Self> {
        let optional = |key: &str| match key {
            "" => Some(None),
            key => Action::from_key(key).map(Some),
        };
        let idle = match (optional(idle)?, minutes) {
            (None, 0) => None,
            (Some(action), 1..=MAX_MINUTES) if action != Action::Nothing => Some((action, minutes)),
            _ => return None,
        };
        Some(Self {
            lid: optional(lid)?,
            lid_on_mains: optional(lid_on_mains)?,
            idle,
        })
    }

    /// The `[Login]` settings, by logind's own names.
    pub fn settings(&self) -> Vec<(&'static str, String)> {
        let mut all = Vec::new();
        if let Some(a) = self.lid {
            all.push(("HandleLidSwitch", value(a).to_owned()));
        }
        if let Some(a) = self.lid_on_mains {
            all.push(("HandleLidSwitchExternalPower", value(a).to_owned()));
        }
        if let Some((a, minutes)) = self.idle {
            all.push(("IdleAction", value(a).to_owned()));
            all.push(("IdleActionSec", format!("{minutes}min")));
        }
        all
    }

    pub fn render(&self) -> String {
        let mut text = "# Written by sysdeck. What is changed by hand here is lost.\n".to_owned();
        text.push_str("[Login]\n");
        for (key, value) in self.settings() {
            text.push_str(&format!("{key}={value}\n"));
        }
        text
    }

    /// Reads a file sysdeck wrote; a line it would not write is left out.
    pub fn parse(text: &str) -> Self {
        let mut found = Self::default();
        let (mut idle, mut minutes) = (None, None);
        for (key, text) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "HandleLidSwitch" => found.lid = action(text),
                "HandleLidSwitchExternalPower" => found.lid_on_mains = action(text),
                "IdleAction" => idle = action(text).filter(|a| *a != Action::Nothing),
                "IdleActionSec" => {
                    minutes = text
                        .strip_suffix("min")
                        .and_then(|m| m.parse().ok())
                        .filter(|m| (1..=MAX_MINUTES).contains(m));
                }
                _ => {}
            }
        }
        found.idle = idle.zip(minutes);
        found
    }
}

#[cfg(test)]
mod tests;
