//! How long the notifications of `sysdeck-notifyd` stay, as far as the user chooses. Kept in
//! `config.toml` (`[notifications]`), so it is untrusted: what is not a sensible number of
//! seconds is dropped.

use serde::{Deserialize, Serialize};

/// Seconds a notification stays when the program leaves it to us and nothing is chosen.
pub const DEFAULT_TIMEOUT_SECONDS: u32 = 6;
/// The least and the most that `timeout` can be.
pub const LEAST_TIMEOUT_SECONDS: u32 = 1;
pub const MOST_TIMEOUT_SECONDS: u32 = 60;
/// Seconds after which a notification that would stay until it is clicked (a critical one, or
/// one that asked for no end) goes anyway, when nothing is chosen.
pub const DEFAULT_STICKY_SECONDS: u32 = 30;
/// The most that `sticky_timeout` can be. Zero is allowed: it is "until it is clicked".
pub const MOST_STICKY_SECONDS: u32 = 3600;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    /// Seconds a notification stays when the program does not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u32>,
    /// Seconds after which a notification that would stay until clicked goes; 0 is never.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sticky_timeout: Option<u32>,
}

impl NotificationSettings {
    pub fn is_unset(&self) -> bool {
        self.timeout.is_none() && self.sticky_timeout.is_none()
    }

    /// The same choices with what is not sensible dropped.
    pub fn sanitized(mut self) -> Self {
        self.timeout = self
            .timeout
            .filter(|s| (LEAST_TIMEOUT_SECONDS..=MOST_TIMEOUT_SECONDS).contains(s));
        self.sticky_timeout = self.sticky_timeout.filter(|s| *s <= MOST_STICKY_SECONDS);
        self
    }

    /// Seconds a notification stays when the program does not say.
    pub fn timeout(&self) -> u32 {
        self.timeout.unwrap_or(DEFAULT_TIMEOUT_SECONDS)
    }

    /// Seconds after which a notification that would stay until clicked goes, or nothing when
    /// the user chose that it stays.
    pub fn sticky_timeout(&self) -> Option<u32> {
        match self.sticky_timeout.unwrap_or(DEFAULT_STICKY_SECONDS) {
            0 => None,
            seconds => Some(seconds),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(timeout: Option<u32>, sticky: Option<u32>) -> NotificationSettings {
        NotificationSettings {
            timeout,
            sticky_timeout: sticky,
        }
        .sanitized()
    }

    #[test]
    fn nothing_chosen_is_six_seconds_and_thirty_for_those_that_stay() {
        let unset = NotificationSettings::default();
        assert!(unset.is_unset());
        assert_eq!(unset.timeout(), 6);
        assert_eq!(unset.sticky_timeout(), Some(30));
    }

    #[test]
    fn it_is_set_as_soon_as_one_of_the_two_is_chosen() {
        assert!(!with(Some(5), None).is_unset());
        assert!(!with(None, Some(5)).is_unset());
        assert!(!with(Some(5), Some(5)).is_unset());
        assert!(with(None, None).is_unset());
    }

    #[test]
    fn the_bounds_are_what_the_design_says() {
        assert_eq!(
            (
                LEAST_TIMEOUT_SECONDS,
                MOST_TIMEOUT_SECONDS,
                MOST_STICKY_SECONDS
            ),
            (1, 60, 3600)
        );
    }

    #[test]
    fn a_timeout_outside_its_bounds_is_dropped_and_the_edges_are_kept() {
        assert_eq!(with(Some(0), None).timeout, None);
        assert_eq!(with(Some(1), None).timeout, Some(1));
        assert_eq!(with(Some(60), None).timeout, Some(60));
        assert_eq!(with(Some(61), None).timeout, None);
        assert_eq!(with(Some(u32::MAX), None).timeout, None);
    }

    #[test]
    fn a_sticky_timeout_of_zero_means_until_clicked_and_more_than_an_hour_is_dropped() {
        assert_eq!(with(None, Some(0)).sticky_timeout(), None);
        assert_eq!(with(None, Some(3600)).sticky_timeout(), Some(3600));
        assert_eq!(with(None, Some(3601)).sticky_timeout, None);
        assert_eq!(with(None, Some(3601)).sticky_timeout(), Some(30));
        assert_eq!(with(None, Some(90)).sticky_timeout(), Some(90));
    }

    #[test]
    fn the_table_of_config_toml_is_read_and_a_wrong_value_inside_it_is_dropped() {
        let read = |text: &str| {
            toml::from_str::<crate::config::Config>(text)
                .unwrap()
                .notifications
                .sanitized()
        };
        let good = read("[notifications]\ntimeout = 15\nsticky_timeout = 0\n");
        assert_eq!((good.timeout(), good.sticky_timeout()), (15, None));
        let bad = read("[notifications]\ntimeout = 9999\nsticky_timeout = 20\n");
        assert_eq!((bad.timeout(), bad.sticky_timeout()), (6, Some(20)));
        assert!(read("").is_unset());
    }

    #[test]
    fn a_wrong_value_does_not_cost_the_other() {
        let kept = with(Some(500), Some(10));
        assert_eq!((kept.timeout, kept.sticky_timeout), (None, Some(10)));
    }
}
