//! What can be changed here, and how a change reaches the configuration.

use sysdeck_core::config::Config;
use sysdeck_panel::palette::Profile;

/// A module of this build, whether it is on or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub id: String,
    pub title: String,
}

/// A line that can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Profile,
    Icons,
    /// The module at this place of the list.
    Module(usize),
}

/// Lines before the first module: the two choices and the title of the modules.
pub const LINES_BEFORE_MODULES: usize = 3;

impl Row {
    /// The rows there are for `modules` modules, in the order they are drawn.
    pub fn all(modules: usize) -> Vec<Row> {
        [Row::Profile, Row::Icons]
            .into_iter()
            .chain((0..modules).map(Row::Module))
            .collect()
    }

    /// The line the row is drawn on.
    pub fn line(self) -> usize {
        match self {
            Row::Profile => 0,
            Row::Icons => 1,
            Row::Module(at) => LINES_BEFORE_MODULES + at,
        }
    }

    /// The row drawn on `line`, if one is.
    pub fn at_line(line: usize, modules: usize) -> Option<Row> {
        match line {
            0 => Some(Row::Profile),
            1 => Some(Row::Icons),
            at if at >= LINES_BEFORE_MODULES && at - LINES_BEFORE_MODULES < modules => {
                Some(Row::Module(at - LINES_BEFORE_MODULES))
            }
            _ => None,
        }
    }
}

/// One change of the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Profile(Profile),
    AsciiIcons(bool),
    Module { id: String, on: bool },
}

impl Change {
    pub fn apply(&self, config: &mut Config) {
        match self {
            Change::Profile(profile) => config.profile = Some(profile.key().to_owned()),
            Change::AsciiIcons(on) => config.ascii_icons = Some(*on),
            Change::Module { id, on } => config.set_enabled(id, *on),
        }
    }
}

/// The profile after `profile` in the list, going round.
pub fn next_profile(profile: Profile) -> Profile {
    let all = Profile::ALL;
    let at = all.iter().position(|p| *p == profile).unwrap_or(0);
    all[(at + 1) % all.len()]
}

#[cfg(test)]
mod tests;
