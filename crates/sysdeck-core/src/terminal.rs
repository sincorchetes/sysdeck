//! What the user chose for the Terminal panel: how many lines of history each pane keeps. Kept
//! in `config.toml`, so it is untrusted: what is not a sensible number is dropped.

use serde::{Deserialize, Serialize};

/// Lines of history a pane keeps when nothing is chosen.
pub const DEFAULT_SCROLLBACK: usize = 1000;
/// The least and the most that can be asked for. A pane costs about its columns in cells for each
/// line, up to 16 panes, so the most is a bound on memory and not a taste.
pub const LEAST_SCROLLBACK: usize = 100;
pub const MOST_SCROLLBACK: usize = 5000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    /// Lines of history for each pane.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrollback: Option<usize>,
}

impl TerminalSettings {
    pub fn is_unset(&self) -> bool {
        self.scrollback.is_none()
    }

    /// The same choices with what is not sensible dropped.
    pub fn sanitized(mut self) -> Self {
        self.scrollback = self
            .scrollback
            .filter(|lines| (LEAST_SCROLLBACK..=MOST_SCROLLBACK).contains(lines));
        self
    }

    /// Lines of history for each pane.
    pub fn scrollback(&self) -> usize {
        self.scrollback.unwrap_or(DEFAULT_SCROLLBACK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(lines: usize) -> Option<usize> {
        TerminalSettings {
            scrollback: Some(lines),
        }
        .sanitized()
        .scrollback
    }

    #[test]
    fn nothing_chosen_is_the_default() {
        assert!(TerminalSettings::default().is_unset());
        assert_eq!(TerminalSettings::default().scrollback(), DEFAULT_SCROLLBACK);
    }

    #[test]
    fn a_number_outside_the_bounds_is_dropped_and_the_others_are_kept() {
        assert_eq!(with(0), None);
        assert_eq!(with(99), None);
        assert_eq!(with(5001), None);
        assert_eq!(with(usize::MAX), None);
        assert_eq!(with(100), Some(100));
        assert_eq!(with(2500), Some(2500));
        assert_eq!(with(5000), Some(5000));
    }

    #[test]
    fn a_wrong_number_leaves_the_default() {
        let wrong = TerminalSettings {
            scrollback: Some(10),
        }
        .sanitized();
        assert_eq!(wrong.scrollback(), DEFAULT_SCROLLBACK);
    }
}
