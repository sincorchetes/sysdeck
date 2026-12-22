//! Which indicators the bar shows (Wi-Fi, VPN, Ethernet, sound, Bluetooth, recording, player, power profile, power) and
//! where, as far as the user chooses. Kept in `config.toml`, so it is untrusted: a place that
//! is not one is dropped. See `docs/design/bar-indicators.md`.

use serde::{Deserialize, Serialize};

use crate::bar_tray::TrayPosition;

/// One of the icons the bar can show, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indicator {
    Record,
    Vpn,
    Ethernet,
    Wifi,
    Bluetooth,
    Player,
    Sound,
    Profile,
    Keyring,
    Clipboard,
    Printing,
    Backups,
    Power,
}

impl Indicator {
    pub const ALL: [Self; 13] = [
        Self::Record,
        Self::Vpn,
        Self::Ethernet,
        Self::Wifi,
        Self::Bluetooth,
        Self::Player,
        Self::Sound,
        Self::Profile,
        Self::Keyring,
        Self::Clipboard,
        Self::Printing,
        Self::Backups,
        Self::Power,
    ];

    /// The name it has in `config.toml`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Record => "record",
            Self::Vpn => "vpn",
            Self::Ethernet => "ethernet",
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::Player => "player",
            Self::Sound => "sound",
            Self::Profile => "profile",
            Self::Keyring => "keyring",
            Self::Clipboard => "clipboard",
            Self::Printing => "printing",
            Self::Backups => "backups",
            Self::Power => "power",
        }
    }
}

/// Every indicator is on unless the user turned it off, so a configuration without this
/// section shows them all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarIndicators {
    /// Where the icons are, by the key of a [`TrayPosition`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vpn: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ethernet: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wifi: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bluetooth: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyring: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipboard: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backups: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<bool>,
}

impl BarIndicators {
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    /// The same choices with a place that is not one dropped.
    pub fn sanitized(mut self) -> Self {
        self.place = self
            .place
            .filter(|key| TrayPosition::from_key(key).is_some());
        self
    }

    /// Where the icons are: on the right, if nothing sensible was chosen.
    pub fn place(&self) -> TrayPosition {
        self.place
            .as_deref()
            .and_then(TrayPosition::from_key)
            .unwrap_or_default()
    }

    /// Whether the bar shows `indicator`: it does, unless the user turned it off.
    pub fn is_on(&self, indicator: Indicator) -> bool {
        let chosen = match indicator {
            Indicator::Record => self.record,
            Indicator::Vpn => self.vpn,
            Indicator::Ethernet => self.ethernet,
            Indicator::Wifi => self.wifi,
            Indicator::Bluetooth => self.bluetooth,
            Indicator::Player => self.player,
            Indicator::Sound => self.sound,
            Indicator::Profile => self.profile,
            Indicator::Keyring => self.keyring,
            Indicator::Clipboard => self.clipboard,
            Indicator::Printing => self.printing,
            Indicator::Backups => self.backups,
            Indicator::Power => self.power,
        };
        chosen.unwrap_or(true)
    }

    pub fn set(&mut self, indicator: Indicator, on: bool) {
        let slot = match indicator {
            Indicator::Record => &mut self.record,
            Indicator::Vpn => &mut self.vpn,
            Indicator::Ethernet => &mut self.ethernet,
            Indicator::Wifi => &mut self.wifi,
            Indicator::Bluetooth => &mut self.bluetooth,
            Indicator::Player => &mut self.player,
            Indicator::Sound => &mut self.sound,
            Indicator::Profile => &mut self.profile,
            Indicator::Keyring => &mut self.keyring,
            Indicator::Clipboard => &mut self.clipboard,
            Indicator::Printing => &mut self.printing,
            Indicator::Backups => &mut self.backups,
            Indicator::Power => &mut self.power,
        };
        *slot = Some(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_chosen_shows_every_indicator_on_the_right() {
        let none = BarIndicators::default();
        assert!(none.is_unset());
        assert_eq!(none.place(), TrayPosition::Right);
        assert!(Indicator::ALL.into_iter().all(|i| none.is_on(i)));
    }

    #[test]
    fn turning_one_off_leaves_the_others_on() {
        for off in Indicator::ALL {
            let mut chosen = BarIndicators::default();
            chosen.set(off, false);
            for other in Indicator::ALL {
                assert_eq!(chosen.is_on(other), other != off, "{off:?} {other:?}");
            }
            chosen.set(off, true);
            assert!(chosen.is_on(off));
        }
    }

    #[test]
    fn a_place_that_is_not_one_is_dropped_and_the_others_are_kept() {
        let chose = |key: &str| BarIndicators {
            place: Some(key.to_owned()),
            ..BarIndicators::default()
        };
        assert_eq!(chose("center").sanitized().place(), TrayPosition::Center);
        assert_eq!(chose("middle").sanitized().place, None);
        let mut mixed = chose("middle");
        mixed.set(Indicator::Wifi, false);
        assert!(!mixed.sanitized().is_on(Indicator::Wifi));
    }

    #[test]
    fn power_is_on_by_default_and_survives_a_round_trip_through_the_file() {
        assert!(BarIndicators::default().is_on(Indicator::Power));
        let mut chosen = BarIndicators::default();
        chosen.set(Indicator::Power, false);
        let text = toml::to_string(&chosen).unwrap();
        assert_eq!(text.trim(), "power = false");
        let loaded: BarIndicators = toml::from_str(&text).unwrap();
        assert_eq!(loaded, chosen);
        assert!(!loaded.is_on(Indicator::Power));
        assert!(loaded.is_on(Indicator::Record));
    }

    #[test]
    fn printing_is_on_by_default_and_is_turned_off_by_its_own_key() {
        let mut chosen = BarIndicators::default();
        assert!(chosen.is_on(Indicator::Printing));
        chosen.set(Indicator::Printing, false);
        assert_eq!(toml::to_string(&chosen).unwrap().trim(), "printing = false");
        assert!(!chosen.is_on(Indicator::Printing));
        assert!(chosen.is_on(Indicator::Clipboard));
    }

    #[test]
    fn backups_is_on_by_default_and_is_turned_off_by_its_own_key() {
        let mut chosen = BarIndicators::default();
        assert!(chosen.is_on(Indicator::Backups));
        chosen.set(Indicator::Backups, false);
        assert_eq!(toml::to_string(&chosen).unwrap().trim(), "backups = false");
        assert!(!chosen.is_on(Indicator::Backups));
        assert!(chosen.is_on(Indicator::Printing));
        assert_eq!(Indicator::Backups.key(), "backups");
    }

    #[test]
    fn a_power_that_is_not_a_boolean_is_refused_and_a_bad_place_leaves_it_alone() {
        assert!(toml::from_str::<BarIndicators>("power = \"yes\"").is_err());
        assert!(toml::from_str::<BarIndicators>("power = 3").is_err());
        let loaded: BarIndicators = toml::from_str("place = \"middle\"\npower = false").unwrap();
        let clean = loaded.sanitized();
        assert_eq!(clean.place, None);
        assert!(!clean.is_on(Indicator::Power));
    }

    #[test]
    fn the_keys_are_the_names_of_the_file_and_all_differ() {
        let keys: Vec<_> = Indicator::ALL.into_iter().map(Indicator::key).collect();
        let mut unique = keys.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), keys.len());
        let mut chosen = BarIndicators::default();
        for indicator in Indicator::ALL {
            chosen.set(indicator, false);
        }
        let text = toml::to_string(&chosen).unwrap();
        assert!(
            keys.iter()
                .all(|key| text.contains(&format!("{key} = false")))
        );
    }
}
