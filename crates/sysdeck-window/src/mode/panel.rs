//! The panels the bar of the desktop opens in a window of their own, for the settings of what
//! its indicators show. The keys are the ones `sysdeck --panel` takes.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Wifi,
    Vpn,
    Ethernet,
    Audio,
    Bluetooth,
}

impl Panel {
    pub const ALL: [Self; 5] = [
        Self::Wifi,
        Self::Vpn,
        Self::Ethernet,
        Self::Audio,
        Self::Bluetooth,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Vpn => "vpn",
            Self::Ethernet => "ethernet",
            Self::Audio => "audio",
            Self::Bluetooth => "bluetooth",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|panel| panel.key() == key)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Wifi => "sysdeck Wi-Fi",
            Self::Vpn => "sysdeck VPN",
            Self::Ethernet => "sysdeck Ethernet",
            Self::Audio => "sysdeck Sound",
            Self::Bluetooth => "sysdeck Bluetooth",
        }
    }

    pub fn app_id(self) -> &'static str {
        match self {
            Self::Wifi => "sysdeck-wifi",
            Self::Vpn => "sysdeck-vpn",
            Self::Ethernet => "sysdeck-ethernet",
            Self::Audio => "sysdeck-audio",
            Self::Bluetooth => "sysdeck-bluetooth",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_panel_is_found_by_its_key_and_nothing_else_is() {
        for panel in Panel::ALL {
            assert_eq!(Panel::from_key(panel.key()), Some(panel));
        }
        for other in ["", "WIFI", "wifi ", "terminal", "../wifi", "apps"] {
            assert_eq!(Panel::from_key(other), None, "{other:?}");
        }
    }

    #[test]
    fn each_panel_has_a_window_name_of_its_own() {
        let mut ids: Vec<_> = Panel::ALL.map(Panel::app_id).to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Panel::ALL.len());
        assert!(
            Panel::ALL
                .iter()
                .all(|p| p.app_id().starts_with("sysdeck-"))
        );
    }
}
