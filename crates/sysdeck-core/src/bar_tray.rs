//! How the tray of the bar looks, as far as the user chooses: how large the small picture over
//! the corner of an icon (its overlay) is. Kept in `config.toml`, so it is untrusted: what is
//! not a sensible size is dropped.

use serde::{Deserialize, Serialize};

/// The overlay is this part of the icon, in percent, when nothing is chosen.
pub const DEFAULT_OVERLAY_PERCENT: u8 = 50;
/// The smallest and the largest an overlay can be asked to be: smaller is not seen, and
/// larger than the icon covers it.
pub const LEAST_OVERLAY_PERCENT: u8 = 20;
pub const MOST_OVERLAY_PERCENT: u8 = 100;

/// Where the icons of the tray are in the bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TrayPosition {
    /// After the workspaces.
    Left,
    Center,
    /// Before the words on the right: where they were first.
    #[default]
    Right,
}

impl TrayPosition {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];

    pub fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|position| position.key() == key)
    }

    /// The one after this, going round.
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        let after = Self::ALL.iter().copied().cycle().nth(at.saturating_add(1));
        after.unwrap_or(self)
    }
}

/// The sizes of the overlay that a change of it goes through, in percent.
pub const OVERLAY_STEPS: [u8; 7] = [20, 30, 40, 50, 65, 80, 100];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarTray {
    /// How large the overlay is, as a part of the icon in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay_percent: Option<u8>,
    /// Where the icons are, by the key of a [`TrayPosition`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
}

impl BarTray {
    pub fn is_unset(&self) -> bool {
        self.overlay_percent.is_none() && self.position.is_none()
    }

    /// The same choices with what is not sensible dropped.
    pub fn sanitized(mut self) -> Self {
        let range = LEAST_OVERLAY_PERCENT..=MOST_OVERLAY_PERCENT;
        self.overlay_percent = self.overlay_percent.filter(|p| range.contains(p));
        self.position = self
            .position
            .filter(|key| TrayPosition::from_key(key).is_some());
        self
    }

    /// Where the icons are: on the right, if nothing sensible was chosen.
    pub fn position(&self) -> TrayPosition {
        self.position
            .as_deref()
            .and_then(TrayPosition::from_key)
            .unwrap_or_default()
    }

    /// The size after this one in [`OVERLAY_STEPS`]: the first that is larger, or the smallest
    /// after the largest.
    pub fn next_overlay(&self) -> u8 {
        let now = self.overlay();
        OVERLAY_STEPS
            .into_iter()
            .find(|step| *step > now)
            .unwrap_or(OVERLAY_STEPS[0])
    }

    /// How large the overlay is, in percent of the icon.
    pub fn overlay(&self) -> u8 {
        self.overlay_percent.unwrap_or(DEFAULT_OVERLAY_PERCENT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_chosen_is_half_the_icon() {
        assert!(BarTray::default().is_unset());
        assert_eq!(BarTray::default().overlay(), DEFAULT_OVERLAY_PERCENT);
    }

    #[test]
    fn a_size_that_is_not_sensible_is_dropped_and_the_others_are_kept() {
        let with = |p| {
            BarTray {
                overlay_percent: Some(p),
                ..BarTray::default()
            }
            .sanitized()
            .overlay_percent
        };
        assert_eq!(with(0), None);
        assert_eq!(with(19), None);
        assert_eq!(with(101), None);
        assert_eq!(with(255), None);
        assert_eq!(with(20), Some(20));
        assert_eq!(with(35), Some(35));
        assert_eq!(with(100), Some(100));
    }

    #[test]
    fn the_icons_are_on_the_right_unless_the_user_chose_otherwise_and_a_wrong_choice_is_dropped() {
        assert_eq!(BarTray::default().position(), TrayPosition::Right);
        let chose = |key: &str| BarTray {
            position: Some(key.to_owned()),
            ..BarTray::default()
        };
        assert_eq!(chose("left").position(), TrayPosition::Left);
        assert_eq!(chose("center").position(), TrayPosition::Center);
        assert_eq!(chose("middle").sanitized().position, None);
        assert_eq!(
            chose("center").sanitized().position.as_deref(),
            Some("center")
        );
        assert!(!chose("left").is_unset());
    }

    #[test]
    fn the_positions_go_round_and_are_known_by_their_keys() {
        assert_eq!(TrayPosition::Left.next(), TrayPosition::Center);
        assert_eq!(TrayPosition::Center.next(), TrayPosition::Right);
        assert_eq!(TrayPosition::Right.next(), TrayPosition::Left);
        for position in TrayPosition::ALL {
            assert_eq!(TrayPosition::from_key(position.key()), Some(position));
        }
    }

    #[test]
    fn the_size_of_the_overlay_goes_up_by_steps_and_goes_back_to_the_smallest() {
        let at = |p: Option<u8>| BarTray {
            overlay_percent: p,
            ..BarTray::default()
        };
        assert_eq!(at(None).next_overlay(), 65);
        assert_eq!(at(Some(20)).next_overlay(), 30);
        assert_eq!(at(Some(45)).next_overlay(), 50);
        assert_eq!(at(Some(100)).next_overlay(), 20);
        // What is between the steps still goes to the next one.
        assert_eq!(at(Some(99)).next_overlay(), 100);
    }
}
