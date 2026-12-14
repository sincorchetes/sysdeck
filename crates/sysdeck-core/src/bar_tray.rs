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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarTray {
    /// How large the overlay is, as a part of the icon in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay_percent: Option<u8>,
}

impl BarTray {
    pub fn is_unset(&self) -> bool {
        self.overlay_percent.is_none()
    }

    /// The same choices with what is not sensible dropped.
    pub fn sanitized(mut self) -> Self {
        let range = LEAST_OVERLAY_PERCENT..=MOST_OVERLAY_PERCENT;
        self.overlay_percent = self.overlay_percent.filter(|p| range.contains(p));
        self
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
}
